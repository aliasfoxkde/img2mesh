use anyhow::Context as _;
use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{Path, State},
    http::{
        StatusCode,
        header::{CONTENT_DISPOSITION, CONTENT_TYPE},
    },
    response::Response,
    routing::{get, post},
};
use img2mesh_core::{
    BinaryMask, RuntimeCapabilities, extrude_binary_mask,
    gaussian_splat::{parse_splat_data, validate_splat_cloud},
    geospatial::{CoordinateReferenceSystem, validate_crs},
    jobs::{JobError, JobQueue, JobRecord, JobState, RetentionPolicy, run_worker},
};
use serde_json::json;
use std::{net::SocketAddr, path::PathBuf, sync::Arc, sync::atomic::AtomicBool};

#[derive(serde::Deserialize)]
struct ReliefRequest {
    mask: BinaryMask,
    depth: f32,
}

#[derive(serde::Deserialize)]
struct CrsRequest {
    epsg_code: Option<u32>,
    name: String,
    crs_type: img2mesh_core::geospatial::CrsType,
}

async fn relief(
    Json(request): Json<ReliefRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mesh = extrude_binary_mask(&request.mask, request.depth)
        .map_err(|error| (StatusCode::BAD_REQUEST, error.to_string()))?;
    Ok(Json(serde_json::json!({
        "format": "obj",
        "vertex_count": mesh.vertices.len(),
        "triangle_count": mesh.triangles.len(),
        "content": mesh.to_obj(),
        "geometry_origin": "derived"
    })))
}

async fn validate_splat(body: Bytes) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cloud = parse_splat_data(&body).map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    let report = validate_splat_cloud(&cloud);
    Ok(Json(serde_json::json!({
        "valid": report.valid,
        "splat_count": report.splat_count,
        "errors": report.errors,
        "warnings": report.warnings,
        "bounding_box": cloud.bounding_box,
    })))
}

async fn validate_crs_endpoint(
    Json(request): Json<CrsRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let crs = CoordinateReferenceSystem {
        epsg_code: request.epsg_code,
        name: request.name,
        crs_type: request.crs_type,
        wkt: None,
        proj_string: None,
    };
    validate_crs(&crs).map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    Ok(Json(json!({ "valid": true, "name": crs.name })))
}

fn job_error_response(error: JobError) -> (StatusCode, String) {
    match error {
        JobError::UnknownJob(id) => (StatusCode::NOT_FOUND, format!("unknown job: {id}")),
        JobError::InvalidRequest(message) => (StatusCode::BAD_REQUEST, message),
        JobError::CancelNotPossible(state) => (
            StatusCode::CONFLICT,
            format!("cannot cancel job in state {}", state_label(state)),
        ),
        JobError::ResumeNotPossible(state) => (
            StatusCode::CONFLICT,
            format!("cannot resume job in state {}", state_label(state)),
        ),
        JobError::Store(message) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("job store failure: {message}"),
        ),
    }
}

fn state_label(state: JobState) -> &'static str {
    match state {
        JobState::Queued => "queued",
        JobState::Running => "running",
        JobState::Completed => "completed",
        JobState::Failed => "failed",
        JobState::Cancelled => "cancelled",
    }
}

#[derive(serde::Deserialize)]
struct JobSubmitRequest {
    kind: String,
    #[serde(default)]
    params: serde_json::Value,
}

async fn submit_job(
    State(queue): State<JobQueue>,
    Json(request): Json<JobSubmitRequest>,
) -> Result<(StatusCode, Json<JobRecord>), (StatusCode, String)> {
    let record = queue
        .submit(&request.kind, request.params)
        .map_err(job_error_response)?;
    Ok((StatusCode::ACCEPTED, Json(record)))
}

async fn list_jobs(
    State(queue): State<JobQueue>,
) -> Result<Json<Vec<JobRecord>>, (StatusCode, String)> {
    let records = queue.list().map_err(job_error_response)?;
    Ok(Json(records))
}

async fn job_status(
    State(queue): State<JobQueue>,
    Path(id): Path<String>,
) -> Result<Json<JobRecord>, (StatusCode, String)> {
    let record = queue.status(&id).map_err(job_error_response)?;
    Ok(Json(record))
}

