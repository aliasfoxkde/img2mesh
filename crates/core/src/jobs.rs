//! Durable job queue for long-running operations.
//!
//! Disk-first: every job is a JSON record under `<jobs_dir>/jobs` and
//! completed artifacts live under `<jobs_dir>/artifacts`. The HTTP API server
//! and the MCP interface run as separate processes but share one job store
//! through this directory, so no IPC is required.
//!
//! Lifecycle: `queued` -> `running` -> `completed`/`failed`, or `cancelled`
//! before execution starts. Cancellation is honored at stage boundaries: a
//! queued job is cancelled before starting, while a running single-stage job
//! completes once started.
//!
//! This is a starter: one worker process executes jobs. Retention rules and
//! mid-execution checkpoints are not implemented; a job that was running when
//! its worker stopped is marked failed on recovery.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::relief::{BinaryMask, extrude_binary_mask, validate_relief_inputs};

/// Job lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    /// Accepted and waiting for a worker.
    Queued,
    /// A worker is executing the job.
    Running,
    /// Finished successfully; an artifact is available.
    Completed,
    /// Finished with an error.
    Failed,
    /// Cancelled before execution started.
    Cancelled,
}

/// Persisted job record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRecord {
    /// Unique job ID.
    pub id: String,
    /// Job kind (for example `relief`).
    pub kind: String,
    /// Kind-specific validated parameters.
    pub params: serde_json::Value,
    /// Current lifecycle state.
    pub state: JobState,
    /// Progress in 0.0..=1.0.
    pub progress: f32,
    /// Creation time (Unix milliseconds).
    pub created_unix_ms: u64,
    /// Last update time (Unix milliseconds).
    pub updated_unix_ms: u64,
    /// Cancellation was requested by the client.
    pub cancel_requested: bool,
    /// Error message when the job failed.
    pub error: Option<String>,
    /// Artifact path relative to the jobs directory, when completed.
    pub artifact_path: Option<String>,
    /// Artifact format (for example `obj`), when completed.
    pub artifact_format: Option<String>,
}

/// Job queue errors.
#[derive(Debug, thiserror::Error)]
pub enum JobError {
    /// No job with the given ID exists.
    #[error("unknown job: {0}")]
    UnknownJob(String),
    /// The request payload was rejected.
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    /// Cancellation is only possible while queued or running.
    #[error("cannot cancel job in state {0:?}")]
    CancelNotPossible(JobState),
    /// Resumption is only possible for failed or cancelled jobs.
    #[error("cannot resume job in state {0:?}")]
    ResumeNotPossible(JobState),
    /// Storage or serialization failure.
    #[error("job store failure: {0}")]
    Store(String),
}

type Result<T, E = JobError> = std::result::Result<T, E>;

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

fn jobs_subdir(jobs_dir: &Path) -> PathBuf {
    jobs_dir.join("jobs")
}

fn record_path(jobs_dir: &Path, id: &str) -> PathBuf {
    jobs_subdir(jobs_dir).join(format!("{id}.json"))
}

/// Write `contents` to `path` atomically via a temporary file and rename.
fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, contents).map_err(|error| {
        JobError::Store(format!("could not write {}: {error}", temporary.display()))
    })?;
    fs::rename(&temporary, path).map_err(|error| {
        JobError::Store(format!(
            "could not move {} into place: {error}",
            temporary.display()
        ))
    })
}

fn persist_record(jobs_dir: &Path, record: &JobRecord) -> Result<()> {
    let serialized = serde_json::to_vec_pretty(record)
        .map_err(|error| JobError::Store(format!("could not serialize job: {error}")))?;
    write_atomic(&record_path(jobs_dir, &record.id), &serialized)
}

