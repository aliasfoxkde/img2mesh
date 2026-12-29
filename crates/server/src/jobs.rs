//! Durable job queue for long-running server operations.
//!
//! The API validates and queues work, returns a job ID, exposes progress and
//! cancellation, and serves artifacts after completion. Jobs persist as JSON
//! under the jobs directory so they survive server restarts; a job that was
//! running when the server stopped is marked failed on recovery because
//! mid-execution checkpoints are not implemented yet.
//!
//! Cancellation is honored at stage boundaries: a job cancelled while queued
//! never starts, while a running single-stage job completes once started.
//!
//! This starter runs a single in-process worker. Dedicated worker processes
//! and retention rules are planned follow-ups.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use img2mesh_core::{BinaryMask, extrude_binary_mask, validate_relief_inputs};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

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

/// Job queue errors mapped to HTTP responses by the API layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobError {
    /// No job with the given ID exists.
    UnknownJob(String),
    /// The request payload was rejected.
    InvalidRequest(String),
    /// Cancellation is only possible while queued or running.
    CancelNotPossible(JobState),
    /// Internal storage or serialization failure.
    Internal(String),
}

struct QueueInner {
    jobs: HashMap<String, JobRecord>,
    counter: AtomicU64,
}

/// In-memory job table backed by a JSON file store.
#[derive(Clone)]
pub struct JobQueue {
    jobs_dir: PathBuf,
    inner: Arc<Mutex<QueueInner>>,
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

/// Write `contents` to `path` atomically via a temporary file and rename.
fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, contents)
        .with_context(|| format!("could not write {}", temporary.display()))?;
    fs::rename(&temporary, path)
        .with_context(|| format!("could not move {} into place", temporary.display()))?;
    Ok(())
}

fn persist_record(jobs_dir: &Path, record: &JobRecord) -> Result<()> {
    let serialized = serde_json::to_vec_pretty(record).context("could not serialize job record")?;
    write_atomic(
        &jobs_dir.join("jobs").join(format!("{}.json", record.id)),
        &serialized,
    )
}

fn finish(inner: &mut QueueInner, jobs_dir: &Path, id: &str, state: JobState) {
    let Some(record) = inner.jobs.get_mut(id) else {
        return;
    };
    record.state = state;
    if state == JobState::Completed {
        record.progress = 1.0;
    }
    record.updated_unix_ms = now_unix_ms();
    let _ = persist_record(jobs_dir, record);
}

impl JobQueue {
    /// Open (or create) the job store under `jobs_dir` and recover persisted jobs.
    ///
    /// Jobs that were running when the server stopped are marked failed;
    /// queued jobs remain queued for the next worker.
    pub fn new(jobs_dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(jobs_dir.join("jobs"))
            .with_context(|| format!("could not create {}", jobs_dir.display()))?;
        fs::create_dir_all(jobs_dir.join("artifacts"))
            .context("could not create artifacts directory")?;

        let mut jobs = HashMap::new();
        let jobs_directory = jobs_dir.join("jobs");
        if let Ok(entries) = fs::read_dir(&jobs_directory) {
            for entry in entries.filter_map(|entry| entry.ok()) {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                    continue;
                }
                let contents = fs::read_to_string(&path)
                    .with_context(|| format!("could not read {}", path.display()))?;
                let mut record: JobRecord = serde_json::from_str(&contents)
                    .with_context(|| format!("invalid job record in {}", path.display()))?;
                if record.state == JobState::Running {
                    record.state = JobState::Failed;
                    record.error = Some("interrupted by server restart".to_string());
                    record.updated_unix_ms = now_unix_ms();
                    persist_record(&jobs_dir, &record)?;
                }
                jobs.insert(record.id.clone(), record);
            }
        }