async fn cancel_job(
    State(queue): State<JobQueue>,
    Path(id): Path<String>,
) -> Result<Json<JobRecord>, (StatusCode, String)> {
    let record = queue.request_cancel(&id).map_err(job_error_response)?;
    Ok(Json(record))
}

async fn job_artifact(
    State(queue): State<JobQueue>,
    Path(id): Path<String>,
) -> Result<Response, (StatusCode, String)> {
    let (format, contents) = queue.read_artifact(&id).map_err(job_error_response)?;
    let content_type = match format.as_str() {
        "obj" => "text/plain; charset=utf-8",
        "ply" => "application/octet-stream",
        _ => "application/octet-stream",
    };
    Response::builder()
        .header(CONTENT_TYPE, content_type)
        .header(
            CONTENT_DISPOSITION,
            format!("attachment; filename=\"{id}.{format}\""),
        )
        .body(Body::from(contents))
        .map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("could not build response: {error}"),
            )
        })
}

async fn health() -> &'static str {
    "ok"
}

async fn capabilities() -> Json<RuntimeCapabilities> {
    Json(RuntimeCapabilities::current())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let jobs_dir =
        PathBuf::from(std::env::var("IMG2MESH_JOBS_DIR").unwrap_or_else(|_| "jobs".to_string()));
    // A dedicated worker process (`img2mesh worker`) can own the store instead;
    // set IMG2MESH_API_NO_WORKER=1 to run the API without an in-process worker.
    let no_worker = std::env::var("IMG2MESH_API_NO_WORKER")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    // Crash recovery belongs to the worker startup path. In NO_WORKER mode a
    // dedicated worker owns the store, so open without recovery to avoid
    // corrupting its running job.
    let queue = if no_worker {
        JobQueue::open_shared(jobs_dir.clone())
    } else {
        JobQueue::open(jobs_dir.clone())
    }
    .with_context(|| format!("could not initialize job queue in {}", jobs_dir.display()))?;

    // Retention: prune terminal jobs on startup and every 60 seconds afterwards.
    let retention = RetentionPolicy {
        max_age_ms: std::env::var("IMG2MESH_JOB_RETENTION_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| RetentionPolicy::default().max_age_ms),
        max_keep: std::env::var("IMG2MESH_JOB_RETENTION_MAX")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| RetentionPolicy::default().max_keep),
    };
    match queue.prune_terminal(retention) {
        Ok(0) => {}
        Ok(deleted) => println!("retention: pruned {deleted} terminal job(s)"),
        Err(error) => eprintln!("retention: prune failed: {error}"),
    }
    let retention_queue = queue.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            match retention_queue.prune_terminal(retention) {
                Ok(0) => {}
                Ok(deleted) => println!("retention: pruned {deleted} terminal job(s)"),
                Err(error) => eprintln!("retention: prune failed: {error}"),
            }
        }
    });

    if no_worker {
        println!(
            "in-process worker disabled (IMG2MESH_API_NO_WORKER); expecting a dedicated worker process"
        );
    } else {
        let stop = Arc::new(AtomicBool::new(false));
        tokio::spawn(run_worker(
            queue.clone(),
            std::time::Duration::from_millis(50),
            stop,
        ));
    }

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/v1/capabilities", get(capabilities))
        .route("/api/v1/relief", post(relief))
        .route("/api/v1/splats/validate", post(validate_splat))
        .route("/api/v1/crs/validate", post(validate_crs_endpoint))
        .route("/api/v1/jobs", post(submit_job).get(list_jobs))
        .route("/api/v1/jobs/{id}", get(job_status))
        .route("/api/v1/jobs/{id}/cancel", post(cancel_job))
        .route("/api/v1/jobs/{id}/artifact", get(job_artifact))
        .route(
            "/",
            get(|| async { Json(json!({"service": "img2mesh", "status": "ready"})) }),
        )
        .with_state(queue);

    // Loopback-only by default. LAN/public exposure requires an explicit future option
    // with authentication and an origin policy. The port is configurable for
    // environments where the default is occupied.
    let port: u16 = std::env::var("IMG2MESH_API_PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(8787);
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(address).await?;
    println!(
        "img2mesh API listening on http://{address} (jobs dir: {})",
        jobs_dir.display()
    );
    axum::serve(listener, app).await?;
    Ok(())
}