fn read_record(jobs_dir: &Path, id: &str) -> Result<JobRecord> {
    let path = record_path(jobs_dir, id);
    // A concurrent writer may briefly expose an empty or partially written
    // file even with atomic rename; retry a few times before giving up.
    let mut last_error = None;
    for attempt in 0..5 {
        match fs::read_to_string(&path) {
            Ok(contents) => match serde_json::from_str::<JobRecord>(&contents) {
                Ok(record) => return Ok(record),
                Err(error) => last_error = Some(error),
            },
            Err(_) => return Err(JobError::UnknownJob(id.to_string())),
        }
        if attempt < 4 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    Err(JobError::Store(format!(
        "invalid job record {id}: {}",
        last_error
            .map(|error| error.to_string())
            .unwrap_or_default()
    )))
}

/// In-process job queue backed by a JSON directory store.
#[derive(Debug, Clone)]
pub struct JobQueue {
    jobs_dir: PathBuf,
}

impl JobQueue {
    /// Open (or create) the job store under `jobs_dir` without crash recovery.
    ///
    /// Use for read-only or short-lived operations (status, list, submit,
    /// cancel, resume, artifact retrieval) that may run concurrently with a
    /// live worker. Crash recovery is a worker-startup concern: [`JobQueue::open`]
    /// marks jobs left `running` by a previous worker as failed, which would
    /// corrupt a job a live worker is still executing.
    pub fn open_shared(jobs_dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(jobs_subdir(&jobs_dir))
            .map_err(|error| JobError::Store(format!("could not create jobs dir: {error}")))?;
        fs::create_dir_all(jobs_dir.join("artifacts"))
            .map_err(|error| JobError::Store(format!("could not create artifacts dir: {error}")))?;
        Ok(Self { jobs_dir })
    }

    /// Open (or create) the job store under `jobs_dir` and run crash recovery.
    ///
    /// Jobs that were running when a previous worker stopped are marked
    /// failed; queued jobs remain queued for the next worker. Only call this
    /// from a worker startup path; concurrent readers must use
    /// [`JobQueue::open_shared`] so they cannot corrupt a live worker's job.
    pub fn open(jobs_dir: PathBuf) -> Result<Self> {
        let queue = Self::open_shared(jobs_dir)?;
        queue.recover_interrupted()?;
        Ok(queue)
    }

    /// The jobs directory backing this queue.
    pub fn jobs_dir(&self) -> &Path {
        &self.jobs_dir
    }

    /// Mark jobs left in `running` by a previous worker as failed.
    fn recover_interrupted(&self) -> Result<()> {
        let directory = jobs_subdir(&self.jobs_dir);
        let entries = fs::read_dir(&directory)
            .map_err(|error| JobError::Store(format!("could not read jobs dir: {error}")))?;
        for entry in entries.filter_map(|entry| entry.ok()) {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let contents = fs::read_to_string(&path).map_err(|error| {
                JobError::Store(format!("could not read {}: {error}", path.display()))
            })?;
            let mut record: JobRecord = serde_json::from_str(&contents).map_err(|error| {
                JobError::Store(format!("invalid job record {}: {error}", path.display()))
            })?;
            if record.state == JobState::Running {
                record.state = JobState::Failed;
                record.error = Some("interrupted by worker restart".to_string());
                record.updated_unix_ms = now_unix_ms();
                persist_record(&self.jobs_dir, &record)?;
            }
        }
        Ok(())
    }

    /// Validate and queue a job; returns the created record.
    pub fn submit(&self, kind: &str, params: serde_json::Value) -> Result<JobRecord> {
        match kind {
            "relief" => {
                let mask: BinaryMask = serde_json::from_value(
                    params
                        .get("mask")
                        .cloned()
                        .ok_or_else(|| JobError::InvalidRequest("missing mask".to_string()))?,
                )
                .map_err(|error| JobError::InvalidRequest(format!("invalid mask: {error}")))?;
                let depth: f32 = serde_json::from_value(
                    params
                        .get("depth")
                        .cloned()
                        .ok_or_else(|| JobError::InvalidRequest("missing depth".to_string()))?,
                )
                .map_err(|error| JobError::InvalidRequest(format!("invalid depth: {error}")))?;
                validate_relief_inputs(&mask, depth).map_err(|error| {
                    JobError::InvalidRequest(format!("invalid relief inputs: {error}"))
                })?;
            }
            other => {
                return Err(JobError::InvalidRequest(format!(
                    "unknown job kind: {other}"
                )));
            }
        }

        let timestamp = now_unix_ms();
        // Zero-pad the counter so lexicographic ID order matches numeric
        // creation order (list() sorts by id as a tiebreaker).
        let mut id = format!(
            "job-{timestamp}-{:010}",
            ID_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        // Avoid collisions when two processes submit within the same millisecond.
        while record_path(&self.jobs_dir, &id).exists() {
            id = format!(
                "job-{timestamp}-{:010}",
                ID_COUNTER.fetch_add(1, Ordering::Relaxed)
            );
        }
        let record = JobRecord {
            id,
            kind: kind.to_string(),
            params,
            state: JobState::Queued,
            progress: 0.0,
            created_unix_ms: timestamp,
            updated_unix_ms: timestamp,
            cancel_requested: false,
            error: None,
            artifact_path: None,
            artifact_format: None,
        };
        persist_record(&self.jobs_dir, &record)?;
        Ok(record)
    }

    /// Look up a job record.
    pub fn status(&self, id: &str) -> Result<JobRecord> {
        read_record(&self.jobs_dir, id)
    }

    /// List all job records ordered by creation time.
    pub fn list(&self) -> Result<Vec<JobRecord>> {
        let directory = jobs_subdir(&self.jobs_dir);
        let entries = fs::read_dir(&directory)
            .map_err(|error| JobError::Store(format!("could not read jobs dir: {error}")))?;
        let mut records = Vec::new();
        for entry in entries.filter_map(|entry| entry.ok()) {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let contents = fs::read_to_string(&path).map_err(|error| {
                JobError::Store(format!("could not read {}: {error}", path.display()))
            })?;
            records.push(
                serde_json::from_str::<JobRecord>(&contents).map_err(|error| {
                    JobError::Store(format!("invalid job record {}: {error}", path.display()))
                })?,
            );
        }
        records.sort_by_key(|record| (record.created_unix_ms, record.id.clone()));
        Ok(records)
    }

    /// Request cancellation. Only queued or running jobs can be cancelled.
    pub fn request_cancel(&self, id: &str) -> Result<JobRecord> {
        let mut record = read_record(&self.jobs_dir, id)?;
        match record.state {
            JobState::Queued | JobState::Running => {
                record.cancel_requested = true;
                record.updated_unix_ms = now_unix_ms();
                persist_record(&self.jobs_dir, &record)?;
                Ok(record)
            }
            state => Err(JobError::CancelNotPossible(state)),
        }
    }

    /// Re-queue a failed or cancelled job for another execution attempt.
    ///
    /// The record keeps its ID, kind and parameters; progress, error and any
    /// stale artifact reference are cleared so a worker can claim it again.
    /// Queued, running and completed jobs cannot be resumed.
    pub fn resume(&self, id: &str) -> Result<JobRecord> {
        let mut record = read_record(&self.jobs_dir, id)?;
        match record.state {
            JobState::Failed | JobState::Cancelled => {
                record.state = JobState::Queued;
                record.progress = 0.0;
                record.cancel_requested = false;
                record.error = None;
                record.artifact_path = None;
                record.artifact_format = None;
                record.updated_unix_ms = now_unix_ms();
                persist_record(&self.jobs_dir, &record)?;
                Ok(record)
            }
            state => Err(JobError::ResumeNotPossible(state)),
        }
    }

    /// Claim the oldest queued job for execution, or `None` when idle.
    ///
    /// A job whose cancellation was already requested is marked cancelled and
    /// skipped. The claim is a state transition on disk, so multiple workers
    /// can share the store.
    pub fn claim_next(&self) -> Result<Option<JobRecord>> {
        for record in self.list()? {
            if record.state != JobState::Queued {
                continue;
            }
            if record.cancel_requested {
                self.finish(&record.id, JobState::Cancelled, None, None)?;
                continue;
            }
            let mut claimed = record.clone();
            claimed.state = JobState::Running;
            claimed.progress = 0.5;
            claimed.updated_unix_ms = now_unix_ms();
            persist_record(&self.jobs_dir, &claimed)?;
            return Ok(Some(claimed));
        }
        Ok(None)
    }

    /// Update a claimed job's progress.
    pub fn update_progress(&self, id: &str, progress: f32) -> Result<()> {
        let mut record = read_record(&self.jobs_dir, id)?;
        record.progress = progress.clamp(0.0, 1.0);
        record.updated_unix_ms = now_unix_ms();
        persist_record(&self.jobs_dir, &record)
    }

    /// Mark a job completed and store its artifact.
    pub fn complete(&self, id: &str, format: &str, contents: &[u8]) -> Result<JobRecord> {
        let artifact_path = format!("artifacts/{id}.{format}");
        write_atomic(&self.jobs_dir.join(&artifact_path), contents)?;
        self.finish(
            id,
            JobState::Completed,
            Some(artifact_path),
            Some(format.to_string()),
        )
    }

    /// Mark a job failed with an error message.
    pub fn fail(&self, id: &str, error: &str) -> Result<JobRecord> {
        self.finish(id, JobState::Failed, None, None)
            .map(|mut record| {
                record.error = Some(error.to_string());
                record
            })
    }

    fn finish(
        &self,
        id: &str,
        state: JobState,
        artifact_path: Option<String>,
        artifact_format: Option<String>,
    ) -> Result<JobRecord> {
        let mut record = read_record(&self.jobs_dir, id)?;
        record.state = state;
        if state == JobState::Completed {
            record.progress = 1.0;
        }
        record.artifact_path = artifact_path;
        record.artifact_format = artifact_format;
        record.updated_unix_ms = now_unix_ms();
        persist_record(&self.jobs_dir, &record)?;
        Ok(record)
    }

    /// Read the artifact contents of a completed job.
    pub fn read_artifact(&self, id: &str) -> Result<(String, Vec<u8>)> {
        let record = read_record(&self.jobs_dir, id)?;
        let artifact_path = record
            .artifact_path
            .ok_or_else(|| JobError::InvalidRequest(format!("job {id} has no artifact")))?;
        let format = record
            .artifact_format
            .clone()
            .unwrap_or_else(|| "bin".to_string());
        let contents = fs::read(self.jobs_dir.join(&artifact_path))
            .map_err(|error| JobError::Store(format!("could not read artifact: {error}")))?;
        Ok((format, contents))
    }

    /// Apply a retention policy to terminal jobs and return how many were removed.
    ///
    /// Terminal jobs (`completed`, `failed`, `cancelled`) are pruned when they
    /// exceed `max_keep` (oldest first) or are older than `max_age_ms`. Their
    /// artifact files are removed alongside the records. Queued and running
    /// jobs are never touched.
    pub fn prune_terminal(&self, policy: RetentionPolicy) -> Result<usize> {
        let now = now_unix_ms();
        let mut terminal: Vec<JobRecord> = self
            .list()?
            .into_iter()
            .filter(|record| {
                matches!(
                    record.state,
                    JobState::Completed | JobState::Failed | JobState::Cancelled
                )
            })
            .collect();
        // Oldest first so the excess/aged candidates are deterministic.
        terminal.sort_by_key(|record| (record.updated_unix_ms, record.id.clone()));

        let mut selected: Vec<JobRecord> = Vec::new();
        if terminal.len() > policy.max_keep {
            let excess = terminal.len() - policy.max_keep;
            selected.extend(terminal.iter().take(excess).cloned());
        }
        let chosen: std::collections::HashSet<String> =
            selected.iter().map(|record| record.id.clone()).collect();
        for record in &terminal {
            if chosen.contains(&record.id) {
                continue;
            }
            if now.saturating_sub(record.updated_unix_ms) > policy.max_age_ms {
                selected.push(record.clone());
            }
        }

        let mut deleted = 0;
        for record in &selected {
            if let Some(artifact_path) = &record.artifact_path {
                let _ = fs::remove_file(self.jobs_dir.join(artifact_path));
            }
            if fs::remove_file(record_path(&self.jobs_dir, &record.id)).is_ok() {
                deleted += 1;
            }
        }
        Ok(deleted)
    }
}

/// Retention policy applied to terminal jobs by [`JobQueue::prune_terminal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    /// Remove terminal jobs whose last update is older than this many milliseconds.
    pub max_age_ms: u64,
    /// Keep at most this many terminal jobs (newest retained); oldest are removed first.
    pub max_keep: usize,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            // 7 days, at most 1000 terminal jobs.
            max_age_ms: 7 * 24 * 60 * 60 * 1000,
            max_keep: 1000,
        }
    }
}

