use img2mesh_core::{
    BinaryMask, ProjectManifest, RuntimeCapabilities, extrude_binary_mask,
    geospatial::{CoordinateReferenceSystem, validate_crs},
    jobs::{JobQueue, JobRecord},
};
use rmcp::{
    ServiceExt, handler::server::wrapper::Parameters, schemars, tool, tool_router, transport::stdio,
};
use std::{path::PathBuf, sync::Arc};

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct ValidateManifestArgs {
    /// Complete JSON contents of a project manifest.
    manifest_json: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct ValidateCrsArgs {
    /// CRS name (e.g., "WGS 84").
    name: String,
    /// EPSG code (e.g., 4326); optional.
    epsg_code: Option<u32>,
    /// CRS type: "geographic", "projected" or "local".
    crs_type: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct ExtrudeMaskArgs {
    /// Silhouette width in pixels.
    width: u32,
    /// Silhouette height in pixels.
    height: u32,
    /// Row-major foreground mask; true marks object pixels.
    pixels: Vec<bool>,
    /// Extrusion depth in project-local units.
    depth: f32,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct SubmitJobArgs {
    /// Job kind: "relief".
    kind: String,
    /// Kind-specific parameters as a JSON object (for relief: "mask" and "depth").
    params: serde_json::Value,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct JobIdArgs {
    /// Job ID returned by submit_job.
    job_id: String,
}

#[derive(Clone)]
struct Img2MeshMcp {
    queue: Arc<JobQueue>,
}

fn jobs_dir_from_env() -> PathBuf {
    PathBuf::from(std::env::var("IMG2MESH_JOBS_DIR").unwrap_or_else(|_| "jobs".to_string()))
}

fn job_record_json(record: &JobRecord) -> String {
    serde_json::to_string_pretty(record)
        .unwrap_or_else(|error| format!("job serialization failed: {error}"))
}

#[tool_router(server_handler)]
impl Img2MeshMcp {
    #[tool(description = "Return implemented and planned img2mesh runtime capabilities.")]
    fn capabilities(&self) -> String {
        serde_json::to_string_pretty(&RuntimeCapabilities::current())
            .unwrap_or_else(|error| format!("capability serialization failed: {error}"))
    }

    #[tool(description = "Validate an img2mesh project manifest supplied as JSON.")]
    fn validate_project_manifest(
        &self,
        Parameters(args): Parameters<ValidateManifestArgs>,
    ) -> String {
        match serde_json::from_str::<ProjectManifest>(&args.manifest_json) {
            Ok(project) => match project.validate() {
                Ok(()) => format!("Valid project manifest: {}", project.name),
                Err(error) => format!("Manifest validation failed: {error}"),
            },
            Err(error) => format!("Manifest JSON is invalid: {error}"),
        }
    }
    #[tool(
        description = "Validate a coordinate reference system definition (name, optional EPSG code, type) and report errors."
    )]
    fn validate_crs(&self, Parameters(args): Parameters<ValidateCrsArgs>) -> String {
        let crs_type = match args.crs_type.as_str() {
            "geographic" => img2mesh_core::geospatial::CrsType::Geographic,
            "projected" => img2mesh_core::geospatial::CrsType::Projected,
            "local" => img2mesh_core::geospatial::CrsType::Local,
            other => {
                return format!(
                    "Unknown CRS type '{other}' (expected geographic, projected or local)"
                );
            }
        };
        let crs = CoordinateReferenceSystem {
            epsg_code: args.epsg_code,
            name: args.name.clone(),
            crs_type,
            wkt: None,
            proj_string: None,
        };
        match validate_crs(&crs) {
            Ok(()) => format!("CRS '{}' is valid", args.name),
            Err(error) => format!("CRS validation failed: {error}"),
        }
    }

    #[tool(
        description = "Extrude a user-confirmed binary silhouette into a deterministic 2.5D OBJ mesh. This does not infer hidden surfaces."
    )]
    fn extrude_mask(&self, Parameters(args): Parameters<ExtrudeMaskArgs>) -> String {
        let mask = BinaryMask {
            width: args.width,
            height: args.height,
            pixels: args.pixels,
        };
        match extrude_binary_mask(&mask, args.depth) {
            Ok(mesh) => mesh.to_obj(),
            Err(error) => format!("Relief generation failed: {error}"),
        }
    }

    #[tool(
        description = "Submit a durable job (kind + params) to the shared img2mesh job store and return the queued job record. The job is executed by a worker; poll job_status for progress."
    )]
    fn submit_job(&self, Parameters(args): Parameters<SubmitJobArgs>) -> String {
        match self.queue.submit(&args.kind, args.params) {
            Ok(record) => job_record_json(&record),
            Err(error) => format!("Job submission failed: {error}"),
        }
    }

    #[tool(
        description = "Return the current state, progress and artifact reference of a job as JSON."
    )]
    fn job_status(&self, Parameters(args): Parameters<JobIdArgs>) -> String {
        match self.queue.status(&args.job_id) {
            Ok(record) => job_record_json(&record),
            Err(error) => format!("Job status failed: {error}"),
        }
    }

    #[tool(description = "List all jobs in the shared job store ordered by creation time as JSON.")]
    fn list_jobs(&self) -> String {
        match self.queue.list() {
            Ok(records) => serde_json::to_string_pretty(&records)
                .unwrap_or_else(|error| format!("job list serialization failed: {error}")),
            Err(error) => format!("Job list failed: {error}"),
        }
    }

    #[tool(
        description = "Request cancellation of a queued or running job. Returns the updated job record."
    )]
    fn cancel_job(&self, Parameters(args): Parameters<JobIdArgs>) -> String {
        match self.queue.request_cancel(&args.job_id) {
            Ok(record) => job_record_json(&record),
            Err(error) => format!("Job cancellation failed: {error}"),
        }
    }

    #[tool(
        description = "Return the artifact contents of a completed job. For relief jobs this is OBJ text."
    )]
    fn job_artifact(&self, Parameters(args): Parameters<JobIdArgs>) -> String {
        match self.queue.read_artifact(&args.job_id) {
            Ok((format, contents)) => match String::from_utf8(contents) {
                Ok(text) => format!("format: {format}\n{text}"),
                Err(error) => format!(
                    "format: {format}\nbinary artifact ({} bytes)",
                    error.as_bytes().len()
                ),
            },
            Err(error) => format!("Artifact retrieval failed: {error}"),
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let jobs_dir = jobs_dir_from_env();
    let queue = JobQueue::open(jobs_dir.clone()).map_err(|error| {
        anyhow::anyhow!("could not open job store {}: {error}", jobs_dir.display())
    })?;
    let service = Img2MeshMcp {
        queue: Arc::new(queue),
    }
    .serve(stdio())
    .await?;
    service.waiting().await?;
    Ok(())
}
