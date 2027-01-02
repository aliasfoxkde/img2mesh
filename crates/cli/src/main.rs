mod bench;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use img2mesh_core::{
    BinaryMask, ProjectManifest, RuntimeCapabilities,
    artifact_io::{
        PointCloudFormat, detect_mesh_format, export_glb_parts, export_obj_parts,
        export_point_cloud_pcd, export_point_cloud_ply, export_stl_parts, parse_mesh,
        parse_point_cloud,
    },
    capture_qa::analyze_captures,
    dense_reconstruction::{estimate_depth, run_dense_reconstruction},
    extrude_binary_mask,
    gaussian_splat::{
        export_splat_bytes, export_splat_ply, parse_splat_data, validate_splat_cloud,
    },
    geospatial::{
        CoordinateReferenceSystem, CrsType, GcpObservation, GeoreferencingTransform, TransformType,
        compute_gcp_residuals, fit_transform_parameters, fit_transform_parameters_weighted,
        transform_mesh, transform_point_cloud, validate_crs,
    },
    jobs::{JobQueue, JobState, execute_job},
    mesh_generation::generate_mesh,
    reconstruction::{
        CaptureQaSettings, DensePointCloud, DenseReconstructionSettings, FeatureExtractionSettings,
        SfMResult, SfMSettings, SurfaceReconstructionMethod, SurfaceReconstructionSettings,
    },
    sfm::{extract_features, match_features, run_sfm},
};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Parser)]
#[command(
    name = "img2mesh",
    version,
    about = "Browser-first 3D reconstruction toolkit",
    long_about = "Browser-first 3D reconstruction toolkit.\n\n\
        Turns photographs into inspectable 3D assets: triangle meshes, point clouds and\n\
        Gaussian splats. Every command is non-interactive and scriptable; outputs are\n\
        selected by flag or file extension and JSON reports are written to --output paths.\n\n\
        Typical reconstruction pipeline:\n\
          img2mesh capture-qa --input <images> --output qa.json\n\
          img2mesh sfm --input <images> --output sfm.json\n\
          img2mesh dense-reconstruction --sfm-result sfm.json --input <images> --output dense.json\n\
          img2mesh mesh-generation --point-cloud dense.json --method poisson --output mesh.obj\n\
          img2mesh export-artifact --input mesh.obj --kind mesh --format stl --output mesh.stl"
)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Print the capabilities exposed by this build.
    Capabilities,
    /// Create a new project manifest.
    #[command(after_help = "Examples:\n  \
            img2mesh init --name \"Survey flight 1\" --output project.img2mesh.json\n  \
            img2mesh validate project.img2mesh.json")]
    Init {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "project.img2mesh.json")]
        output: PathBuf,
    },
    /// Validate a project manifest.
    Validate {
        #[arg(value_name = "MANIFEST")]
        manifest: PathBuf,
    },
    /// Extrude a user-confirmed binary silhouette into a deterministic 2.5D OBJ relief.
    #[command(after_help = "Examples:\n  \
            img2mesh relief --mask examples/masks/rounded-object.json --depth 0.2 --output relief.obj")]
    Relief {
        /// JSON file containing width, height and row-major boolean pixels.
        #[arg(long)]
        mask: PathBuf,
        /// Extrusion depth in project-local units.
        #[arg(long, default_value_t = 0.1)]
        depth: f32,
        /// Output mesh path; extension selects the format (obj, stl or glb).
        #[arg(long, default_value = "relief.obj")]
        output: PathBuf,
    },
    /// Segment a single image into a binary mask (border-background flood fill).
    #[command(after_help = "Examples:\n  \
            img2mesh segment --image photo.jpg --output mask.json\n  \
            img2mesh segment --image photo.jpg --tolerance 80 --min-component 32")]
    Segment {
        /// Input image (jpg/jpeg/png/webp).
        #[arg(long)]
        image: PathBuf,
        /// Output mask JSON path.
        #[arg(long, default_value = "mask.json")]
        output: PathBuf,
        /// Background colour tolerance (Euclidean RGB distance, 0–441).
        #[arg(long, default_value_t = 60)]
        tolerance: u16,
        /// Minimum foreground component size in pixels (speck removal).
        #[arg(long, default_value_t = 16)]
        min_component: usize,
        /// Longest working side; larger images are box-downsampled.
        #[arg(long, default_value_t = 512)]
        max_dimension: u32,
    },
    /// Run capture QA (blur, exposure, duplicates, overlap) on an image directory.
    #[command(after_help = "Examples:\n  \
            img2mesh capture-qa --input ./photos --output capture_qa_report.json\n  \
            img2mesh capture-qa --input ./photos --json")]
    CaptureQa {
        /// Input image directory.
        #[arg(long)]
        input: PathBuf,
        /// Output JSON report path.
        #[arg(long, default_value = "capture_qa_report.json")]
        output: PathBuf,
        /// Print the report as JSON on stdout instead of a human summary.
        #[arg(long)]
        json: bool,
    },
    /// Run sparse Structure-from-Motion on an image directory.
    #[command(
        visible_alias = "sfm",
        after_help = "Examples:\n  \
            img2mesh sfm --input ./photos --output sfm_result.json\n  \
            img2mesh sfm --input ./photos --json"
    )]
    SfM {
        /// Input image directory.
        #[arg(long)]
        input: PathBuf,
        /// Output JSON result path.
        #[arg(long, default_value = "sfm_result.json")]
        output: PathBuf,
        /// Print the result as JSON on stdout instead of a human summary.
        #[arg(long)]
        json: bool,
    },
    /// Run dense reconstruction from an SfM result and image directory.
    #[command(after_help = "Examples:\n  \
            img2mesh dense-reconstruction --sfm-result sfm_result.json --input ./photos --output dense_cloud.json")]
    DenseReconstruction {
        /// Input SfM result JSON path.
        #[arg(long)]
        sfm_result: PathBuf,
        /// Input image directory.
        #[arg(long)]
        input: PathBuf,
        /// Output dense point cloud JSON path.
        #[arg(long, default_value = "dense_cloud.json")]
        output: PathBuf,
    },
    /// Generate a mesh from a dense point cloud and write Wavefront OBJ.
    #[command(after_help = "Examples:\n  \
            img2mesh mesh-generation --point-cloud dense_cloud.json --method poisson --output mesh.obj\n  \
            img2mesh mesh-generation --point-cloud dense_cloud.json --method ball_pivoting --output mesh.obj")]
    MeshGeneration {
        /// Input dense point cloud JSON path.
        #[arg(long)]
        point_cloud: PathBuf,
        /// Surface reconstruction method: poisson, ball_pivoting, alpha_shapes.
        #[arg(long, default_value = "poisson")]
        method: String,
        /// Output mesh OBJ path.
        #[arg(long, default_value = "mesh.obj")]
        output: PathBuf,
    },
    /// Export a dense point cloud JSON or mesh file to an interchange format.
    #[command(after_help = "Examples:\n  \
            img2mesh export-artifact --input dense_cloud.json --kind point-cloud --format ply --output cloud.ply\n  \
            img2mesh export-artifact --input mesh.obj --kind mesh --format stl --output mesh.stl")]
    ExportArtifact {
        /// Input path: dense point cloud JSON (kind point-cloud) or mesh OBJ/STL (kind mesh).
        #[arg(long)]
        input: PathBuf,
        /// Artifact kind: point-cloud or mesh.
        #[arg(long)]
        kind: String,
        /// Output format: ply, xyz, pcd (point-cloud); obj, stl, glb (mesh).
        #[arg(long)]
        format: String,
        /// Output path.
        #[arg(long)]
        output: PathBuf,
    },
    /// Parse and validate a Gaussian splat file (PLY or .splat format).
    #[command(after_help = "Examples:\n  \
            img2mesh validate-splat examples/fixtures/splat-cluster.ply\n  \
            img2mesh validate-splat examples/fixtures/splat-cluster.ply --json")]
    ValidateSplat {
        /// Input splat file path (PLY or .splat).
        #[arg(value_name = "FILE")]
        file: PathBuf,
        /// Print the validation report as JSON on stdout instead of a human summary.
        #[arg(long)]
        json: bool,
    },
    /// Parse and validate an uncompressed LAS point cloud (ASPRS LAS 1.0–1.4).
    #[command(after_help = "Examples:\n  \
            img2mesh las-info survey.las\n  \
            img2mesh las-info survey.las --json")]
    LasInfo {
        /// Input LAS file path.
        #[arg(value_name = "FILE")]
        file: PathBuf,
        /// Print the report as JSON on stdout instead of a human summary.
        #[arg(long)]
        json: bool,
    },
    /// Decimate a mesh to a target triangle count using quadric edge collapse.
    #[command(after_help = "Examples:\n  \
            img2mesh decimate --input mesh.obj --target 10000 --output decimated.obj\n  \
            img2mesh decimate --input mesh.stl --target 5000 --ratio 0.5\n  \
            img2mesh decimate --input mesh.obj --target 1000 --json")]
    Decimate {
        /// Input mesh file (OBJ, STL or GLB).
        #[arg(long)]
        input: PathBuf,
        /// Target triangle count (overrides --ratio if both are given).
        #[arg(long)]
        target: Option<usize>,
        /// Target ratio (0.0–1.0) of the original triangle count.
        #[arg(long, conflicts_with = "target")]
        ratio: Option<f64>,
        /// Output mesh path; extension selects the format (obj, stl or glb).
        #[arg(long, default_value = "decimated.obj")]
        output: PathBuf,
        /// Print the report as JSON on stdout instead of a human summary.
        #[arg(long)]
        json: bool,
    },
    /// Validate a CRS definition.
    #[command(after_help = "Examples:\n  \
            img2mesh validate-crs --name \"WGS 84\" --epsg 4326 --crs-type geographic")]
    ValidateCrs {
        /// CRS name.
        #[arg(long)]
        name: String,
        /// EPSG code (optional).
        #[arg(long)]
        epsg: Option<u32>,
        /// CRS type: geographic, projected, local.
        #[arg(long)]
        crs_type: String,
    },
    /// Apply a georeferencing transform to a point cloud and report residuals against GCP observations.
    #[command(after_help = "Examples:\n  \
            img2mesh georeference --input cloud.ply --transform transform.json --gcps gcps.json --output georeferenced.ply")]
    Georeference {
        /// Input point cloud: PLY, XYZ or dense point-cloud JSON.
        #[arg(long)]
        input: PathBuf,
        /// Georeferencing transform JSON (GeoreferencingTransform).
        #[arg(long)]
        transform: PathBuf,
        /// Optional GCP observations JSON: array of {gcp_id, source_position, target_position}.
        #[arg(long)]
        gcps: Option<PathBuf>,
        /// Output path; format selected by extension: .ply, .xyz or .json.
        #[arg(long, default_value = "georeferenced.ply")]
        output: PathBuf,
    },
    /// Fit georeferencing transform parameters from ground-control observations.
    #[command(after_help = "Examples:\n  \
            img2mesh fit-transform --gcps gcps.json --type affine --output fitted_transform.json\n  \
            img2mesh fit-transform --gcps gcps.json --type helmert --weighted --output fitted.json")]
    FitTransform {
        /// GCP observations JSON: array of {gcp_id, source_position, target_position, accuracy_m?}.
        #[arg(long)]
        gcps: PathBuf,
        /// Transform type to fit: affine or helmert.
        #[arg(long, default_value = "affine")]
        r#type: String,
        /// Weight observations by declared accuracy_m (inverse variance); RTK/PPK
        /// fixes dominate the fit over less accurate manual GCPs.
        #[arg(long)]
        weighted: bool,
        /// Source CRS name.
        #[arg(long, default_value = "Source frame")]
        source_crs_name: String,
        /// Source CRS EPSG code.
        #[arg(long)]
        source_epsg: Option<u32>,
        /// Target CRS name.
        #[arg(long, default_value = "Target frame")]
        target_crs_name: String,
        /// Target CRS EPSG code.
        #[arg(long)]
        target_epsg: Option<u32>,
        /// Output path for the fitted GeoreferencingTransform JSON.
        #[arg(long, default_value = "fitted_transform.json")]
        output: PathBuf,
    },
    /// Validate a model package manifest and verify its files.
    #[command(after_help = "Examples:\n  \
            img2mesh validate-model-package manifest.json --package-dir ./model --strict")]
    ValidateModelPackage {
        /// Model package manifest JSON path.
        #[arg(value_name = "MANIFEST")]
        manifest: PathBuf,
        /// Package directory containing the declared files.
        #[arg(long)]
        package_dir: PathBuf,
        /// Reject files present in the package directory but not declared in the manifest.
        #[arg(long)]
        strict: bool,
    },
    /// Evaluate a model package manifest against the quantization, backend-coverage and resolution policies.
    #[command(after_help = "Examples:\n  \
            img2mesh evaluate-model examples/fixtures/model-package-manifest.json\n  \
            img2mesh evaluate-model manifest.json --json")]
    EvaluateModel {
        /// Model package manifest JSON path.
        #[arg(value_name = "MANIFEST")]
        manifest: PathBuf,
        /// Print the evaluation report as JSON on stdout instead of a human summary.
        #[arg(long)]
        json: bool,
    },
    /// Run deterministic core benchmarks over checked-in fixtures.
    #[command(after_help = "Examples:\n  \
            img2mesh bench --fixtures examples --iterations 100 --output bench_report.json\n  \
            img2mesh bench --iterations 10 --json")]
    Bench {
        /// Fixtures root directory (contains fixtures/ and masks/).
        #[arg(long, default_value = "examples")]
        fixtures: PathBuf,
        /// Timed iterations per benchmark (one warmup run precedes them).
        #[arg(long, default_value_t = 100)]
        iterations: u32,
        /// Output JSON report path.
        #[arg(long, default_value = "bench_report.json")]
        output: PathBuf,
        /// Print the report as JSON on stdout instead of a human summary.
        #[arg(long)]
        json: bool,
    },
    /// Run a dedicated job worker against the shared job store until interrupted.
    Worker {
        /// Poll interval in milliseconds when the store is idle.
        #[arg(long, default_value_t = 50)]
        tick_ms: u64,
    },
    /// Manage durable reconstruction jobs in the shared job store.
    Jobs {
        #[command(subcommand)]
        jobs: JobsCommand,
    },
}

