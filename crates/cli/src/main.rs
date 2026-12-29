use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use img2mesh_core::{
    BinaryMask, ProjectManifest, RuntimeCapabilities,
    capture_qa::analyze_captures,
    dense_reconstruction::{estimate_depth, run_dense_reconstruction},
    extrude_binary_mask,
    gaussian_splat::{parse_ply_splats, validate_splat_cloud},
    geospatial::{CoordinateReferenceSystem, CrsType, validate_crs},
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
    about = "Browser-first 3D reconstruction toolkit"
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
    Relief {
        /// JSON file containing width, height and row-major boolean pixels.
        #[arg(long)]
        mask: PathBuf,
        /// Extrusion depth in project-local units.
        #[arg(long, default_value_t = 0.1)]
        depth: f32,
        /// Output Wavefront OBJ path.
        #[arg(long, default_value = "relief.obj")]
        output: PathBuf,
    },
    /// Run capture QA (blur, exposure, duplicates, overlap) on an image directory.
    CaptureQa {
        /// Input image directory.
        #[arg(long)]
        input: PathBuf,
        /// Output JSON report path.
        #[arg(long, default_value = "capture_qa_report.json")]
        output: PathBuf,
    },
    /// Run sparse Structure-from-Motion on an image directory.
    SfM {
        /// Input image directory.
        #[arg(long)]
        input: PathBuf,
        /// Output JSON result path.
        #[arg(long, default_value = "sfm_result.json")]
        output: PathBuf,
    },
    /// Run dense reconstruction from an SfM result and image directory.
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
    /// Parse and validate a Gaussian splat PLY file.
    ValidateSplat {
        /// Input PLY file path.
        #[arg(value_name = "PLY_FILE")]
        ply_file: PathBuf,
    },
    /// Validate a CRS definition.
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

fn mesh_to_obj(mesh: &img2mesh_core::reconstruction::MeshGenerationResult) -> String {
    let mut out = String::new();
    out.push_str("# img2mesh mesh generation output\n");
    for [x, y, z] in &mesh.vertices {
        out.push_str(&format!("v {x} {y} {z}\n"));
    }
    for [nx, ny, nz] in &mesh.normals {
        out.push_str(&format!("vn {nx} {ny} {nz}\n"));
    }
    for [u, v] in &mesh.uvs {
        out.push_str(&format!("vt {u} {v}\n"));
    }
    for [a, b, c] in &mesh.triangles {
        // OBJ indices are 1-based; reference position and normal per vertex.
        out.push_str(&format!(
            "f {}/{}/{} {}/{}/{} {}/{}/{}\n",
            a + 1,
            a + 1,
            a + 1,
            b + 1,
            b + 1,
            b + 1,
            c + 1,
            c + 1,
            c + 1
        ));
    }
    out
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
        Command::CaptureQa { input, output } => {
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
            println!(
                "Analyzed {} images ({} flagged); report at {}",
                results.len(),
                flagged,
                output.display()
            );
        }
        Command::SfM { input, output } => {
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
            println!(
                "SfM registered {}/{} images ({} landmarks, mean reprojection error {:.3}); result at {}",
                result.registered_image_count,
                result.registered_image_count + result.unregistered_image_count,
                result.landmarks.len(),
                result.total_reprojection_error,
                output.display()
            );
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
            let contents = fs::read_to_string(&point_cloud)
                .with_context(|| format!("could not read {}", point_cloud.display()))?;
            let cloud: DensePointCloud = serde_json::from_str(&contents).with_context(|| {
                format!("invalid point cloud JSON in {}", point_cloud.display())
            })?;
            let settings = SurfaceReconstructionSettings {
                method: parse_method(&method)?,
                ..SurfaceReconstructionSettings::default()
            };
            let mesh = generate_mesh(&cloud, &settings)
                .map_err(|error| anyhow::anyhow!("mesh generation failed: {error}"))?;
            fs::write(&output, mesh_to_obj(&mesh))
                .with_context(|| format!("could not write {}", output.display()))?;
            println!(
                "Generated {} vertices and {} triangles via {}; OBJ at {}",
                mesh.vertices.len(),
                mesh.triangles.len(),
                method,
                output.display()
            );
        }
        Command::ValidateSplat { ply_file } => {
            let data = fs::read(&ply_file)
                .with_context(|| format!("could not read {}", ply_file.display()))?;
            let cloud = parse_ply_splats(&data)
                .map_err(|error| anyhow::anyhow!("PLY parse failed: {error}"))?;
            let report = validate_splat_cloud(&cloud);
            println!("Splats: {} (valid: {})", report.splat_count, report.valid);
            for warning in &report.warnings {
                println!("warning: {warning}");
            }
            for error in &report.errors {
                eprintln!("error: {error}");
            }
            if !report.valid {
                bail!(
                    "splat validation failed with {} error(s)",
                    report.errors.len()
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
    }
    Ok(())
}