        Ok(Self {
            jobs_dir,
            inner: Arc::new(Mutex::new(QueueInner {
                jobs,
                counter: AtomicU64::new(0),
            })),
        })
    }

    /// The jobs directory backing this queue.
    pub fn jobs_dir(&self) -> &Path {
        &self.jobs_dir
    }

    /// Validate and queue a job; returns the created record.
    pub async fn submit(
        &self,
        kind: &str,
        params: serde_json::Value,
    ) -> std::result::Result<JobRecord, JobError> {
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

        let mut inner = self.inner.lock().await;
        let sequence = inner.counter.fetch_add(1, Ordering::Relaxed);
        let id = format!("job-{}-{sequence}", now_unix_ms());
        let timestamp = now_unix_ms();
        let record = JobRecord {
            id: id.clone(),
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
        persist_record(&self.jobs_dir, &record)
            .map_err(|error| JobError::Internal(error.to_string()))?;
        inner.jobs.insert(id, record.clone());
        Ok(record)
    }

    /// Look up a job record.
    pub async fn status(&self, id: &str) -> std::result::Result<JobRecord, JobError> {
        let inner = self.inner.lock().await;
        inner
            .jobs
            .get(id)
            .cloned()
            .ok_or_else(|| JobError::UnknownJob(id.to_string()))
    }

    /// List all job records ordered by creation time.
    pub async fn list(&self) -> Vec<JobRecord> {
        let inner = self.inner.lock().await;
        let mut records: Vec<JobRecord> = inner.jobs.values().cloned().collect();
        records.sort_by_key(|record| (record.created_unix_ms, record.id.clone()));
        records
    }

    /// Request cancellation. Only queued or running jobs can be cancelled.
    pub async fn request_cancel(&self, id: &str) -> std::result::Result<JobRecord, JobError> {
        let mut inner = self.inner.lock().await;
        let record = inner
            .jobs
            .get_mut(id)
            .ok_or_else(|| JobError::UnknownJob(id.to_string()))?;
        match record.state {
            JobState::Queued | JobState::Running => {
                record.cancel_requested = true;
                record.updated_unix_ms = now_unix_ms();
                persist_record(&self.jobs_dir, record)
                    .map_err(|error| JobError::Internal(error.to_string()))?;
                Ok(record.clone())
            }
            state => Err(JobError::CancelNotPossible(state)),
        }
    }

    /// Process at most one pending job; returns true when work was done.
    ///
    /// The job lock is released while the job executes so status polling and
    /// cancellation requests are not blocked.
    pub async fn run_pending(&self) -> bool {
        let id = {
            let mut inner = self.inner.lock().await;
            let Some(candidate) = inner
                .jobs
                .values()
                .filter(|record| record.state == JobState::Queued)
                .min_by_key(|record| (record.created_unix_ms, record.id.clone()))
            else {
                return false;
            };
            let id = candidate.id.clone();
            if inner
                .jobs
                .get(&id)
                .is_some_and(|record| record.cancel_requested)
            {
                finish(&mut inner, &self.jobs_dir, &id, JobState::Cancelled);
                return true;
            }
            let record = inner.jobs.get_mut(&id).expect("candidate exists");
            record.state = JobState::Running;
            record.progress = 0.5;
            record.updated_unix_ms = now_unix_ms();
            id
        };

        // Execute outside the lock so polling and cancellation stay responsive.
        let record = {
            let inner = self.inner.lock().await;
            inner.jobs.get(&id).cloned().expect("job exists")
        };
        let outcome = execute_job(&record);

        let mut inner = self.inner.lock().await;
        match outcome {
            Ok(artifact) => {
                let artifact_path = format!("artifacts/{}.{}", record.id, artifact.format);
                if let Err(error) =
                    write_atomic(&self.jobs_dir.join(&artifact_path), &artifact.contents)
                {
                    let Some(stored) = inner.jobs.get_mut(&id) else {
                        return true;
                    };
                    stored.state = JobState::Failed;
                    stored.error = Some(error.to_string());
                    stored.updated_unix_ms = now_unix_ms();
                    let _ = persist_record(&self.jobs_dir, stored);
                    return true;
                }
                let Some(stored) = inner.jobs.get_mut(&id) else {
                    return true;
                };
                stored.artifact_path = Some(artifact_path);
                stored.artifact_format = Some(artifact.format);
                finish(&mut inner, &self.jobs_dir, &id, JobState::Completed);
            }
            Err(error) => {
                let Some(stored) = inner.jobs.get_mut(&id) else {
                    return true;
                };
                stored.error = Some(error);
                finish(&mut inner, &self.jobs_dir, &id, JobState::Failed);
            }
        }
        true
    }
}

struct Artifact {
    format: String,
    contents: Vec<u8>,
}