#[derive(Debug, Subcommand)]
enum JobsCommand {
    /// Submit a job (for example a relief extrusion) to the shared job store.
    #[command(after_help = "Examples:\n  \
            img2mesh jobs submit --kind relief --params-file params.json\n  \
            img2mesh jobs submit --kind relief --params '{\"mask\":{\"width\":1,\"height\":1,\"pixels\":[true]},\"depth\":0.5}'")]
    Submit {
        /// Job kind: relief.
        #[arg(long)]
        kind: String,
        /// Inline JSON parameters.
        #[arg(long, conflicts_with = "params_file")]
        params: Option<String>,
        /// JSON file containing the parameters.
        #[arg(long, conflicts_with = "params")]
        params_file: Option<PathBuf>,
        /// Print the queued job record as JSON on stdout.
        #[arg(long)]
        json: bool,
    },
    /// List jobs in the shared job store, newest first.
    #[command(after_help = "Examples:\n  \
            img2mesh jobs list\n  \
            img2mesh jobs list --state queued --json")]
    List {
        /// Filter by state: queued, running, completed, failed or cancelled.
        #[arg(long)]
        state: Option<String>,
        /// Print the job list as JSON on stdout.
        #[arg(long)]
        json: bool,
    },
    /// Show one job's state, progress and artifact reference.
    #[command(after_help = "Examples:\n  \
            img2mesh jobs status <job-id>")]
    Status {
        /// Job ID.
        #[arg(value_name = "JOB_ID")]
        id: String,
        /// Print the job record as JSON on stdout.
        #[arg(long)]
        json: bool,
    },
    /// Request cancellation of a queued or running job.
    #[command(after_help = "Examples:\n  \
            img2mesh jobs cancel <job-id>")]
    Cancel {
        /// Job ID.
        #[arg(value_name = "JOB_ID")]
        id: String,
    },
    /// Re-queue a failed or cancelled job for another execution attempt.
    #[command(after_help = "Examples:\n  \
            img2mesh jobs resume <job-id>")]
    Resume {
        /// Job ID.
        #[arg(value_name = "JOB_ID")]
        id: String,
        /// Print the resumed job record as JSON on stdout.
        #[arg(long)]
        json: bool,
    },
    /// Write a completed job's artifact to a file.
    #[command(after_help = "Examples:\n  \
            img2mesh jobs artifact <job-id> --output relief.obj")]
    Artifact {
        /// Job ID.
        #[arg(value_name = "JOB_ID")]
        id: String,
        /// Output path; the artifact format is reported on stdout.
        #[arg(long)]
        output: PathBuf,
    },
}

