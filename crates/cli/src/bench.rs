//! Deterministic core benchmarks over checked-in fixtures.
//!
//! Every benchmark runs a pure core operation over a fixture committed to
//! the repository, so results are reproducible without network access or
//! proprietary data. Timings vary per machine; the report structure and
//! operation statistics are deterministic.

use anyhow::{Context, Result};
use img2mesh_core::{
    BinaryMask,
    artifact_io::{MeshFormat, PointCloudFormat, parse_mesh, parse_point_cloud},
    extrude_binary_mask,
    gaussian_splat::parse_ply_splats,
    model_package::{
        Attribution, InferenceProvider, LicenseRecord, ModelFamily, ModelPackageFile,
        ModelPackageManifest, verify_package_files,
    },
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, path::Path, time::Instant};

/// One benchmark result.
#[derive(Debug, Serialize)]
pub struct BenchmarkResult {
    /// Benchmark name.
    pub name: String,
    /// Fixture path relative to the fixtures directory.
    pub fixture: String,
    /// Timed iterations (excluding warmup).
    pub iterations: u32,
    /// Minimum wall time in milliseconds.
    pub min_ms: f64,
    /// Mean wall time in milliseconds.
    pub mean_ms: f64,
    /// Maximum wall time in milliseconds.
    pub max_ms: f64,
    /// Operation-specific statistics (counts, sizes).
    pub stats: serde_json::Value,
}

/// Full benchmark report.
#[derive(Debug, Serialize)]
pub struct BenchmarkReport {
    /// Report schema version.
    pub schema_version: u32,
    /// Tool name.
    pub tool: String,
    /// Tool version.
    pub version: String,
    /// Timed iterations per benchmark.
    pub iterations: u32,
    /// Individual benchmark results.
    pub benchmarks: Vec<BenchmarkResult>,
}

