use img2mesh_core::{
    BinaryMask, ProjectManifest, RuntimeCapabilities, extrude_binary_mask,
    geospatial::{CoordinateReferenceSystem, validate_crs},
    jobs::{JobQueue, JobRecord},
    project::{ArchiveFile, build_project_archive, content_hash},
};
use rmcp::{
    ServiceExt, handler::server::wrapper::Parameters, schemars, tool, tool_router, transport::stdio,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Maximum manifest size accepted by the project tools (10 MiB).
const MAX_MANIFEST_BYTES: u64 = 10 * 1024 * 1024;
/// Maximum total file bytes collected for an archive export (512 MiB, matching core).
const MAX_EXPORT_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum number of project files collected for an archive export.
const MAX_EXPORT_FILES: usize = 4096;
/// Default manifest file name inside a project directory (CLI convention).
const DEFAULT_MANIFEST_NAME: &str = "project.img2mesh.json";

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

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct InspectProjectArgs {
    /// Project directory relative to the allowed project root (IMG2MESH_PROJECT_ROOT).
    project_dir: String,
    /// Manifest file name inside the project directory.
    manifest_name: Option<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct ExportProjectArgs {
    /// Project directory relative to the allowed project root (IMG2MESH_PROJECT_ROOT).
    project_dir: String,
    /// Manifest file name inside the project directory.
    manifest_name: Option<String>,
    /// Archive output path relative to the allowed project root, e.g. "exports/project.zip".
    output_path: String,
}

/// Resolve the explicit allowed project root from the environment.
fn project_root_from_env() -> Result<PathBuf, String> {
    std::env::var("IMG2MESH_PROJECT_ROOT")
        .map(PathBuf::from)
        .map_err(|_| {
            "IMG2MESH_PROJECT_ROOT is not set; project tools require an explicit allowed project root".to_string()
        })
}

/// Resolve a relative path inside the allowed project root, rejecting escapes.
///
/// The candidate must already exist; the canonical result is guaranteed to be
/// inside the canonical root.
fn resolve_within_root(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative.trim().is_empty() {
        return Err("Path cannot be empty".to_string());
    }
    let canonical_root = root
        .canonicalize()
        .map_err(|error| format!("project root unavailable: {error}"))?;
    let candidate = root.join(relative);
    let canonical = candidate
        .canonicalize()
        .map_err(|_| format!("'{relative}' does not exist inside the project root"))?;
    if !canonical.starts_with(&canonical_root) {
        return Err(format!("'{relative}' escapes the project root"));
    }
    Ok(canonical)
}

/// Resolve an output path inside the allowed project root.
///
/// The parent directory must exist; the file itself may not.
fn resolve_output_within_root(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative.trim().is_empty() {
        return Err("Path cannot be empty".to_string());
    }
    let canonical_root = root
        .canonicalize()
        .map_err(|error| format!("project root unavailable: {error}"))?;
    let candidate = root.join(relative);
    let parent = candidate
        .parent()
        .ok_or_else(|| format!("'{relative}' has no parent directory"))?;
    let canonical_parent = parent
        .canonicalize()
        .map_err(|_| format!("parent of '{relative}' does not exist inside the project root"))?;
    if !canonical_parent.starts_with(&canonical_root) {
        return Err(format!("'{relative}' escapes the project root"));
    }
    let file_name = candidate
        .file_name()
        .ok_or_else(|| format!("'{relative}' has no file name"))?;
    Ok(canonical_parent.join(file_name))
}

/// Read a bounded manifest file from a project directory.
fn read_project_manifest(
    project_dir: &Path,
    manifest_name: &Option<String>,
) -> Result<ProjectManifest, String> {
    let name = manifest_name
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(DEFAULT_MANIFEST_NAME);
    // The manifest name is a caller-supplied path segment: reject traversal and
    // separators so it cannot escape the project directory.
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name.chars().any(char::is_control)
    {
        return Err(format!("manifest name '{name}' is not a safe file name"));
    }
    let manifest_path = project_dir.join(name);
    let metadata = fs::metadata(&manifest_path)
        .map_err(|_| format!("manifest '{name}' not found in project directory"))?;
    if metadata.len() > MAX_MANIFEST_BYTES {
        return Err(format!(
            "manifest '{name}' exceeds the {MAX_MANIFEST_BYTES} byte limit"
        ));
    }
    // Re-verify containment at the read site: the manifest path must
    // canonicalize to a location inside the project directory, closing any
    // symlink swap between resolution and read.
    let canonical_manifest = manifest_path
        .canonicalize()
        .map_err(|_| format!("manifest '{name}' is not reachable inside the project directory"))?;
    if !canonical_manifest.starts_with(project_dir) {
        return Err(format!("manifest '{name}' escapes the project directory"));
    }
    let contents = fs::read_to_string(&canonical_manifest)
        .map_err(|error| format!("could not read manifest '{name}': {error}"))?;
    serde_json::from_str::<ProjectManifest>(&contents)
        .map_err(|error| format!("manifest '{name}' is invalid: {error}"))
}

/// Collect capture and artifact files for an archive export, bounded in count and size.
fn collect_project_files(
    project_dir: &Path,
    manifest: &ProjectManifest,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total_bytes: u64 = 0;

    let push = |path: String,
                bytes: Vec<u8>,
                files: &mut Vec<(String, Vec<u8>)>,
                total_bytes: &mut u64|
     -> Result<(), String> {
        if files.len() >= MAX_EXPORT_FILES {
            return Err(format!(
                "project contains more than {MAX_EXPORT_FILES} files"
            ));
        }
        *total_bytes += bytes.len() as u64;
        if *total_bytes > MAX_EXPORT_TOTAL_BYTES {
            return Err(format!(
                "project files exceed the {MAX_EXPORT_TOTAL_BYTES} byte limit"
            ));
        }
        files.push((path, bytes));
        Ok(())
    };

    for capture in &manifest.captures {
        let relative = format!("captures/{}/{}", capture.id, capture.file_name);
        let path = project_dir.join(&relative);
        // Re-verify containment at the read site: every capture file must
        // canonicalize to a location inside the project directory.
        let canonical_path = path.canonicalize().map_err(|_| {
            format!("capture file '{relative}' is not reachable inside the project directory")
        })?;
        if !canonical_path.starts_with(project_dir) {
            return Err(format!(
                "capture file '{relative}' escapes the project directory"
            ));
        }
        let bytes = fs::read(&canonical_path)
            .map_err(|error| format!("could not read capture file '{relative}': {error}"))?;
        push(relative, bytes, &mut files, &mut total_bytes)?;
    }
    for artifact in &manifest.artifacts {
        let relative = format!("artifacts/{}", artifact.relative_path);
        let path = project_dir.join(&relative);
        // Re-verify containment at the read site: every artifact file must
        // canonicalize to a location inside the project directory.
        let canonical_path = path.canonicalize().map_err(|_| {
            format!("artifact file '{relative}' is not reachable inside the project directory")
        })?;
        if !canonical_path.starts_with(project_dir) {
            return Err(format!(
                "artifact file '{relative}' escapes the project directory"
            ));
        }
        let bytes = fs::read(&canonical_path)
            .map_err(|error| format!("could not read artifact file '{relative}': {error}"))?;
        push(relative, bytes, &mut files, &mut total_bytes)?;
    }

    Ok(files)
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

    #[tool(
        description = "Inspect an img2mesh project directory inside the allowed project root (IMG2MESH_PROJECT_ROOT): validate the manifest and report project, capture and artifact summaries as JSON. Read-only."
    )]
    fn inspect_project(&self, Parameters(args): Parameters<InspectProjectArgs>) -> String {
        let root = match project_root_from_env() {
            Ok(root) => root,
            Err(error) => return error,
        };
        let project_dir = match resolve_within_root(&root, &args.project_dir) {
            Ok(dir) => dir,
            Err(error) => return error,
        };
        let manifest = match read_project_manifest(&project_dir, &args.manifest_name) {
            Ok(manifest) => manifest,
            Err(error) => return error,
        };

        let validation = manifest.validate();
        let artifact_kinds: std::collections::BTreeMap<String, usize> = manifest
            .artifacts
            .iter()
            .fold(std::collections::BTreeMap::new(), |mut counts, artifact| {
                *counts
                    .entry(format!("{:?}", artifact.kind).to_lowercase())
                    .or_insert(0) += 1;
                counts
            });
        let capture_bytes: u64 = manifest
            .captures
            .iter()
            .map(|capture| capture.size_bytes)
            .sum();

        let summary = serde_json::json!({
            "project_dir": args.project_dir,
            "manifest_valid": validation.is_ok(),
            "validation_error": validation.as_ref().err().map(|error| error.to_string()),
            "project_id": manifest.project_id,
            "name": manifest.name,
            "schema_version": manifest.schema_version,
            "created_at": manifest.created_at,
            "coordinate_frame": manifest.coordinate_frame,
            "capture_count": manifest.captures.len(),
            "capture_bytes": capture_bytes,
            "artifact_count": manifest.artifacts.len(),
            "artifact_kinds": artifact_kinds,
        });
        serde_json::to_string_pretty(&summary)
            .unwrap_or_else(|error| format!("summary serialization failed: {error}"))
    }

    #[tool(
        description = "Export an img2mesh project directory inside the allowed project root (IMG2MESH_PROJECT_ROOT) as a bounded ZIP archive written to output_path. Requires the manifest plus every referenced capture and artifact file."
    )]
    fn export_project(&self, Parameters(args): Parameters<ExportProjectArgs>) -> String {
        let root = match project_root_from_env() {
            Ok(root) => root,
            Err(error) => return error,
        };
        let project_dir = match resolve_within_root(&root, &args.project_dir) {
            Ok(dir) => dir,
            Err(error) => return error,
        };
        let manifest = match read_project_manifest(&project_dir, &args.manifest_name) {
            Ok(manifest) => manifest,
            Err(error) => return error,
        };
        if let Err(error) = manifest.validate() {
            return format!("manifest validation failed: {error}");
        }

        let files = match collect_project_files(&project_dir, &manifest) {
            Ok(files) => files,
            Err(error) => return error,
        };
        let archive_files: Vec<ArchiveFile<'_>> = files
            .iter()
            .map(|(path, bytes)| ArchiveFile {
                path: path.as_str(),
                bytes: bytes.as_slice(),
            })
            .collect();
        let archive = match build_project_archive(&manifest, &archive_files) {
            Ok(archive) => archive,
            Err(error) => return format!("archive build failed: {error}"),
        };

        let output = match resolve_output_within_root(&root, &args.output_path) {
            Ok(output) => output,
            Err(error) => return error,
        };
        // Re-verify containment at the write site: the destination directory
        // must canonicalize inside the project root, closing any symlink swap
        // between resolution and write. The file name is taken from the
        // resolved path so the written target cannot differ from the checked
        // one.
        let canonical_root = match root.canonicalize() {
            Ok(root) => root,
            Err(error) => return format!("project root unavailable: {error}"),
        };
        let Some(output_parent_raw) = output.parent() else {
            return format!("'{}' has no parent directory", args.output_path);
        };
        let output_parent = match output_parent_raw.canonicalize() {
            Ok(parent) => parent,
            Err(_) => {
                return format!(
                    "parent of '{}' does not exist inside the project root",
                    args.output_path
                );
            }
        };
        if !output_parent.starts_with(&canonical_root) {
            return format!("'{}' escapes the project root", args.output_path);
        }
        let Some(output_file_name) = output.file_name() else {
            return format!("'{}' has no file name", args.output_path);
        };
        let output_file = output_parent.join(output_file_name);
        if let Err(error) = fs::write(&output_file, &archive) {
            return format!("could not write archive: {error}");
        }

        let summary = serde_json::json!({
            "output_path": args.output_path,
            "bytes": archive.len(),
            "sha256": content_hash(&archive),
            "file_count": files.len(),
        });
        serde_json::to_string_pretty(&summary)
            .unwrap_or_else(|error| format!("summary serialization failed: {error}"))
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let jobs_dir = jobs_dir_from_env();
    // MCP never runs a worker; open without crash recovery so concurrent
    // workers are not corrupted by MCP tool calls.
    let queue = JobQueue::open_shared(jobs_dir.clone()).map_err(|error| {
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