/// Execute one job according to its kind.
fn execute_job(record: &JobRecord) -> std::result::Result<Artifact, String> {
    match record.kind.as_str() {
        "relief" => {
            let mask: BinaryMask = serde_json::from_value(
                record
                    .params
                    .get("mask")
                    .cloned()
                    .ok_or_else(|| "missing mask".to_string())?,
            )
            .map_err(|error| format!("invalid mask: {error}"))?;
            let depth: f32 = serde_json::from_value(
                record
                    .params
                    .get("depth")
                    .cloned()
                    .ok_or_else(|| "missing depth".to_string())?,
            )
            .map_err(|error| format!("invalid depth: {error}"))?;
            let mesh = extrude_binary_mask(&mask, depth).map_err(|error| error.to_string())?;
            Ok(Artifact {
                format: "obj".to_string(),
                contents: mesh.to_obj().into_bytes(),
            })
        }
        other => Err(format!("unknown job kind: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_jobs_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "img2mesh-jobs-test-{name}-{}-{}",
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

    #[tokio::test]
    async fn submit_creates_queued_job() {
        let dir = temp_jobs_dir("submit");
        let queue = JobQueue::new(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).await.unwrap();
        assert_eq!(record.state, JobState::Queued);
        assert_eq!(record.progress, 0.0);
        assert!(
            dir.join("jobs")
                .join(format!("{}.json", record.id))
                .exists()
        );
        cleanup(&dir);
    }

    #[tokio::test]
    async fn worker_completes_relief_job_with_artifact() {
        let dir = temp_jobs_dir("complete");
        let queue = JobQueue::new(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).await.unwrap();
        assert!(queue.run_pending().await);
        let completed = queue.status(&record.id).await.unwrap();
        assert_eq!(completed.state, JobState::Completed);
        assert_eq!(completed.progress, 1.0);
        let artifact_path = completed.artifact_path.clone().unwrap();
        let contents = fs::read(dir.join(&artifact_path)).unwrap();
        let obj = String::from_utf8(contents).unwrap();
        assert!(obj.contains("v "));
        assert!(obj.lines().any(|line| line.starts_with("f ")));
        cleanup(&dir);
    }

    #[tokio::test]
    async fn cancel_before_start_marks_cancelled() {
        let dir = temp_jobs_dir("cancel");
        let queue = JobQueue::new(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).await.unwrap();
        queue.request_cancel(&record.id).await.unwrap();
        assert!(queue.run_pending().await);
        let cancelled = queue.status(&record.id).await.unwrap();
        assert_eq!(cancelled.state, JobState::Cancelled);
        assert!(cancelled.artifact_path.is_none());
        cleanup(&dir);
    }

    #[tokio::test]
    async fn cancel_completed_job_rejected() {
        let dir = temp_jobs_dir("cancel-done");
        let queue = JobQueue::new(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).await.unwrap();
        queue.run_pending().await;
        let error = queue.request_cancel(&record.id).await.unwrap_err();
        assert_eq!(error, JobError::CancelNotPossible(JobState::Completed));
        cleanup(&dir);
    }

    #[tokio::test]
    async fn unknown_job_returns_error() {
        let dir = temp_jobs_dir("unknown");
        let queue = JobQueue::new(dir.clone()).unwrap();
        let error = queue.status("job-nope").await.unwrap_err();
        assert_eq!(error, JobError::UnknownJob("job-nope".to_string()));
        cleanup(&dir);
    }

    #[tokio::test]
    async fn invalid_payload_rejected_at_submit() {
        let dir = temp_jobs_dir("invalid");
        let queue = JobQueue::new(dir.clone()).unwrap();
        let error = queue
            .submit(
                "relief",
                serde_json::json!({
                    "mask": { "width": 1, "height": 1, "pixels": [false] },
                    "depth": 0.5,
                }),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, JobError::InvalidRequest(_)));
        let error = queue
            .submit("nope", serde_json::json!({}))
            .await
            .unwrap_err();
        assert!(matches!(error, JobError::InvalidRequest(_)));
        cleanup(&dir);
    }

    #[tokio::test]
    async fn jobs_persist_across_reopen() {
        let dir = temp_jobs_dir("persist");
        let record = {
            let queue = JobQueue::new(dir.clone()).unwrap();
            let record = queue.submit("relief", relief_params()).await.unwrap();
            queue.run_pending().await;
            record
        };
        let queue = JobQueue::new(dir.clone()).unwrap();
        let reopened = queue.status(&record.id).await.unwrap();
        assert_eq!(reopened.state, JobState::Completed);
        assert!(reopened.artifact_path.is_some());
        cleanup(&dir);
    }

    #[tokio::test]
    async fn recovery_marks_interrupted_running_job_failed() {
        let dir = temp_jobs_dir("recover");
        let queue = JobQueue::new(dir.clone()).unwrap();
        let record = queue.submit("relief", relief_params()).await.unwrap();
        // Simulate a crash mid-execution by writing the running state directly.
        let path = dir.join("jobs").join(format!("{}.json", record.id));
        let mut stored: JobRecord =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        stored.state = JobState::Running;
        fs::write(&path, serde_json::to_vec_pretty(&stored).unwrap()).unwrap();

        let queue = JobQueue::new(dir.clone()).unwrap();
        let recovered = queue.status(&record.id).await.unwrap();
        assert_eq!(recovered.state, JobState::Failed);
        assert_eq!(
            recovered.error.as_deref(),
            Some("interrupted by server restart")
        );
        cleanup(&dir);
    }

    #[tokio::test]
    async fn list_returns_jobs_in_creation_order() {
        let dir = temp_jobs_dir("list");
        let queue = JobQueue::new(dir.clone()).unwrap();
        let first = queue.submit("relief", relief_params()).await.unwrap();
        let second = queue.submit("relief", relief_params()).await.unwrap();
        let records = queue.list().await;
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].id, first.id);
        assert_eq!(records[1].id, second.id);
        cleanup(&dir);
    }
}