fn jobs_dir() -> PathBuf {
    PathBuf::from(std::env::var("IMG2MESH_JOBS_DIR").unwrap_or_else(|_| "jobs".to_string()))
}

fn job_state_name(state: &JobState) -> &'static str {
    match state {
        JobState::Queued => "queued",
        JobState::Running => "running",
        JobState::Completed => "completed",
        JobState::Failed => "failed",
        JobState::Cancelled => "cancelled",
    }
}

fn parse_state_filter(name: &str) -> Result<JobState> {
    match name {
        "queued" => Ok(JobState::Queued),
        "running" => Ok(JobState::Running),
        "completed" => Ok(JobState::Completed),
        "failed" => Ok(JobState::Failed),
        "cancelled" => Ok(JobState::Cancelled),
        other => bail!(
            "unknown job state '{other}' (expected queued, running, completed, failed or cancelled)"
        ),
    }
}

/// Load decodable images from a directory, sorted by file name.
fn load_images(dir: &Path) -> Result<Vec<(String, image::DynamicImage)>> {
    if !dir.is_dir() {
        bail!("input directory does not exist: {}", dir.display());
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .with_context(|| format!("could not read directory {}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "jpg" | "jpeg" | "png" | "webp"
                    )
                })
                .unwrap_or(false)
        })
        .collect();
    entries.sort();

    let mut images = Vec::with_capacity(entries.len());
    for path in entries {
        let image = image::open(&path)
            .with_context(|| format!("could not decode image {}", path.display()))?;
        let id = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("image")
            .to_string();
        images.push((id, image));
    }
    if images.is_empty() {
        bail!(
            "no decodable images (jpg/jpeg/png/webp) found in {}",
            dir.display()
        );
    }
    Ok(images)
}

fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    fs::write(path, serde_json::to_vec_pretty(value)?)
        .with_context(|| format!("could not write {}", path.display()))
}

/// Recursively collect files under `dir`, keyed by their path relative to `root`.
fn collect_package_files(
    root: &Path,
    dir: &Path,
    out: &mut std::collections::HashMap<String, Vec<u8>>,
) -> Result<()> {
    for entry in fs::read_dir(dir).with_context(|| format!("could not read {}", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_package_files(root, &path, out)?;
        } else if path.is_file() {
            let relative = path
                .strip_prefix(root)
                .with_context(|| format!("path {} escaped package root", path.display()))?;
            let key = relative
                .to_str()
                .map(|s| s.replace('\\', "/"))
                .unwrap_or_else(|| relative.to_string_lossy().replace('\\', "/"));
            let bytes =
                fs::read(&path).with_context(|| format!("could not read {}", path.display()))?;
            out.insert(key, bytes);
        }
    }
    Ok(())
}

fn parse_method(name: &str) -> Result<SurfaceReconstructionMethod> {
    match name {
        "poisson" => Ok(SurfaceReconstructionMethod::Poisson),
        "ball_pivoting" => Ok(SurfaceReconstructionMethod::BallPivoting),
        "alpha_shapes" => Ok(SurfaceReconstructionMethod::AlphaShapes),
        other => bail!(
            "unknown surface reconstruction method '{other}' (expected poisson, ball_pivoting or alpha_shapes)"
        ),
    }
}