/// Execute one job according to its kind.
pub fn execute_job(record: &JobRecord) -> Result<(String, Vec<u8>)> {
    match record.kind.as_str() {
        "relief" => {
            let mask: BinaryMask = serde_json::from_value(
                record
                    .params
                    .get("mask")
                    .cloned()
                    .ok_or_else(|| JobError::InvalidRequest("missing mask".to_string()))?,
            )
            .map_err(|error| JobError::InvalidRequest(format!("invalid mask: {error}")))?;
            let depth: f32 = serde_json::from_value(
                record
                    .params
                    .get("depth")
                    .cloned()
                    .ok_or_else(|| JobError::InvalidRequest("missing depth".to_string()))?,
            )
            .map_err(|error| JobError::InvalidRequest(format!("invalid depth: {error}")))?;
            let mesh = extrude_binary_mask(&mask, depth)
                .map_err(|error| JobError::InvalidRequest(error.to_string()))?;
            Ok(("obj".to_string(), mesh.to_obj().into_bytes()))
        }
        other => Err(JobError::InvalidRequest(format!(
            "unknown job kind: {other}"
        ))),
    }
}

/// Run one worker loop: claim and execute pending jobs until stopped.
///
/// `tick` controls the polling interval. Returns when the stop flag is set.
pub async fn run_worker(
    queue: JobQueue,
    tick: std::time::Duration,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    while !stop.load(Ordering::Relaxed) {
        match queue.claim_next() {
            Ok(Some(record)) => {
                let id = record.id.clone();
                match execute_job(&record) {
                    Ok((format, contents)) => {
                        let _ = queue.complete(&id, &format, &contents);
                    }
                    Err(error) => {
                        let _ = queue.fail(&id, &error.to_string());
                    }
                }
            }
            Ok(None) => tokio::time::sleep(tick).await,
            Err(_) => tokio::time::sleep(tick).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_jobs_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "img2mesh-core-jobs-test-{name}-{}-{}",
            std::process::id(),
            now_unix_ms()
        ));
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn relief_params() -> serde_json::Value {
        serde_json::json!({
            "mask": { "width": 1, "height": 1, "pixels": [true] },
            "depth": 0.5,
        })
    }

    fn cleanup(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn submit_creates_queued_job() {
        let dir = temp_jobs_dir("submit");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).unwrap();
        assert_eq!(record.state, JobState::Queued);
        assert_eq!(record.progress, 0.0);
        assert!(record_path(&dir, &record.id).exists());
        cleanup(&dir);
    }

    #[test]
    fn claim_and_complete_stores_artifact() {
        let dir = temp_jobs_dir("complete");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).unwrap();
        let claimed = queue.claim_next().unwrap().expect("claimed");
        assert_eq!(claimed.id, record.id);
        assert_eq!(claimed.state, JobState::Running);
        let (format, contents) = execute_job(&claimed).unwrap();
        let completed = queue.complete(&record.id, &format, &contents).unwrap();
        assert_eq!(completed.state, JobState::Completed);
        assert_eq!(completed.progress, 1.0);
        let (format, contents) = queue.read_artifact(&record.id).unwrap();
        assert_eq!(format, "obj");
        let obj = String::from_utf8(contents).unwrap();
        assert!(obj.contains("v "));
        assert!(obj.lines().any(|line| line.starts_with("f ")));
        cleanup(&dir);
    }

    #[test]
    fn cancel_queued_job_marks_cancelled_on_claim() {
        let dir = temp_jobs_dir("cancel");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).unwrap();
        queue.request_cancel(&record.id).unwrap();
        assert!(queue.claim_next().unwrap().is_none());
        let cancelled = queue.status(&record.id).unwrap();
        assert_eq!(cancelled.state, JobState::Cancelled);
        cleanup(&dir);
    }

    #[test]
    fn cancel_completed_job_rejected() {
        let dir = temp_jobs_dir("cancel-done");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).unwrap();
        let claimed = queue.claim_next().unwrap().unwrap();
        let (format, contents) = execute_job(&claimed).unwrap();
        queue.complete(&record.id, &format, &contents).unwrap();
        let error = queue.request_cancel(&record.id).unwrap_err();
        assert!(matches!(
            error,
            JobError::CancelNotPossible(JobState::Completed)
        ));
        cleanup(&dir);
    }

    #[test]
    fn resume_failed_job_requeues_and_reruns() {
        let dir = temp_jobs_dir("resume-failed");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).unwrap();
        queue.claim_next().unwrap().unwrap();
        queue.fail(&record.id, "synthetic failure").unwrap();
        let resumed = queue.resume(&record.id).unwrap();
        assert_eq!(resumed.state, JobState::Queued);
        assert_eq!(resumed.progress, 0.0);
        assert!(resumed.error.is_none());
        // The re-queued job is claimable and executes successfully.
        let claimed = queue.claim_next().unwrap().expect("re-claimed");
        assert_eq!(claimed.id, record.id);
        let (format, contents) = execute_job(&claimed).unwrap();
        let completed = queue.complete(&record.id, &format, &contents).unwrap();
        assert_eq!(completed.state, JobState::Completed);
        cleanup(&dir);
    }

    #[test]
    fn resume_cancelled_job_clears_cancel_flag() {
        let dir = temp_jobs_dir("resume-cancelled");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).unwrap();
        queue.request_cancel(&record.id).unwrap();
        assert!(queue.claim_next().unwrap().is_none());
        let resumed = queue.resume(&record.id).unwrap();
        assert_eq!(resumed.state, JobState::Queued);
        assert!(!resumed.cancel_requested);
        // Without the stale cancel flag the worker executes it.
        let claimed = queue.claim_next().unwrap().expect("re-claimed");
        assert_eq!(claimed.id, record.id);
        cleanup(&dir);
    }

    #[test]
    fn resume_completed_or_queued_job_rejected() {
        let dir = temp_jobs_dir("resume-reject");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let queued = queue.submit("relief", relief_params()).unwrap();
        let error = queue.resume(&queued.id).unwrap_err();
        assert!(matches!(
            error,
            JobError::ResumeNotPossible(JobState::Queued)
        ));
        let claimed = queue.claim_next().unwrap().unwrap();
        let (format, contents) = execute_job(&claimed).unwrap();
        queue.complete(&queued.id, &format, &contents).unwrap();
        let error = queue.resume(&queued.id).unwrap_err();
        assert!(matches!(
            error,
            JobError::ResumeNotPossible(JobState::Completed)
        ));
        cleanup(&dir);
    }

    #[test]
    fn invalid_payload_rejected_at_submit() {
        let dir = temp_jobs_dir("invalid");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let error = queue
            .submit(
                "relief",
                serde_json::json!({
                    "mask": { "width": 1, "height": 1, "pixels": [false] },
                    "depth": 0.5,
                }),
            )
            .unwrap_err();
        assert!(matches!(error, JobError::InvalidRequest(_)));
        let error = queue.submit("nope", serde_json::json!({})).unwrap_err();
        assert!(matches!(error, JobError::InvalidRequest(_)));
        cleanup(&dir);
    }

    #[test]
    fn jobs_persist_across_reopen() {
        let dir = temp_jobs_dir("persist");
        let record = {
            let queue = JobQueue::open(dir.clone()).unwrap();
            let record = queue.submit("relief", relief_params()).unwrap();
            let claimed = queue.claim_next().unwrap().unwrap();
            let (format, contents) = execute_job(&claimed).unwrap();
            queue.complete(&record.id, &format, &contents).unwrap();
            record
        };
        let queue = JobQueue::open(dir.clone()).unwrap();
        let reopened = queue.status(&record.id).unwrap();
        assert_eq!(reopened.state, JobState::Completed);
        assert!(reopened.artifact_path.is_some());
        cleanup(&dir);
    }

    #[test]
    fn recovery_marks_interrupted_running_job_failed() {
        let dir = temp_jobs_dir("recover");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).unwrap();
        // Simulate a crash mid-execution by writing the running state directly.
        let path = record_path(&dir, &record.id);
        let mut stored: JobRecord =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        stored.state = JobState::Running;
        fs::write(&path, serde_json::to_vec_pretty(&stored).unwrap()).unwrap();

        let queue = JobQueue::open(dir.clone()).unwrap();
        let recovered = queue.status(&record.id).unwrap();
        assert_eq!(recovered.state, JobState::Failed);
        assert_eq!(
            recovered.error.as_deref(),
            Some("interrupted by worker restart")
        );
        cleanup(&dir);
    }

    #[test]
    fn open_shared_does_not_recover_running_job() {
        let dir = temp_jobs_dir("open-shared");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).unwrap();
        // A live worker claims the job; concurrent readers must not touch it.
        queue.claim_next().unwrap().unwrap();

        let reader = JobQueue::open_shared(dir.clone()).unwrap();
        let state = reader.status(&record.id).unwrap().state;
        assert_eq!(state, JobState::Running, "open_shared must not recover");

        // A worker startup still recovers the interrupted job.
        let worker = JobQueue::open(dir.clone()).unwrap();
        let recovered = worker.status(&record.id).unwrap();
        assert_eq!(recovered.state, JobState::Failed);
        cleanup(&dir);
    }

    #[test]
    fn list_returns_jobs_in_creation_order() {
        let dir = temp_jobs_dir("list");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let first = queue.submit("relief", relief_params()).unwrap();
        let second = queue.submit("relief", relief_params()).unwrap();
        let records = queue.list().unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].id, first.id);
        assert_eq!(records[1].id, second.id);
        cleanup(&dir);
    }

    #[test]
    fn prune_removes_oldest_terminal_jobs_beyond_max_keep() {
        let dir = temp_jobs_dir("prune-keep");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let mut ids = Vec::new();
        for _ in 0..3 {
            let record = queue.submit("relief", relief_params()).unwrap();
            let claimed = queue.claim_next().unwrap().unwrap();
            let (format, contents) = execute_job(&claimed).unwrap();
            queue.complete(&record.id, &format, &contents).unwrap();
            ids.push(record.id);
        }
        // Backdate each job with a distinct timestamp so ordering is deterministic.
        for (index, id) in ids.iter().enumerate() {
            let path = record_path(&dir, id);
            let mut stored: JobRecord =
                serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            stored.updated_unix_ms = 1000 + index as u64;
            fs::write(&path, serde_json::to_vec_pretty(&stored).unwrap()).unwrap();
        }
        // Keep only the newest 2 terminal jobs.
        let deleted = queue
            .prune_terminal(RetentionPolicy {
                max_age_ms: u64::MAX,
                max_keep: 2,
            })
            .unwrap();
        assert_eq!(deleted, 1);
        assert!(queue.status(&ids[0]).is_err());
        assert!(queue.status(&ids[1]).is_ok());
        assert!(queue.status(&ids[2]).is_ok());
        cleanup(&dir);
    }

    #[test]
    fn prune_removes_aged_terminal_jobs_and_their_artifacts() {
        let dir = temp_jobs_dir("prune-age");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).unwrap();
        let claimed = queue.claim_next().unwrap().unwrap();
        let (format, contents) = execute_job(&claimed).unwrap();
        let completed = queue.complete(&record.id, &format, &contents).unwrap();
        let artifact_path = completed.artifact_path.clone().unwrap();

        // Backdate the record so it is older than any sane max_age.
        let path = record_path(&dir, &record.id);
        let mut stored: JobRecord =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        stored.updated_unix_ms = 0;
        fs::write(&path, serde_json::to_vec_pretty(&stored).unwrap()).unwrap();

        let deleted = queue
            .prune_terminal(RetentionPolicy {
                max_age_ms: 1000,
                max_keep: usize::MAX,
            })
            .unwrap();
        assert_eq!(deleted, 1);
        assert!(queue.status(&record.id).is_err());
        assert!(!dir.join(&artifact_path).exists());
        cleanup(&dir);
    }

    #[test]
    fn prune_never_touches_queued_or_running_jobs() {
        let dir = temp_jobs_dir("prune-active");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let queued = queue.submit("relief", relief_params()).unwrap();
        let running = queue.submit("relief", relief_params()).unwrap();
        queue.claim_next().unwrap(); // claims the queued job -> running

        // Aggressive policy: everything is "old" and max_keep is zero.
        let deleted = queue
            .prune_terminal(RetentionPolicy {
                max_age_ms: 0,
                max_keep: 0,
            })
            .unwrap();
        assert_eq!(deleted, 0);
        assert!(queue.status(&queued.id).is_ok());
        assert!(queue.status(&running.id).is_ok());
        cleanup(&dir);
    }

    #[tokio::test]
    async fn worker_loop_processes_queued_job() {
        let dir = temp_jobs_dir("worker");
        let queue = JobQueue::open(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_stop = stop.clone();
        let worker_queue = queue.clone();
        let handle = tokio::spawn(async move {
            run_worker(
                worker_queue,
                std::time::Duration::from_millis(5),
                worker_stop,
            )
            .await;
        });
        // Wait for completion.
        for _ in 0..100 {
            if queue.status(&record.id).unwrap().state == JobState::Completed {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        stop.store(true, Ordering::Relaxed);
        handle.await.unwrap();
        let completed = queue.status(&record.id).unwrap();
        assert_eq!(completed.state, JobState::Completed);
        assert!(queue.read_artifact(&record.id).is_ok());
        cleanup(&dir);
    }
}