/// Run `f` once as warmup, then `iterations` timed runs; collect ms samples.
fn time_bench(
    name: &str,
    fixture: &str,
    iterations: u32,
    stats: serde_json::Value,
    mut f: impl FnMut() -> Result<()>,
) -> Result<BenchmarkResult> {
    f()?;
    let mut samples = Vec::with_capacity(iterations as usize);
    for _ in 0..iterations {
        let start = Instant::now();
        f()?;
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let min = samples.iter().fold(f64::INFINITY, |acc, &v| acc.min(v));
    let max = samples.iter().fold(f64::NEG_INFINITY, |acc, &v| acc.max(v));
    let mean = samples.iter().sum::<f64>() / samples.len() as f64;
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    Ok(BenchmarkResult {
        name: name.to_string(),
        fixture: fixture.to_string(),
        iterations,
        min_ms: round(min),
        mean_ms: round(mean),
        max_ms: round(max),
        stats,
    })
}

fn read_fixture(fixtures_dir: &Path, relative: &str) -> Result<Vec<u8>> {
    let path = fixtures_dir.join(relative);
    fs::read(&path).with_context(|| format!("could not read fixture {}", path.display()))
}

/// Run all core benchmarks and return the report.
pub fn run(fixtures_dir: &Path, iterations: u32) -> Result<BenchmarkReport> {
    if iterations == 0 {
        anyhow::bail!("iterations must be at least 1");
    }
    let mut benchmarks = Vec::new();

    // 1. Deterministic relief extrusion from the checked-in mask.
    let mask_path = fixtures_dir.join("masks/rounded-object.json");
    let mask_contents = fs::read_to_string(&mask_path)
        .with_context(|| format!("could not read {}", mask_path.display()))?;
    let mask: BinaryMask = serde_json::from_str(&mask_contents).context("invalid mask JSON")?;
    let relief_mesh = extrude_binary_mask(&mask, 0.2).context("relief extrusion failed")?;
    benchmarks.push(time_bench(
        "relief_extrude",
        "masks/rounded-object.json",
        iterations,
        serde_json::json!({
            "vertices": relief_mesh.vertices.len(),
            "triangles": relief_mesh.triangles.len(),
        }),
        || {
            extrude_binary_mask(&mask, 0.2)
                .map(|_| ())
                .context("relief extrusion failed")
        },
    )?);

    // 2. GLB mesh parsing.
    let glb = read_fixture(fixtures_dir, "fixtures/tetrahedron.glb")?;
    let glb_mesh = parse_mesh(&glb, MeshFormat::Glb).context("GLB parse failed")?;
    benchmarks.push(time_bench(
        "glb_mesh_parse",
        "fixtures/tetrahedron.glb",
        iterations,
        serde_json::json!({
            "vertices": glb_mesh.vertices.len(),
            "triangles": glb_mesh.triangles.len(),
        }),
        || {
            parse_mesh(&glb, MeshFormat::Glb)
                .map(|_| ())
                .context("GLB parse failed")
        },
    )?);

    // 3. PLY point cloud parsing.
    let ply = read_fixture(fixtures_dir, "fixtures/point-grid.ply")?;
    let cloud = parse_point_cloud(&ply, PointCloudFormat::Ply).context("PLY parse failed")?;
    benchmarks.push(time_bench(
        "ply_point_cloud_parse",
        "fixtures/point-grid.ply",
        iterations,
        serde_json::json!({
            "points": cloud.positions.len(),
            "colors": cloud.colors.len(),
        }),
        || {
            parse_point_cloud(&ply, PointCloudFormat::Ply)
                .map(|_| ())
                .context("PLY parse failed")
        },
    )?);

    // 4. Gaussian splat PLY parsing.
    let splat_ply = read_fixture(fixtures_dir, "fixtures/splat-cluster.ply")?;
    let splats = parse_ply_splats(&splat_ply)
        .map_err(|error| anyhow::anyhow!("splat PLY parse failed: {error}"))?;
    benchmarks.push(time_bench(
        "splat_ply_parse",
        "fixtures/splat-cluster.ply",
        iterations,
        serde_json::json!({ "splats": splats.splats.len() }),
        || {
            parse_ply_splats(&splat_ply)
                .map(|_| ())
                .map_err(|error| anyhow::anyhow!("splat PLY parse failed: {error}"))
        },
    )?);

    // 5. Gaussian splat .splat format parsing (synthetic 32-byte records).
    let splat_data: Vec<u8> = (0..100)
        .flat_map(|i| {
            let mut record = Vec::new();
            record.extend_from_slice(&(i as f32).to_le_bytes());
            record.extend_from_slice(&((i + 1) as f32).to_le_bytes());
            record.extend_from_slice(&((i + 2) as f32).to_le_bytes());
            record.extend_from_slice(&0.1f32.to_le_bytes());
            record.extend_from_slice(&0.2f32.to_le_bytes());
            record.extend_from_slice(&0.3f32.to_le_bytes());
            record.push(255);
            record.push(128);
            record.push(0);
            record.push(200);
            record.push(255);
            record.push(128);
            record.push(128);
            record.push(128);
            record
        })
        .collect();
    let splat_cloud = img2mesh_core::gaussian_splat::parse_splat_bytes(&splat_data)
        .map_err(|error| anyhow::anyhow!(".splat parse failed: {error}"))?;
    benchmarks.push(time_bench(
        "splat_binary_parse",
        "(synthetic)",
        iterations,
        serde_json::json!({ "splats": splat_cloud.splats.len() }),
        || {
            img2mesh_core::gaussian_splat::parse_splat_bytes(&splat_data)
                .map(|_| ())
                .map_err(|error| anyhow::anyhow!(".splat parse failed: {error}"))
        },
    )?);

    // 6. Model package validation and checksum verification (synthetic).
    let weights = b"benchmark-weights-bytes".to_vec();
    let config = b"{\"benchmark\": true}".to_vec();
    let mut hasher = Sha256::new();
    hasher.update(&weights);
    let weights_hash = format!("{:x}", hasher.finalize());
    let mut hasher = Sha256::new();
    hasher.update(&config);
    let config_hash = format!("{:x}", hasher.finalize());
    let manifest = ModelPackageManifest {
        schema_version: img2mesh_core::model_package::SUPPORTED_MODEL_PACKAGE_SCHEMA_VERSION,
        model_id: "bench-model".to_string(),
        family: ModelFamily {
            id: "bench".to_string(),
            display_name: "Benchmark".to_string(),
            upstream_repository: "https://example.invalid/bench".to_string(),
            upstream_revision: "0".to_string(),
            task: "single-image-to-3d".to_string(),
        },
        version: "0.0.0".to_string(),
        files: vec![
            ModelPackageFile {
                path: "weights/model.bin".to_string(),
                byte_length: weights.len() as u64,
                sha256: weights_hash,
                role: "weights".to_string(),
                tensor_inventory: None,
            },
            ModelPackageFile {
                path: "config.json".to_string(),
                byte_length: config.len() as u64,
                sha256: config_hash,
                role: "config".to_string(),
                tensor_inventory: None,
            },
        ],
        architecture: serde_json::json!({}),
        preprocessing: serde_json::json!({}),
        supported_providers: vec![InferenceProvider::WebGPU],
        required_operators: vec![],
        licenses: vec![LicenseRecord {
            asset_type: "weights".to_string(),
            license_id: "MIT".to_string(),
            license_url: "https://opensource.org/licenses/MIT".to_string(),
            attribution: "img2mesh benchmark".to_string(),
        }],
        attribution: Attribution {
            source_urls: vec!["https://example.invalid/bench".to_string()],
            authorship: "img2mesh".to_string(),
            retrieval_date: "2026-12-29".to_string(),
        },
        baselines: vec![],
        quantizations: vec![],
    };
    let mut files = HashMap::new();
    files.insert("weights/model.bin".to_string(), weights.clone());
    files.insert("config.json".to_string(), config.clone());
    let total_bytes = weights.len() + config.len();
    benchmarks.push(time_bench(
        "model_package_validate",
        "(synthetic)",
        iterations,
        serde_json::json!({
            "files": manifest.files.len(),
            "total_bytes": total_bytes,
        }),
        || {
            // verify_package_files validates the manifest internally.
            verify_package_files(&manifest, &files, true).context("package verification failed")
        },
    )?);

    Ok(BenchmarkReport {
        schema_version: 1,
        tool: "img2mesh-cli".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        iterations,
        benchmarks,
    })
}