fn main() -> Result<()> {
    match Args::parse().command {
        Command::Capabilities => {
            println!(
                "{}",
                serde_json::to_string_pretty(&RuntimeCapabilities::current())?
            );
        }
        Command::Init { name, output } => {
            let epoch = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs();
            let manifest =
                ProjectManifest::new(format!("project-{epoch}"), name, format!("unix:{epoch}"));
            manifest
                .validate()
                .context("new project manifest failed validation")?;
            if let Some(parent) = output
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .filter(|parent| !parent.is_dir())
            {
                bail!(
                    "output directory does not exist: {} (create it first, e.g. mkdir -p {})",
                    parent.display(),
                    parent.display()
                );
            }
            fs::write(&output, serde_json::to_vec_pretty(&manifest)?)
                .with_context(|| format!("could not write {}", output.display()))?;
            println!("Created {}", output.display());
        }
        Command::Validate { manifest } => {
            let contents = fs::read_to_string(&manifest)
                .with_context(|| format!("could not read {}", manifest.display()))?;
            let project: ProjectManifest = serde_json::from_str(&contents)
                .with_context(|| format!("invalid JSON in {}", manifest.display()))?;
            project
                .validate()
                .context("project manifest validation failed")?;
            println!("Valid img2mesh project: {}", project.name);
        }
        Command::Bench {
            fixtures,
            iterations,
            output,
            json,
        } => {
            let report = bench::run(&fixtures, iterations).context("benchmark run failed")?;
            write_json(&output, &report)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Ran {} benchmark(s) x {} iterations; report at {}",
                    report.benchmarks.len(),
                    report.iterations,
                    output.display()
                );
                for result in &report.benchmarks {
                    println!(
                        "  {:<24} min {:>8.3} ms  mean {:>8.3} ms  max {:>8.3} ms",
                        result.name, result.min_ms, result.mean_ms, result.max_ms
                    );
                }
            }
        }
        Command::ValidateModelPackage {
            manifest,
            package_dir,
            strict,
        } => {
            let contents = fs::read_to_string(&manifest)
                .with_context(|| format!("could not read {}", manifest.display()))?;
            let package: img2mesh_core::model_package::ModelPackageManifest =
                serde_json::from_str(&contents)
                    .with_context(|| format!("invalid JSON in {}", manifest.display()))?;
            package
                .validate()
                .context("model package manifest validation failed")?;
            if !package_dir.is_dir() {
                bail!(
                    "package directory does not exist: {}",
                    package_dir.display()
                );
            }
            let mut files = std::collections::HashMap::new();
            collect_package_files(&package_dir, &package_dir, &mut files).with_context(|| {
                format!("could not read package directory {}", package_dir.display())
            })?;
            img2mesh_core::model_package::verify_package_files(&package, &files, strict)
                .context("model package file verification failed")?;
            println!(
                "Valid model package: {} v{} ({} file(s))",
                package.model_id,
                package.version,
                package.files.len()
            );
        }
        Command::EvaluateModel { manifest, json } => {
            let contents = fs::read_to_string(&manifest)
                .with_context(|| format!("could not read {}", manifest.display()))?;
            let package: img2mesh_core::model_package::ModelPackageManifest =
                serde_json::from_str(&contents)
                    .with_context(|| format!("invalid JSON in {}", manifest.display()))?;
            package
                .validate()
                .context("model package manifest validation failed")?;
            let report = img2mesh_core::inference_eval::evaluate_model_package(&package);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Model evaluation: {} v{} (family {})",
                    report.model_id, report.model_version, report.family_id
                );
                if report.quantizations.is_empty() {
                    println!("Quantization records: 0 (nothing to evaluate)");
                } else {
                    println!("Quantization records: {}", report.quantizations.len());
                    for verdict in &report.quantizations {
                        println!(
                            "  {} (baseline {}): {}",
                            verdict.method,
                            verdict.baseline_method,
                            if verdict.passed { "PASS" } else { "FAIL" }
                        );
                        println!(
                            "    quality parity {:.3} (min {:.2}), performance {:.2}x, memory {:.2}x",
                            verdict.quality_parity,
                            img2mesh_core::inference_eval::MIN_QUALITY_PARITY,
                            verdict.performance_ratio,
                            verdict.memory_ratio
                        );
                        for entry in &verdict.backend_coverage {
                            let status = match entry.passed {
                                Some(true) => "PASS",
                                Some(false) => "FAIL",
                                None => "MISSING",
                            };
                            println!(
                                "    backend {} ({}): {}",
                                entry.backend,
                                if entry.required {
                                    "required"
                                } else {
                                    "informational"
                                },
                                status
                            );
                        }
                        for reason in &verdict.reasons {
                            println!("    - {reason}");
                        }
                    }
                }
                let policy = &report.resolution_policy;
                if policy.applicable {
                    println!(
                        "Resolution policy ({} 1024-only): {}",
                        policy.family_id,
                        if policy.compliant { "PASS" } else { "FAIL" }
                    );
                    match policy.declared_dimensions {
                        Some([width, height]) => {
                            println!("    declared input dimensions: [{width}, {height}]")
                        }
                        None => println!("    declared input dimensions: none"),
                    }
                    println!(
                        "    512 selector present: {}",
                        if policy.has_512_selector { "yes" } else { "no" }
                    );
                    for reason in &policy.reasons {
                        println!("    - {reason}");
                    }
                } else {
                    println!(
                        "Resolution policy: not applicable (family {})",
                        policy.family_id
                    );
                }
                println!("Overall: {}", if report.passed { "PASS" } else { "FAIL" });
                for reason in &report.reasons {
                    println!("  - {reason}");
                }
            }
            if !report.passed {
                bail!(
                    "model evaluation failed with {} reason(s)",
                    report.reasons.len()
                );
            }
        }
        Command::Relief {
            mask,
            depth,
            output,
        } => {
            let contents = fs::read_to_string(&mask)
                .with_context(|| format!("could not read {}", mask.display()))?;
            let binary_mask: BinaryMask = serde_json::from_str(&contents)
                .with_context(|| format!("invalid mask JSON in {}", mask.display()))?;
            let mesh = extrude_binary_mask(&binary_mask, depth)
                .context("could not extrude binary mask")?;
            fs::write(&output, mesh.to_obj())
                .with_context(|| format!("could not write {}", output.display()))?;
            println!(
                "Wrote {} vertices and {} triangles to {}",
                mesh.vertices.len(),
                mesh.triangles.len(),
                output.display()
            );
        }
        Command::Segment {
            image,
            output,
            tolerance,
            min_component,
            max_dimension,
        } => {
            let decoded = image::open(&image)
                .with_context(|| format!("could not decode image {}", image.display()))?;
            let rgb = decoded.to_rgb8();
            let (width, height) = rgb.dimensions();
            let options = img2mesh_core::segmentation::SegmentationOptions {
                color_tolerance: tolerance,
                min_component_pixels: min_component,
                max_dimension,
            };
            let (mask, report) = img2mesh_core::segmentation::segment_subject(
                rgb.as_raw(),
                (width, height),
                &options,
            )
            .context("segmentation failed")?;
            write_json(&output, &mask)?;
            println!(
                "Segmented {}: {}×{} mask, {} object pixels, background {:?}, {} speck pixels removed{}",
                image.display(),
                report.mask_width,
                report.mask_height,
                report.object_pixels,
                report.background_color,
                report.removed_speck_pixels,
                if report.downsampled {
                    ", downsampled"
                } else {
                    ""
                }
            );
        }
        Command::CaptureQa {
            input,
            output,
            json,
        } => {
            let images = load_images(&input)?;
            let results = analyze_captures(&images, &CaptureQaSettings::default())
                .map_err(|error| anyhow::anyhow!("capture QA failed: {error}"))?;
            let flagged = results
                .iter()
                .filter(|result| {
                    !result.duplicates.is_empty()
                        || result.blur_score < CaptureQaSettings::default().blur_threshold
                        || result.overlap_score < CaptureQaSettings::default().min_overlap
                })
                .count();
            write_json(&output, &results)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&results)?);
            } else {
                println!(
                    "Analyzed {} images ({} flagged); report at {}",
                    results.len(),
                    flagged,
                    output.display()
                );
            }
        }
        Command::SfM {
            input,
            output,
            json,
        } => {
            let images = load_images(&input)?;
            let feature_settings = FeatureExtractionSettings::default();
            let mut features = Vec::with_capacity(images.len());
            for (id, image) in &images {
                features.push(
                    extract_features(id, image, &feature_settings).map_err(|error| {
                        anyhow::anyhow!("feature extraction failed for {id}: {error}")
                    })?,
                );
            }
            let mut matches = Vec::new();
            for i in 0..features.len() {
                for j in (i + 1)..features.len() {
                    matches
                        .push(match_features(&features[i], &features[j]).map_err(|error| {
                            anyhow::anyhow!("feature matching failed: {error}")
                        })?);
                }
            }
            let result = run_sfm(&features, &matches, &SfMSettings::default())
                .map_err(|error| anyhow::anyhow!("SfM failed: {error}"))?;
            write_json(&output, &result)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&result)?);
            } else {
                println!(
                    "SfM registered {}/{} images ({} landmarks, mean reprojection error {:.3}); result at {}",
                    result.registered_image_count,
                    result.registered_image_count + result.unregistered_image_count,
                    result.landmarks.len(),
                    result.total_reprojection_error,
                    output.display()
                );
            }
        }
        Command::DenseReconstruction {
            sfm_result,
            input,
            output,
        } => {
            let contents = fs::read_to_string(&sfm_result)
                .with_context(|| format!("could not read {}", sfm_result.display()))?;
            let sfm: SfMResult = serde_json::from_str(&contents)
                .with_context(|| format!("invalid SfM JSON in {}", sfm_result.display()))?;
            let images = load_images(&input)?;
            let settings = DenseReconstructionSettings::default();
            let mut depth_maps = Vec::new();
            for camera in &sfm.cameras {
                let (_, image) = images
                    .iter()
                    .find(|(id, _)| id == &camera.image_id)
                    .with_context(|| {
                        format!("image {} not found in {}", camera.image_id, input.display())
                    })?;
                depth_maps.push(
                    estimate_depth(&camera.image_id, image, &settings)
                        .map_err(|error| anyhow::anyhow!("depth estimation failed: {error}"))?,
                );
            }
            let cloud = run_dense_reconstruction(&depth_maps, &settings)
                .map_err(|error| anyhow::anyhow!("dense reconstruction failed: {error}"))?;
            write_json(&output, &cloud)?;
            println!(
                "Dense reconstruction produced {} points; cloud at {}",
                cloud.positions.len(),
                output.display()
            );
        }
        Command::MeshGeneration {
            point_cloud,
            method,
            output,
        } => {
            let surface_method = parse_method(&method)?;
            let contents = fs::read_to_string(&point_cloud)
                .with_context(|| format!("could not read {}", point_cloud.display()))?;
            let cloud: DensePointCloud = serde_json::from_str(&contents).with_context(|| {
                format!("invalid point cloud JSON in {}", point_cloud.display())
            })?;
            let settings = SurfaceReconstructionSettings {
                method: surface_method,
                ..SurfaceReconstructionSettings::default()
            };
            let mesh = generate_mesh(&cloud, &settings)
                .map_err(|error| anyhow::anyhow!("mesh generation failed: {error}"))?;
            fs::write(
                &output,
                export_obj_parts(&mesh.vertices, &mesh.normals, &mesh.uvs, &mesh.triangles),
            )
            .with_context(|| format!("could not write {}", output.display()))?;
            println!(
                "Generated {} vertices and {} triangles via {}; OBJ at {}",
                mesh.vertices.len(),
                mesh.triangles.len(),
                method,
                output.display()
            );
        }
        Command::ExportArtifact {
            input,
            kind,
            format,
            output,
        } => match kind.as_str() {
            "point-cloud" => {
                let contents = fs::read_to_string(&input)
                    .with_context(|| format!("could not read {}", input.display()))?;
                let cloud: DensePointCloud = serde_json::from_str(&contents)
                    .with_context(|| format!("invalid point cloud JSON in {}", input.display()))?;
                let data = match format.as_str() {
                    "ply" => export_point_cloud_ply(&cloud),
                    "xyz" => {
                        let mut text = String::new();
                        for p in &cloud.positions {
                            text.push_str(&format!("{} {} {}\n", p[0], p[1], p[2]));
                        }
                        text.into_bytes()
                    }
                    "pcd" => export_point_cloud_pcd(&cloud),
                    _ => bail!(
                        "unsupported point-cloud format '{format}' (expected ply, xyz or pcd)"
                    ),
                };
                fs::write(&output, data)
                    .with_context(|| format!("could not write {}", output.display()))?;
                println!(
                    "Exported {} points as {format} to {}",
                    cloud.positions.len(),
                    output.display()
                );
            }
            "mesh" => {
                let data = fs::read(&input)
                    .with_context(|| format!("could not read {}", input.display()))?;
                let format_in = detect_mesh_format(&data).ok_or_else(|| {
                    anyhow::anyhow!("could not detect mesh format of {}", input.display())
                })?;
                let mesh = parse_mesh(&data, format_in)
                    .map_err(|error| anyhow::anyhow!("mesh parse failed: {error}"))?;
                let out = match format.as_str() {
                    "obj" => {
                        export_obj_parts(&mesh.vertices, &mesh.normals, &mesh.uvs, &mesh.triangles)
                            .into_bytes()
                    }
                    "stl" => export_stl_parts(&mesh.vertices, &mesh.triangles),
                    "glb" => {
                        export_glb_parts(&mesh.vertices, &mesh.normals, &mesh.uvs, &mesh.triangles)
                    }
                    _ => bail!("unsupported mesh format '{format}' (expected obj, stl or glb)"),
                };
                fs::write(&output, out)
                    .with_context(|| format!("could not write {}", output.display()))?;
                println!(
                    "Exported {} triangles as {format} to {}",
                    mesh.triangles.len(),
                    output.display()
                );
            }
            "splat" => {
                let data = fs::read(&input)
                    .with_context(|| format!("could not read {}", input.display()))?;
                let cloud = parse_splat_data(&data)
                    .map_err(|error| anyhow::anyhow!("splat parse failed: {error}"))?;
                let out = match format.as_str() {
                    "ply" => export_splat_ply(&cloud),
                    "splat" => export_splat_bytes(&cloud),
                    _ => bail!("unsupported splat format '{format}' (expected ply or splat)"),
                };
                fs::write(&output, out)
                    .with_context(|| format!("could not write {}", output.display()))?;
                println!(
                    "Exported {} splats as {format} to {}",
                    cloud.splats.len(),
                    output.display()
                );
            }
            _ => bail!("unknown artifact kind '{kind}' (expected point-cloud, mesh or splat)"),
        },
        Command::ValidateSplat { file, json } => {
            let data =
                fs::read(&file).with_context(|| format!("could not read {}", file.display()))?;
            let cloud = parse_splat_data(&data)
                .map_err(|error| anyhow::anyhow!("splat parse failed: {error}"))?;
            let report = validate_splat_cloud(&cloud);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Splats: {} (valid: {})", report.splat_count, report.valid);
                for warning in &report.warnings {
                    println!("warning: {warning}");
                }
                for error in &report.errors {
                    eprintln!("error: {error}");
                }
            }
            if !report.valid {
                bail!(
                    "splat validation failed with {} error(s)",
                    report.errors.len()
                );
            }
        }
        Command::LasInfo { file, json } => {
            let data =
                fs::read(&file).with_context(|| format!("could not read {}", file.display()))?;
            let cloud = img2mesh_core::las::parse_las(&data)
                .map_err(|error| anyhow::anyhow!("LAS parse failed: {error}"))?;
            let validation = img2mesh_core::las::validate_las(&cloud);
            let h = &cloud.header;
            if json {
                let report = serde_json::json!({
                    "version": format!("{}.{}", h.version_major, h.version_minor),
                    "system_identifier": h.system_identifier,
                    "generating_software": h.generating_software,
                    "point_format": h.point_data_record_format,
                    "point_count": cloud.points.len(),
                    "scale": [h.scale_x, h.scale_y, h.scale_z],
                    "offset": [h.offset_x, h.offset_y, h.offset_z],
                    "crs_wkt": cloud.crs_wkt,
                    "valid": validation.valid,
                    "issues": validation.issues,
                    "withheld_points": validation.withheld_points,
                    "bounding_box": validation.bounding_box,
                });
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("LAS {}.{}", h.version_major, h.version_minor);
                println!("  System: {}", h.system_identifier);
                println!("  Software: {}", h.generating_software);
                println!("  Point format: {}", h.point_data_record_format);
                println!("  Points: {}", cloud.points.len());
                println!(
                    "  Scale: {:.6} {:.6} {:.6}",
                    h.scale_x, h.scale_y, h.scale_z
                );
                println!(
                    "  Offset: {:.3} {:.3} {:.3}",
                    h.offset_x, h.offset_y, h.offset_z
                );
                if let Some(wkt) = &cloud.crs_wkt {
                    println!("  CRS: {wkt}");
                }
                if let Some(bb) = validation.bounding_box {
                    println!(
                        "  Bounds: [{:.3}, {:.3}, {:.3}] – [{:.3}, {:.3}, {:.3}]",
                        bb[0], bb[1], bb[2], bb[3], bb[4], bb[5]
                    );
                }
                println!("  Valid: {}", validation.valid);
                for issue in &validation.issues {
                    eprintln!("  issue: {issue}");
                }
            }
            if !validation.valid {
                bail!(
                    "LAS validation failed with {} issue(s)",
                    validation.issues.len()
                );
            }
        }
        Command::Decimate {
            input,
            target,
            ratio,
            output,
            json,
        } => {
            let data =
                fs::read(&input).with_context(|| format!("could not read {}", input.display()))?;
            let format = match input.extension().and_then(|e| e.to_str()) {
                Some("stl") => img2mesh_core::artifact_io::MeshFormat::Stl,
                Some("glb") => img2mesh_core::artifact_io::MeshFormat::Glb,
                _ => img2mesh_core::artifact_io::MeshFormat::Obj,
            };
            let imported = img2mesh_core::artifact_io::parse_mesh(&data, format)
                .map_err(|error| anyhow::anyhow!("mesh parse failed: {error}"))?;
            let mesh = img2mesh_core::reconstruction::MeshGenerationResult {
                vertices: imported.vertices.clone(),
                triangles: imported.triangles.clone(),
                normals: imported.normals,
                uvs: imported.uvs,
                method: img2mesh_core::reconstruction::SurfaceReconstructionMethod::AlphaShapes,
                quality: img2mesh_core::reconstruction::MeshQualityMetrics {
                    vertex_count: imported.vertices.len(),
                    triangle_count: imported.triangles.len(),
                    watertight: false,
                    genus: 0,
                    average_edge_length: 0.0,
                    bounding_box: [0.0; 6],
                },
            };
            let current = mesh.triangles.len();
            let target_count = if let Some(t) = target {
                t
            } else if let Some(r) = ratio {
                ((current as f64) * r).round() as usize
            } else {
                bail!("either --target or --ratio must be specified");
            };
            let decimated = img2mesh_core::decimation::decimate_mesh(&mesh, target_count)
                .map_err(|error| anyhow::anyhow!("decimation failed: {error}"))?;
            let out_format = match output.extension().and_then(|e| e.to_str()) {
                Some("stl") => "stl",
                Some("glb") => "glb",
                _ => "obj",
            };
            let exported = match out_format {
                "stl" => img2mesh_core::artifact_io::export_mesh_stl(&decimated),
                "glb" => img2mesh_core::artifact_io::export_mesh_glb(&decimated),
                _ => img2mesh_core::artifact_io::export_mesh_obj(&decimated).into_bytes(),
            };
            fs::write(&output, exported)
                .with_context(|| format!("could not write {}", output.display()))?;
            if json {
                let report = serde_json::json!({
                    "input": input.display().to_string(),
                    "output": output.display().to_string(),
                    "input_format": match format {
                        img2mesh_core::artifact_io::MeshFormat::Obj => "obj",
                        img2mesh_core::artifact_io::MeshFormat::Stl => "stl",
                        img2mesh_core::artifact_io::MeshFormat::Glb => "glb",
                    },
                    "output_format": out_format,
                    "target_triangles": target_count,
                    "triangles_before": current,
                    "triangles_after": decimated.triangles.len(),
                    "vertices_before": mesh.vertices.len(),
                    "vertices_after": decimated.vertices.len(),
                    "reduction_ratio": if current > 0 {
                        decimated.triangles.len() as f64 / current as f64
                    } else {
                        0.0
                    },
                });
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Decimated {} triangles to {} triangles; wrote {}",
                    current,
                    decimated.triangles.len(),
                    output.display()
                );
            }
        }
        Command::ValidateCrs {
            name,
            epsg,
            crs_type,
        } => {
            let crs = CoordinateReferenceSystem {
                epsg_code: epsg,
                name: name.clone(),
                crs_type: match crs_type.as_str() {
                    "geographic" => CrsType::Geographic,
                    "projected" => CrsType::Projected,
                    "local" => CrsType::Local,
                    other => bail!(
                        "unknown CRS type '{other}' (expected geographic, projected or local)"
                    ),
                },
                wkt: None,
                proj_string: None,
            };
            validate_crs(&crs)
                .map_err(|error| anyhow::anyhow!("CRS validation failed: {error}"))?;
            println!("CRS '{}' is valid", name);
        }
        Command::Georeference {
            input,
            transform,
            gcps,
            output,
        } => {
            let transform_contents = fs::read_to_string(&transform)
                .with_context(|| format!("could not read {}", transform.display()))?;
            let geotransform: GeoreferencingTransform = serde_json::from_str(&transform_contents)
                .with_context(|| {
                format!("invalid transform JSON in {}", transform.display())
            })?;
            validate_crs(&geotransform.source_crs)
                .map_err(|error| anyhow::anyhow!("source CRS invalid: {error}"))?;
            validate_crs(&geotransform.target_crs)
                .map_err(|error| anyhow::anyhow!("target CRS invalid: {error}"))?;

            let input_data =
                fs::read(&input).with_context(|| format!("could not read {}", input.display()))?;
            let mesh_format = detect_mesh_format(&input_data);

            if let Some(format) = mesh_format {
                let imported = parse_mesh(&input_data, format)
                    .map_err(|error| anyhow::anyhow!("mesh parse failed: {error}"))?;
                let mesh = img2mesh_core::relief::TriangleMesh {
                    vertices: imported
                        .vertices
                        .iter()
                        .map(|vertex| [vertex[0] as f32, vertex[1] as f32, vertex[2] as f32])
                        .collect(),
                    triangles: imported.triangles,
                };
                let georeferenced = transform_mesh(&geotransform, &mesh)
                    .map_err(|error| anyhow::anyhow!("georeferencing transform failed: {error}"))?;

                if let Some(gcp_path) = &gcps {
                    let gcp_contents = fs::read_to_string(gcp_path)
                        .with_context(|| format!("could not read {}", gcp_path.display()))?;
                    let observations: Vec<GcpObservation> = serde_json::from_str(&gcp_contents)
                        .with_context(|| {
                            format!("invalid GCP observations JSON in {}", gcp_path.display())
                        })?;
                    let report =
                        compute_gcp_residuals(&geotransform, &observations).map_err(|error| {
                            anyhow::anyhow!("GCP residual computation failed: {error}")
                        })?;
                    println!(
                        "GCP residuals over {} observations: RMS {:.4}, mean {:.4}, max {:.4}",
                        report.point_count, report.rms, report.mean, report.max
                    );
                }

                write_mesh_file(&georeferenced, &output)?;
                println!(
                    "Georeferenced {} vertices into '{}' via {} transform; output at {}",
                    georeferenced.vertices.len(),
                    geotransform.target_crs.name,
                    transform_type_name(&geotransform.transform_type),
                    output.display()
                );
            } else {
                let cloud = load_point_cloud_file(&input)?;
                let georeferenced = transform_point_cloud(&geotransform, &cloud)
                    .map_err(|error| anyhow::anyhow!("georeferencing transform failed: {error}"))?;

                if let Some(gcp_path) = &gcps {
                    let gcp_contents = fs::read_to_string(gcp_path)
                        .with_context(|| format!("could not read {}", gcp_path.display()))?;
                    let observations: Vec<GcpObservation> = serde_json::from_str(&gcp_contents)
                        .with_context(|| {
                            format!("invalid GCP observations JSON in {}", gcp_path.display())
                        })?;
                    let report =
                        compute_gcp_residuals(&geotransform, &observations).map_err(|error| {
                            anyhow::anyhow!("GCP residual computation failed: {error}")
                        })?;
                    println!(
                        "GCP residuals over {} observations: RMS {:.4}, mean {:.4}, max {:.4}",
                        report.point_count, report.rms, report.mean, report.max
                    );
                }

                write_point_cloud_file(&georeferenced, &output)?;
                println!(
                    "Georeferenced {} points into '{}' via {} transform; output at {}",
                    georeferenced.positions.len(),
                    georeferenced.coordinate_frame,
                    transform_type_name(&geotransform.transform_type),
                    output.display()
                );
            }
        }
        Command::FitTransform {
            gcps,
            r#type,
            weighted,
            source_crs_name,
            source_epsg,
            target_crs_name,
            target_epsg,
            output,
        } => {
            let transform_type = match r#type.to_ascii_lowercase().as_str() {
                "affine" => TransformType::Affine,
                "helmert" => TransformType::Helmert,
                other => bail!("unsupported transform type '{other}' (expected affine or helmert)"),
            };

            let gcp_contents = fs::read_to_string(&gcps)
                .with_context(|| format!("could not read {}", gcps.display()))?;
            let observations: Vec<GcpObservation> = serde_json::from_str(&gcp_contents)
                .with_context(|| format!("invalid GCP observations JSON in {}", gcps.display()))?;

            let parameters = if weighted {
                fit_transform_parameters_weighted(&observations, transform_type).map_err(
                    |error| anyhow::anyhow!("weighted transform fitting failed: {error}"),
                )?
            } else {
                fit_transform_parameters(&observations, transform_type)
                    .map_err(|error| anyhow::anyhow!("transform fitting failed: {error}"))?
            };
            if weighted {
                let weighted_count = observations
                    .iter()
                    .filter(|observation| observation.accuracy_m.is_some())
                    .count();
                println!(
                    "Weighted fit over {} observations ({} with declared accuracy)",
                    observations.len(),
                    weighted_count
                );
            }

            let source_crs = CoordinateReferenceSystem {
                epsg_code: source_epsg,
                name: source_crs_name.clone(),
                crs_type: CrsType::Local,
                wkt: None,
                proj_string: None,
            };
            let target_crs = CoordinateReferenceSystem {
                epsg_code: target_epsg,
                name: target_crs_name.clone(),
                crs_type: CrsType::Local,
                wkt: None,
                proj_string: None,
            };
            validate_crs(&source_crs)
                .map_err(|error| anyhow::anyhow!("source CRS invalid: {error}"))?;
            validate_crs(&target_crs)
                .map_err(|error| anyhow::anyhow!("target CRS invalid: {error}"))?;

            let fitted = GeoreferencingTransform {
                source_crs,
                target_crs,
                transform_type,
                parameters: parameters.clone(),
                residual_error_m: None,
            };
            let report = compute_gcp_residuals(&fitted, &observations)
                .map_err(|error| anyhow::anyhow!("GCP residual computation failed: {error}"))?;

            let mut fitted = fitted;
            fitted.residual_error_m = Some(report.rms);
            write_json(&output, &fitted)?;

            println!(
                "Fitted {} transform over {} GCP observations: RMS {:.6}, mean {:.6}, max {:.6}",
                transform_type_name(&transform_type),
                report.point_count,
                report.rms,
                report.mean,
                report.max
            );
            println!("Fitted transform written to {}", output.display());
        }
        Command::Worker { tick_ms } => {
            let jobs_dir = jobs_dir();
            let queue = JobQueue::open(jobs_dir.clone())
                .with_context(|| format!("could not open job store {}", jobs_dir.display()))?;
            eprintln!(
                "img2mesh worker running (jobs dir: {}); press Ctrl-C to stop",
                jobs_dir.display()
            );
            let tick = std::time::Duration::from_millis(tick_ms.max(1));
            loop {
                match queue.claim_next() {
                    Ok(Some(record)) => {
                        let id = record.id.clone();
                        match execute_job(&record) {
                            Ok((format, contents)) => {
                                if let Err(error) = queue.complete(&id, &format, &contents) {
                                    eprintln!("could not complete job {id}: {error}");
                                }
                            }
                            Err(error) => {
                                if let Err(store_error) = queue.fail(&id, &error.to_string()) {
                                    eprintln!("could not mark job {id} failed: {store_error}");
                                }
                            }
                        }
                    }
                    Ok(None) => std::thread::sleep(tick),
                    Err(error) => {
                        eprintln!("worker error: {error}");
                        std::thread::sleep(tick);
                    }
                }
            }
        }
        Command::Jobs { jobs } => match jobs {
            JobsCommand::Submit {
                kind,
                params,
                params_file,
                json,
            } => {
                let params_value = match (params, params_file) {
                    (Some(text), None) => serde_json::from_str::<serde_json::Value>(&text)
                        .context("--params is not valid JSON")?,
                    (None, Some(path)) => {
                        let text = fs::read_to_string(&path)
                            .with_context(|| format!("could not read {}", path.display()))?;
                        serde_json::from_str::<serde_json::Value>(&text)
                            .with_context(|| format!("{} is not valid JSON", path.display()))?
                    }
                    (None, None) => bail!("provide --params or --params-file"),
                    (Some(_), Some(_)) => unreachable!("clap rejects conflicting flags"),
                };
                let queue = JobQueue::open_shared(jobs_dir())
                    .context("could not open the shared job store")?;
                let record = queue.submit(&kind, params_value)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&record)?);
                } else {
                    println!(
                        "Submitted job {} (kind: {}, state: {})",
                        record.id,
                        record.kind,
                        job_state_name(&record.state)
                    );
                }
            }
            JobsCommand::List { state, json } => {
                let queue = JobQueue::open_shared(jobs_dir())
                    .context("could not open the shared job store")?;
                let filter = match &state {
                    Some(name) => Some(parse_state_filter(name)?),
                    None => None,
                };
                let mut records = queue.list()?;
                if let Some(filter) = filter {
                    records.retain(|record| record.state == filter);
                }
                records.reverse(); // newest first
                if json {
                    println!("{}", serde_json::to_string_pretty(&records)?);
                } else if records.is_empty() {
                    println!("No jobs found.");
                } else {
                    for record in &records {
                        println!(
                            "{}  {:<9}  {:<12}  progress {:.0}%{}",
                            record.id,
                            job_state_name(&record.state),
                            record.kind,
                            record.progress * 100.0,
                            record
                                .error
                                .as_deref()
                                .map(|error| format!("  error: {error}"))
                                .unwrap_or_default()
                        );
                    }
                }
            }
            JobsCommand::Status { id, json } => {
                let queue = JobQueue::open_shared(jobs_dir())
                    .context("could not open the shared job store")?;
                let record = queue
                    .status(&id)
                    .with_context(|| format!("job {id} not found"))?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&record)?);
                } else {
                    println!("Job {}", record.id);
                    println!("  kind:     {}", record.kind);
                    println!("  state:    {}", job_state_name(&record.state));
                    println!("  progress: {:.0}%", record.progress * 100.0);
                    if record.cancel_requested {
                        println!("  cancel requested: yes");
                    }
                    if let Some(error) = &record.error {
                        println!("  error:    {error}");
                    }
                    if let Some(format) = &record.artifact_format {
                        println!(
                            "  artifact: {} ({})",
                            record.artifact_path.as_deref().unwrap_or("?"),
                            format
                        );
                    }
                }
            }
            JobsCommand::Cancel { id } => {
                let queue = JobQueue::open_shared(jobs_dir())
                    .context("could not open the shared job store")?;
                let record = queue
                    .request_cancel(&id)
                    .with_context(|| format!("could not cancel job {id}"))?;
                println!(
                    "Cancellation requested for job {} (state: {})",
                    record.id,
                    job_state_name(&record.state)
                );
            }
            JobsCommand::Resume { id, json } => {
                let queue = JobQueue::open_shared(jobs_dir())
                    .context("could not open the shared job store")?;
                let record = queue
                    .resume(&id)
                    .with_context(|| format!("could not resume job {id}"))?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&record)?);
                } else {
                    println!(
                        "Resumed job {} (state: {})",
                        record.id,
                        job_state_name(&record.state)
                    );
                }
            }
            JobsCommand::Artifact { id, output } => {
                let queue = JobQueue::open_shared(jobs_dir())
                    .context("could not open the shared job store")?;
                let (format, contents) = queue
                    .read_artifact(&id)
                    .with_context(|| format!("could not read artifact for job {id}"))?;
                if let Some(parent) = output
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .filter(|parent| !parent.is_dir())
                {
                    bail!(
                        "output directory does not exist: {} (create it first, e.g. mkdir -p {})",
                        parent.display(),
                        parent.display()
                    );
                }
                fs::write(&output, &contents)
                    .with_context(|| format!("could not write {}", output.display()))?;
                println!(
                    "Wrote {} bytes ({} artifact) to {}",
                    contents.len(),
                    format,
                    output.display()
                );
            }
        },
    }
    Ok(())
}

/// Load a point cloud from PLY, XYZ or dense point-cloud JSON, detected by content.
fn load_point_cloud_file(path: &Path) -> Result<DensePointCloud> {
    let data = fs::read(path).with_context(|| format!("could not read {}", path.display()))?;
    let frame = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("imported")
        .to_string();
    if data.starts_with(b"ply") {
        let imported = parse_point_cloud(&data, PointCloudFormat::Ply)
            .map_err(|error| anyhow::anyhow!("PLY parse failed: {error}"))?;
        Ok(imported.to_dense(&frame))
    } else if matches!(data.first(), Some(b'{') | Some(b'[')) {
        let text = String::from_utf8_lossy(&data);
        let cloud: DensePointCloud = serde_json::from_str(&text)
            .with_context(|| format!("invalid point cloud JSON in {}", path.display()))?;
        Ok(cloud)
    } else if data.starts_with(b"# .PCD") || data.starts_with(b"VERSION") {
        let imported = parse_point_cloud(&data, PointCloudFormat::Pcd)
            .map_err(|error| anyhow::anyhow!("PCD parse failed: {error}"))?;
        Ok(imported.to_dense(&frame))
    } else {
        let imported = parse_point_cloud(&data, PointCloudFormat::Xyz)
            .map_err(|error| anyhow::anyhow!("XYZ parse failed: {error}"))?;
        Ok(imported.to_dense(&frame))
    }
}

/// Write a triangle mesh as OBJ, STL or GLB selected by the output file extension.
fn write_mesh_file(mesh: &img2mesh_core::relief::TriangleMesh, path: &Path) -> Result<()> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "obj" => fs::write(path, mesh.to_obj())
            .with_context(|| format!("could not write {}", path.display())),
        "stl" => {
            let vertices: Vec<[f64; 3]> = mesh
                .vertices
                .iter()
                .map(|vertex| [vertex[0] as f64, vertex[1] as f64, vertex[2] as f64])
                .collect();
            fs::write(path, export_stl_parts(&vertices, &mesh.triangles))
                .with_context(|| format!("could not write {}", path.display()))
        }
        "glb" => {
            let vertices: Vec<[f64; 3]> = mesh
                .vertices
                .iter()
                .map(|vertex| [vertex[0] as f64, vertex[1] as f64, vertex[2] as f64])
                .collect();
            fs::write(path, export_glb_parts(&vertices, &[], &[], &mesh.triangles))
                .with_context(|| format!("could not write {}", path.display()))
        }
        other => bail!("unsupported output extension '.{other}' (expected obj, stl or glb)"),
    }
}

/// Write a point cloud as PLY, XYZ or JSON selected by the output file extension.
fn write_point_cloud_file(cloud: &DensePointCloud, path: &Path) -> Result<()> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "ply" => fs::write(path, export_point_cloud_ply(cloud))
            .with_context(|| format!("could not write {}", path.display())),
        "xyz" => {
            let mut text = String::new();
            for point in &cloud.positions {
                text.push_str(&format!("{} {} {}\n", point[0], point[1], point[2]));
            }
            fs::write(path, text).with_context(|| format!("could not write {}", path.display()))
        }
        "pcd" => fs::write(path, export_point_cloud_pcd(cloud))
            .with_context(|| format!("could not write {}", path.display())),
        "json" => write_json(path, cloud),
        other => bail!("unsupported output extension '.{other}' (expected ply, xyz, pcd or json)"),
    }
}

fn transform_type_name(transform_type: &TransformType) -> &'static str {
    match transform_type {
        TransformType::Identity => "identity",
        TransformType::Affine => "affine",
        TransformType::Helmert => "helmert",
        TransformType::Proj => "proj",
    }
}
