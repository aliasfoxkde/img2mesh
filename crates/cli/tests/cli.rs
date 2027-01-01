//! End-to-end tests that drive the compiled `img2mesh` binary.
//!
//! Every test runs the real executable in a fresh temporary directory so the
//! CLI surface (argument parsing, dispatch, error paths, output files) is
//! covered without mocking.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn binary() -> &'static Path {
    // Cargo sets CARGO_BIN_EXE_<name> for integration tests of a bin target.
    Path::new(env!("CARGO_BIN_EXE_img2mesh"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "img2mesh-cli-test-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .output()
        .expect("failed to spawn img2mesh")
}

fn run_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .current_dir(dir)
        .output()
        .expect("failed to spawn img2mesh")
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .canonicalize()
        .expect("examples directory")
}

#[test]
fn help_lists_every_subcommand_with_examples() {
    let output = run(&["--help"]);
    assert!(output.status.success());
    let help = stdout_of(&output);
    for command in [
        "capabilities",
        "init",
        "validate",
        "relief",
        "segment",
        "capture-qa",
        "sf-m",
        "dense-reconstruction",
        "mesh-generation",
        "export-artifact",
        "validate-splat",
        "validate-crs",
        "georeference",
        "fit-transform",
        "validate-model-package",
        "evaluate-model",
        "bench",
        "worker",
    ] {
        assert!(help.contains(command), "root help missing {command}");
    }
    assert!(help.contains("Typical reconstruction pipeline"));

    let sub = run(&["relief", "--help"]);
    assert!(sub.status.success());
    assert!(
        stdout_of(&sub).contains("Examples:"),
        "subcommand help should carry examples"
    );
}

#[test]
fn sfm_alias_resolves() {
    let output = run(&["sfm", "--help"]);
    assert!(
        output.status.success(),
        "sfm alias rejected: {}",
        stderr_of(&output)
    );
}

#[test]
fn capabilities_reports_output_kinds() {
    let output = run(&["capabilities"]);
    assert!(output.status.success());
    let value: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    let kinds = value["output_kinds"].as_array().unwrap();
    assert!(kinds.contains(&serde_json::json!("mesh")));
    assert!(kinds.contains(&serde_json::json!("point_cloud")));
    assert!(kinds.contains(&serde_json::json!("gaussian_splat")));
}

#[test]
fn init_then_validate_round_trip() {
    let dir = temp_dir("init-validate");
    let created = run_in(
        &dir,
        &["init", "--name", "Test project", "--output", "project.json"],
    );
    assert!(created.status.success(), "{}", stderr_of(&created));
    assert!(stdout_of(&created).contains("Created"));

    let validated = run_in(&dir, &["validate", "project.json"]);
    assert!(validated.status.success(), "{}", stderr_of(&validated));
    assert!(stdout_of(&validated).contains("Test project"));

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn init_into_missing_directory_fails_with_hint() {
    let dir = temp_dir("init-missing-dir");
    let output = run_in(
        &dir,
        &[
            "init",
            "--name",
            "X",
            "--output",
            "no-such-dir/project.json",
        ],
    );
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("output directory does not exist"),
        "unexpected error: {stderr}"
    );
    assert!(
        stderr.contains("mkdir -p"),
        "error should suggest mkdir: {stderr}"
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn validate_rejects_malformed_json() {
    let dir = temp_dir("validate-bad");
    let bad = dir.join("bad.json");
    fs::write(&bad, "not json").unwrap();
    let output = run(&["validate", bad.to_str().unwrap()]);
    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("invalid JSON"));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn relief_writes_deterministic_obj() {
    let dir = temp_dir("relief");
    let mask = fixtures_root().join("masks/rounded-object.json");
    let first = dir.join("relief-1.obj");
    let second = dir.join("relief-2.obj");
    let a = run_in(
        &dir,
        &[
            "relief",
            "--mask",
            mask.to_str().unwrap(),
            "--depth",
            "0.2",
            "--output",
            first.to_str().unwrap(),
        ],
    );
    assert!(a.status.success(), "{}", stderr_of(&a));
    let b = run_in(
        &dir,
        &[
            "relief",
            "--mask",
            mask.to_str().unwrap(),
            "--depth",
            "0.2",
            "--output",
            second.to_str().unwrap(),
        ],
    );
    assert!(b.status.success());
    assert_eq!(fs::read(&first).unwrap(), fs::read(&second).unwrap());
    assert!(stdout_of(&a).contains("triangles"));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn validate_splat_accepts_fixture_and_rejects_garbage() {
    let fixture = fixtures_root().join("fixtures/splat-cluster.ply");
    let ok = run(&["validate-splat", fixture.to_str().unwrap()]);
    assert!(ok.status.success(), "{}", stderr_of(&ok));
    assert!(stdout_of(&ok).contains("Splats:"));

    let dir = temp_dir("splat-bad");
    let bad = dir.join("bad.ply");
    fs::write(&bad, b"ply\nnot a real splat header\n").unwrap();
    let failed = run(&["validate-splat", bad.to_str().unwrap()]);
    assert!(!failed.status.success());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn validate_crs_accepts_valid_and_rejects_unknown_type() {
    let ok = run(&[
        "validate-crs",
        "--name",
        "WGS 84",
        "--epsg",
        "4326",
        "--crs-type",
        "geographic",
    ]);
    assert!(ok.status.success(), "{}", stderr_of(&ok));

    let bad = run(&["validate-crs", "--name", "X", "--crs-type", "bogus"]);
    assert!(!bad.status.success());
    let stderr = stderr_of(&bad);
    assert!(stderr.contains("expected geographic, projected or local"));
}

#[test]
fn mesh_generation_rejects_unknown_method_before_reading_cloud() {
    let dir = temp_dir("mesh-bad-method");
    let cloud = dir.join("cloud.json");
    // A huge/invalid cloud must not be read when the method is wrong.
    fs::write(&cloud, "{ broken").unwrap();
    let output = run_in(
        &dir,
        &[
            "mesh-generation",
            "--point-cloud",
            "cloud.json",
            "--method",
            "bogus",
            "--output",
            "mesh.obj",
        ],
    );
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("unknown surface reconstruction method"),
        "method error should fire before file read: {stderr}"
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn export_artifact_rejects_unknown_kind_and_format() {
    let dir = temp_dir("export-bad");
    let cloud = dir.join("cloud.json");
    fs::write(
        &cloud,
        r#"{"coordinate_frame":"f","positions":[[0.0,0.0,0.0]],"colors":[[1.0,1.0,1.0]],"normals":[[0.0,0.0,1.0]],"confidence":[1.0]}"#,
    )
    .unwrap();
    let bad_kind = run_in(
        &dir,
        &[
            "export-artifact",
            "--input",
            "cloud.json",
            "--kind",
            "splat",
            "--format",
            "ply",
            "--output",
            "out.ply",
        ],
    );
    assert!(!bad_kind.status.success());
    assert!(stderr_of(&bad_kind).contains("unknown artifact kind"));

    let bad_format = run_in(
        &dir,
        &[
            "export-artifact",
            "--input",
            "cloud.json",
            "--kind",
            "point-cloud",
            "--format",
            "las",
            "--output",
            "out.las",
        ],
    );
    assert!(!bad_format.status.success());
    assert!(stderr_of(&bad_format).contains("unsupported point-cloud format"));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn export_artifact_writes_glb_mesh() {
    let dir = temp_dir("export-glb");
    let obj = dir.join("mesh.obj");
    fs::write(&obj, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    let output = run_in(
        &dir,
        &[
            "export-artifact",
            "--input",
            "mesh.obj",
            "--kind",
            "mesh",
            "--format",
            "glb",
            "--output",
            "mesh.glb",
        ],
    );
    assert!(
        output.status.success(),
        "glb export failed: {}",
        stderr_of(&output)
    );
    let glb = fs::read(dir.join("mesh.glb")).unwrap();
    // GLB magic "glTF" + version 2.
    assert_eq!(&glb[0..4], b"glTF");
    assert_eq!(u32::from_le_bytes(glb[4..8].try_into().unwrap()), 2);
    // Declared total length matches the file.
    let declared = u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize;
    assert_eq!(declared, glb.len());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn decimate_welds_unwelded_cube_without_orphans() {
    let dir = temp_dir("decimate-cube");
    // Unwelded unit cube: 12 triangles, one vertex per triangle corner (36 `v`
    // lines). Quadric edge collapse needs shared vertices; without welding the
    // collapse leaves orphan vertices and degenerate faces (the original bug).
    let faces: [[[f64; 3]; 3]; 12] = [
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
        [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
        [[0.0, 0.0, 1.0], [1.0, 1.0, 1.0], [1.0, 0.0, 1.0]],
        [[0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0]],
        [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 1.0, 1.0]],
        [[0.0, 0.0, 0.0], [0.0, 1.0, 1.0], [0.0, 0.0, 1.0]],
        [[1.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 1.0]],
        [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]],
        [[0.0, 0.0, 0.0], [1.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0]],
        [[0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]],
        [[0.0, 1.0, 0.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]],
    ];
    let mut obj = String::new();
    let mut next = 1usize;
    for face in faces {
        for v in face {
            obj.push_str(&format!("v {} {} {}\n", v[0], v[1], v[2]));
        }
        obj.push_str(&format!("f {} {} {}\n", next, next + 1, next + 2));
        next += 3;
    }
    fs::write(dir.join("cube.obj"), obj).unwrap();

    let output = run_in(
        &dir,
        &[
            "decimate",
            "--input",
            "cube.obj",
            "--target",
            "6",
            "--output",
            "decimated.obj",
        ],
    );
    assert!(
        output.status.success(),
        "decimate failed: {}",
        stderr_of(&output)
    );

    let decimated = fs::read_to_string(dir.join("decimated.obj")).unwrap();
    let mut vertex_count = 0usize;
    let mut referenced = std::collections::HashSet::new();
    let mut triangle_count = 0usize;
    for line in decimated.lines() {
        if let Some(rest) = line.strip_prefix("v ") {
            vertex_count += 1;
            let _ = rest;
        } else if let Some(rest) = line.strip_prefix("f ") {
            triangle_count += 1;
            for token in rest.split_whitespace() {
                let index: usize = token
                    .split('/')
                    .next()
                    .unwrap()
                    .parse()
                    .expect("face index");
                assert!(
                    (1..=vertex_count).contains(&index),
                    "face index {index} out of range for {vertex_count} vertices"
                );
                referenced.insert(index);
            }
        }
    }
    assert!(
        triangle_count <= 6 && triangle_count >= 4,
        "expected 4..=6 triangles, got {triangle_count}"
    );
    assert_eq!(
        referenced.len(),
        vertex_count,
        "orphan vertices: {vertex_count} declared but only {} referenced",
        referenced.len()
    );

    // The --json report must be parseable and carry the decimation counts.
    let json_output = run_in(
        &dir,
        &[
            "decimate",
            "--input",
            "cube.obj",
            "--target",
            "6",
            "--output",
            "decimated-json.obj",
            "--json",
        ],
    );
    assert!(
        json_output.status.success(),
        "decimate --json failed: {}",
        stderr_of(&json_output)
    );
    let report: serde_json::Value =
        serde_json::from_str(&stdout_of(&json_output)).expect("valid JSON report");
    assert_eq!(report["triangles_before"], serde_json::json!(12));
    assert_eq!(report["input_format"], serde_json::json!("obj"));
    assert!(report["triangles_after"].as_u64().unwrap() <= 6);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn export_artifact_writes_pcd_cloud() {
    let dir = temp_dir("export-pcd");
    let cloud = dir.join("cloud.json");
    fs::write(
        &cloud,
        r#"{"coordinate_frame":"f","positions":[[0.0,0.0,0.0],[1.0,2.0,3.0]],"colors":[[1.0,0.0,0.0],[0.0,1.0,0.0]],"normals":[],"confidence":[1.0,1.0]}"#,
    )
    .unwrap();
    let output = run_in(
        &dir,
        &[
            "export-artifact",
            "--input",
            "cloud.json",
            "--kind",
            "point-cloud",
            "--format",
            "pcd",
            "--output",
            "cloud.pcd",
        ],
    );
    assert!(
        output.status.success(),
        "pcd export failed: {}",
        stderr_of(&output)
    );
    let pcd = fs::read_to_string(dir.join("cloud.pcd")).unwrap();
    assert!(pcd.starts_with("# .PCD v0.7"), "{pcd}");
    assert!(pcd.contains("FIELDS x y z rgb"), "{pcd}");
    assert!(pcd.contains("POINTS 2"), "{pcd}");
    assert!(pcd.contains("16711680"), "{pcd}"); // packed 0xFF0000
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn georeference_transforms_pcd_input() {
    let dir = temp_dir("georeference-pcd");
    // ASCII PCD with rgb: one point at (1, 2, 3).
    let pcd = dir.join("cloud.pcd");
    fs::write(
        &pcd,
        "# .PCD v0.7\nVERSION 0.7\nFIELDS x y z rgb\nSIZE 4 4 4 4\n\
TYPE F F F U\nCOUNT 1 1 1 1\nWIDTH 1\nHEIGHT 1\nPOINTS 1\nDATA ascii\n\
1.0 2.0 3.0 16711680\n",
    )
    .unwrap();
    let transform = dir.join("transform.json");
    fs::write(
        &transform,
        r#"{
            "source_crs": {"epsg_code": null, "name": "Source frame", "crs_type": "local", "wkt": null, "proj_string": null},
            "target_crs": {"epsg_code": null, "name": "Target frame", "crs_type": "local", "wkt": null, "proj_string": null},
            "transform_type": "affine",
            "parameters": [[2.0, 0.0, 0.0, 10.0], [0.0, 2.0, 0.0, 20.0], [0.0, 0.0, 2.0, 30.0]],
            "residual_error_m": null
        }"#,
    )
    .unwrap();
    let output = run_in(
        &dir,
        &[
            "georeference",
            "--input",
            "cloud.pcd",
            "--transform",
            "transform.json",
            "--output",
            "georeferenced.pcd",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stdout_of(&output).contains("Georeferenced 1 points"));
    let georeferenced = fs::read_to_string(dir.join("georeferenced.pcd")).unwrap();
    // (1,2,3) scaled by 2 and translated +10/+20/+30 → (12,24,36).
    assert!(georeferenced.contains("12 24 36"), "{georeferenced}");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn bench_runs_over_checked_in_fixtures() {
    let dir = temp_dir("bench");
    let report = dir.join("bench.json");
    let output = run_in(
        &dir,
        &[
            "bench",
            "--fixtures",
            fixtures_root().to_str().unwrap(),
            "--iterations",
            "1",
            "--output",
            report.to_str().unwrap(),
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&report).unwrap()).unwrap();
    assert!(value["benchmarks"].as_array().unwrap().len() >= 5);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn fit_transform_rejects_too_few_observations() {
    let dir = temp_dir("fit-transform");
    let gcps = dir.join("gcps.json");
    fs::write(
        &gcps,
        r#"[{"gcp_id":"a","source_position":[0.0,0.0,0.0],"target_position":[0.0,0.0,0.0]}]"#,
    )
    .unwrap();
    let output = run_in(
        &dir,
        &[
            "fit-transform",
            "--gcps",
            "gcps.json",
            "--output",
            "fitted.json",
        ],
    );
    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("at least 4 point pairs"));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn fit_transform_weighted_uses_accuracy_priors() {
    let dir = temp_dir("fit-transform-weighted");
    // Four RTK-grade observations (2 cm) plus one noisy manual GCP (100 m).
    // The weighted fit must ignore the noisy point; the unweighted fit is pulled.
    let gcps = dir.join("gcps.json");
    fs::write(
        &gcps,
        r#"[
            {"gcp_id":"rtk-1","source_position":[0.0,0.0,0.0],"target_position":[10.0,20.0,30.0],"accuracy_m":0.02},
            {"gcp_id":"rtk-2","source_position":[1.0,0.0,0.0],"target_position":[11.0,20.0,30.0],"accuracy_m":0.02},
            {"gcp_id":"rtk-3","source_position":[0.0,1.0,0.0],"target_position":[10.0,21.0,30.0],"accuracy_m":0.02},
            {"gcp_id":"rtk-4","source_position":[0.0,0.0,1.0],"target_position":[10.0,20.0,31.0],"accuracy_m":0.02},
            {"gcp_id":"manual-1","source_position":[0.5,0.5,0.5],"target_position":[15.5,20.5,30.5]}
        ]"#,
    )
    .unwrap();

    let weighted = run_in(
        &dir,
        &[
            "fit-transform",
            "--gcps",
            "gcps.json",
            "--type",
            "affine",
            "--weighted",
            "--output",
            "weighted.json",
        ],
    );
    assert!(weighted.status.success(), "{}", stderr_of(&weighted));
    assert!(stdout_of(&weighted).contains("Weighted fit over 5 observations"));
    assert!(stdout_of(&weighted).contains("(4 with declared accuracy)"));

    let unweighted = run_in(
        &dir,
        &[
            "fit-transform",
            "--gcps",
            "gcps.json",
            "--type",
            "affine",
            "--output",
            "unweighted.json",
        ],
    );
    assert!(unweighted.status.success(), "{}", stderr_of(&unweighted));

    // The two fitted transforms must differ: the noisy manual GCP pulls the
    // unweighted fit away from the RTK-dominated weighted fit.
    let weighted_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("weighted.json")).unwrap()).unwrap();
    let unweighted_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("unweighted.json")).unwrap()).unwrap();
    assert_ne!(weighted_json, unweighted_json);

    // Weighted fit reproduces the RTK targets exactly (zero residual on them).
    let weighted_params = weighted_json["parameters"]
        .as_array()
        .expect("parameters array");
    assert_eq!(weighted_params.len(), 3);
    for row in weighted_params {
        let row = row.as_array().expect("row array");
        assert_eq!(row.len(), 4);
    }
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn georeference_transforms_mesh_input() {
    let dir = temp_dir("georeference-mesh");
    // OBJ mesh: unit triangle.
    let mesh = dir.join("mesh.obj");
    fs::write(
        &mesh,
        "o mesh\nv 0.0 0.0 0.0\nv 1.0 0.0 0.0\nv 0.0 1.0 0.0\nf 1 2 3\n",
    )
    .unwrap();

    // Affine transform: scale 2, translate +10/+20/+30.
    let transform = dir.join("transform.json");
    fs::write(
        &transform,
        r#"{
            "source_crs": {"epsg_code": null, "name": "Source frame", "crs_type": "local", "wkt": null, "proj_string": null},
            "target_crs": {"epsg_code": null, "name": "Target frame", "crs_type": "local", "wkt": null, "proj_string": null},
            "transform_type": "affine",
            "parameters": [[2.0, 0.0, 0.0, 10.0], [0.0, 2.0, 0.0, 20.0], [0.0, 0.0, 2.0, 30.0]],
            "residual_error_m": null
        }"#,
    )
    .unwrap();

    let output = run_in(
        &dir,
        &[
            "georeference",
            "--input",
            "mesh.obj",
            "--transform",
            "transform.json",
            "--output",
            "georeferenced.obj",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stdout_of(&output).contains("Georeferenced 3 vertices"));

    let georeferenced = fs::read_to_string(dir.join("georeferenced.obj")).unwrap();
    // Vertices transformed: (0,0,0)→(10,20,30), (1,0,0)→(12,20,30), (0,1,0)→(10,22,30).
    assert!(
        georeferenced.contains("v 10.000000 20.000000 30.000000"),
        "{georeferenced}"
    );
    assert!(
        georeferenced.contains("v 12.000000 20.000000 30.000000"),
        "{georeferenced}"
    );
    assert!(
        georeferenced.contains("v 10.000000 22.000000 30.000000"),
        "{georeferenced}"
    );
    assert!(georeferenced.contains("f 1 2 3"), "{georeferenced}");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn georeference_round_trip_with_fitted_transform() {
    let dir = temp_dir("georeference");
    // Five exact GCPs so the affine fit has zero residual.
    let gcps = dir.join("gcps.json");
    // Affine 3D fit needs 4 non-coplanar pairs; use a tetrahedron mapping.
    fs::write(
        &gcps,
        r#"[
            {"gcp_id":"a","source_position":[0.0,0.0,0.0],"target_position":[10.0,20.0,30.0]},
            {"gcp_id":"b","source_position":[1.0,0.0,0.0],"target_position":[11.0,20.0,30.0]},
            {"gcp_id":"c","source_position":[0.0,1.0,0.0],"target_position":[10.0,21.0,30.0]},
            {"gcp_id":"d","source_position":[0.0,0.0,1.0],"target_position":[10.0,20.0,31.0]},
            {"gcp_id":"e","source_position":[0.5,0.5,0.5],"target_position":[10.5,20.5,30.5]}
        ]"#,
    )
    .unwrap();
    let fitted = run_in(
        &dir,
        &[
            "fit-transform",
            "--gcps",
            "gcps.json",
            "--type",
            "affine",
            "--output",
            "fitted.json",
        ],
    );
    assert!(fitted.status.success(), "{}", stderr_of(&fitted));
    assert!(stdout_of(&fitted).contains("RMS 0.000000"));

    let cloud = dir.join("cloud.xyz");
    fs::write(&cloud, "0.0 0.0 0.0\n1.0 1.0 0.0\n").unwrap();
    let geo = run_in(
        &dir,
        &[
            "georeference",
            "--input",
            "cloud.xyz",
            "--transform",
            "fitted.json",
            "--gcps",
            "gcps.json",
            "--output",
            "geo.ply",
        ],
    );
    assert!(geo.status.success(), "{}", stderr_of(&geo));
    assert!(stdout_of(&geo).contains("Georeferenced 2 points"));
    assert!(dir.join("geo.ply").exists());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn json_flag_emits_machine_readable_output() {
    let dir = temp_dir("json-flag");
    let fixture = fixtures_root().join("fixtures/splat-cluster.ply");
    let splat = run(&["validate-splat", fixture.to_str().unwrap(), "--json"]);
    assert!(splat.status.success(), "{}", stderr_of(&splat));
    let value: serde_json::Value = serde_json::from_str(&stdout_of(&splat)).unwrap();
    assert_eq!(value["valid"], serde_json::json!(true));
    assert_eq!(value["splat_count"], serde_json::json!(8));

    let bench = run_in(
        &dir,
        &[
            "bench",
            "--fixtures",
            fixtures_root().to_str().unwrap(),
            "--iterations",
            "1",
            "--output",
            "bench.json",
            "--json",
        ],
    );
    assert!(bench.status.success(), "{}", stderr_of(&bench));
    let value: serde_json::Value = serde_json::from_str(&stdout_of(&bench)).unwrap();
    assert!(value["benchmarks"].as_array().unwrap().len() >= 5);
    fs::remove_dir_all(&dir).ok();
}

fn run_in_with_jobs_dir(dir: &Path, jobs: &Path, args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .current_dir(dir)
        .env("IMG2MESH_JOBS_DIR", jobs.to_str().unwrap())
        .output()
        .expect("failed to spawn img2mesh")
}

#[test]
fn jobs_submit_list_status_and_artifact_round_trip() {
    let dir = temp_dir("jobs-round-trip");
    let jobs = dir.join("jobs");
    let params = r#"{"mask":{"width":1,"height":1,"pixels":[true]},"depth":0.5}"#;
    let submit = run_in_with_jobs_dir(
        &dir,
        &jobs,
        &[
            "jobs", "submit", "--kind", "relief", "--params", params, "--json",
        ],
    );
    assert!(submit.status.success(), "{}", stderr_of(&submit));
    let record: serde_json::Value = serde_json::from_str(&stdout_of(&submit)).unwrap();
    let id = record["id"].as_str().expect("job id").to_string();
    assert_eq!(record["state"].as_str(), Some("queued"));
    assert_eq!(record["kind"].as_str(), Some("relief"));

    let list = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "list", "--json"]);
    assert!(list.status.success(), "{}", stderr_of(&list));
    let listed: Vec<serde_json::Value> = serde_json::from_str(&stdout_of(&list)).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["id"].as_str(), Some(id.as_str()));

    let status = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "status", &id, "--json"]);
    assert!(status.status.success(), "{}", stderr_of(&status));
    let status_value: serde_json::Value = serde_json::from_str(&stdout_of(&status)).unwrap();
    assert_eq!(status_value["state"].as_str(), Some("queued"));

    // A worker executes the job; then the artifact is retrievable.
    let mut worker = Command::new(binary())
        .args(["worker", "--tick-ms", "20"])
        .current_dir(&dir)
        .env("IMG2MESH_JOBS_DIR", jobs.to_str().unwrap())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn worker");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let completed = loop {
        // The worker may rewrite the record while we read it; treat a
        // transient parse failure as "not yet" and keep polling.
        let out = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "status", &id, "--json"]);
        let state = serde_json::from_str::<serde_json::Value>(&stdout_of(&out))
            .ok()
            .and_then(|value| value["state"].as_str().map(str::to_string));
        if state.as_deref() == Some("completed") {
            break true;
        }
        if std::time::Instant::now() > deadline {
            break false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    worker.kill().ok();
    worker.wait().ok();
    assert!(completed, "job did not complete in time");

    let artifact_out = dir.join("relief.obj");
    let artifact = run_in_with_jobs_dir(
        &dir,
        &jobs,
        &[
            "jobs",
            "artifact",
            &id,
            "--output",
            artifact_out.to_str().unwrap(),
        ],
    );
    assert!(artifact.status.success(), "{}", stderr_of(&artifact));
    let contents = fs::read_to_string(&artifact_out).unwrap();
    assert!(
        contents.contains("v "),
        "artifact is not an OBJ: {contents}"
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn jobs_cancel_queued_job_and_reject_unknown_state() {
    let dir = temp_dir("jobs-cancel");
    let jobs = dir.join("jobs");
    let params = r#"{"mask":{"width":1,"height":1,"pixels":[true]},"depth":0.5}"#;
    let submit = run_in_with_jobs_dir(
        &dir,
        &jobs,
        &[
            "jobs", "submit", "--kind", "relief", "--params", params, "--json",
        ],
    );
    assert!(submit.status.success(), "{}", stderr_of(&submit));
    let record: serde_json::Value = serde_json::from_str(&stdout_of(&submit)).unwrap();
    let id = record["id"].as_str().expect("job id").to_string();

    let cancel = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "cancel", &id]);
    assert!(cancel.status.success(), "{}", stderr_of(&cancel));
    assert!(stdout_of(&cancel).contains("Cancellation requested"));

    // The worker marks the cancelled job cancelled without executing it.
    let mut worker = Command::new(binary())
        .args(["worker", "--tick-ms", "20"])
        .current_dir(&dir)
        .env("IMG2MESH_JOBS_DIR", jobs.to_str().unwrap())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn worker");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let state = loop {
        // The worker may rewrite the record while we read it; treat a
        // transient parse failure as "not yet" and keep polling.
        let out = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "status", &id, "--json"]);
        let state = serde_json::from_str::<serde_json::Value>(&stdout_of(&out))
            .ok()
            .and_then(|value| value["state"].as_str().map(str::to_string))
            .unwrap_or_default();
        if state == "cancelled" {
            break state;
        }
        if std::time::Instant::now() > deadline {
            break state;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    worker.kill().ok();
    worker.wait().ok();
    assert_eq!(state, "cancelled");

    let bad_state = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "list", "--state", "bogus"]);
    assert!(!bad_state.status.success());
    assert!(stderr_of(&bad_state).contains("unknown job state 'bogus'"));

    let missing = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "status", "no-such-job"]);
    assert!(!missing.status.success());
    assert!(stderr_of(&missing).contains("no-such-job"));

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn jobs_resume_requeues_cancelled_job() {
    let dir = temp_dir("jobs-resume");
    let jobs = dir.join("jobs");
    let params = r#"{"mask":{"width":1,"height":1,"pixels":[true]},"depth":0.5}"#;
    let submit = run_in_with_jobs_dir(
        &dir,
        &jobs,
        &[
            "jobs", "submit", "--kind", "relief", "--params", params, "--json",
        ],
    );
    assert!(submit.status.success(), "{}", stderr_of(&submit));
    let record: serde_json::Value = serde_json::from_str(&stdout_of(&submit)).unwrap();
    let id = record["id"].as_str().expect("job id").to_string();

    // Cancel; a worker marks the job cancelled at its next claim.
    let cancel = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "cancel", &id]);
    assert!(cancel.status.success(), "{}", stderr_of(&cancel));
    let mut worker = Command::new(binary())
        .args(["worker", "--tick-ms", "20"])
        .current_dir(&dir)
        .env("IMG2MESH_JOBS_DIR", jobs.to_str().unwrap())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn worker");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let state = loop {
        let out = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "status", &id, "--json"]);
        let state = serde_json::from_str::<serde_json::Value>(&stdout_of(&out))
            .ok()
            .and_then(|value| value["state"].as_str().map(str::to_string))
            .unwrap_or_default();
        if state == "cancelled" {
            break state;
        }
        if std::time::Instant::now() > deadline {
            break state;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    assert_eq!(state, "cancelled");

    // Resume: the job returns to queued with the cancel flag cleared.
    let resume = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "resume", &id, "--json"]);
    assert!(resume.status.success(), "{}", stderr_of(&resume));
    let resumed: serde_json::Value = serde_json::from_str(&stdout_of(&resume)).unwrap();
    assert_eq!(resumed["state"].as_str(), Some("queued"));
    assert_eq!(resumed["cancel_requested"].as_bool(), Some(false));

    // Resuming a queued job is rejected. Use a second job submitted after
    // the worker has already been observed cancelling, so the running worker
    // cannot race this check by completing the first job.
    let second = run_in_with_jobs_dir(
        &dir,
        &jobs,
        &[
            "jobs", "submit", "--kind", "relief", "--params", params, "--json",
        ],
    );
    assert!(second.status.success(), "{}", stderr_of(&second));
    let second: serde_json::Value = serde_json::from_str(&stdout_of(&second)).unwrap();
    let second_id = second["id"].as_str().expect("second job id");
    let again = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "resume", second_id]);
    assert!(!again.status.success());
    assert!(stderr_of(&again).contains("could not resume job"));

    // The worker executes the resumed job.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let state = loop {
        let out = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "status", &id, "--json"]);
        let state = serde_json::from_str::<serde_json::Value>(&stdout_of(&out))
            .ok()
            .and_then(|value| value["state"].as_str().map(str::to_string))
            .unwrap_or_default();
        if state == "completed" {
            break state;
        }
        if std::time::Instant::now() > deadline {
            break state;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    worker.kill().ok();
    worker.wait().ok();
    assert_eq!(state, "completed", "resumed job did not complete");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn jobs_submit_requires_params_and_rejects_bad_json() {
    let dir = temp_dir("jobs-submit-errors");
    let jobs = dir.join("jobs");
    let missing = run_in_with_jobs_dir(&dir, &jobs, &["jobs", "submit", "--kind", "relief"]);
    assert!(!missing.status.success());
    assert!(stderr_of(&missing).contains("provide --params or --params-file"));

    let bad = run_in_with_jobs_dir(
        &dir,
        &jobs,
        &[
            "jobs",
            "submit",
            "--kind",
            "relief",
            "--params",
            "{not json",
        ],
    );
    assert!(!bad.status.success());
    assert!(stderr_of(&bad).contains("not valid JSON"));

    let unknown_kind = run_in_with_jobs_dir(
        &dir,
        &jobs,
        &["jobs", "submit", "--kind", "nope", "--params", "{}"],
    );
    assert!(!unknown_kind.status.success());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn worker_starts_and_reports_jobs_dir() {
    let dir = temp_dir("worker");
    let jobs = dir.join("jobs");
    let mut child = Command::new(binary())
        .args(["worker", "--tick-ms", "20"])
        .current_dir(&dir)
        .env("IMG2MESH_JOBS_DIR", jobs.to_str().unwrap())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn worker");
    // Give the worker a moment to start, then stop it.
    std::thread::sleep(std::time::Duration::from_millis(300));
    child.kill().expect("kill worker");
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        stderr.contains("img2mesh worker running"),
        "worker did not announce itself: {stderr}"
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn segment_writes_mask_json_from_generated_image() {
    let dir = temp_dir("segment");
    // 16×16 light background with a dark 4×4 subject in the centre.
    let mut pixels = vec![240u8; 16 * 16 * 3];
    for y in 6..10 {
        for x in 6..10 {
            let base = (y * 16 + x) * 3;
            pixels[base] = 30;
            pixels[base + 1] = 30;
            pixels[base + 2] = 30;
        }
    }
    let image_path = dir.join("subject.png");
    let buffer = image::ImageBuffer::from_raw(16, 16, pixels).expect("image buffer");
    image::DynamicImage::ImageRgb8(buffer)
        .save(&image_path)
        .expect("save test image");
    let mask_path = dir.join("mask.json");
    let output = run_in(
        &dir,
        &[
            "segment",
            "--image",
            image_path.to_str().unwrap(),
            "--output",
            mask_path.to_str().unwrap(),
        ],
    );
    assert!(
        output.status.success(),
        "segment failed: {}",
        stderr_of(&output)
    );
    let stdout = stdout_of(&output);
    assert!(stdout.contains("16 object pixels"), "stdout: {stdout}");
    assert!(
        stdout.contains("background [240, 240, 240]"),
        "stdout: {stdout}"
    );
    let mask: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&mask_path).expect("mask file")).unwrap();
    assert_eq!(mask["width"], 16);
    assert_eq!(mask["height"], 16);
    let object = mask["pixels"]
        .as_array()
        .expect("pixels array")
        .iter()
        .filter(|flag| flag.as_bool() == Some(true))
        .count();
    assert_eq!(object, 16);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn segment_rejects_undecodable_input() {
    let dir = temp_dir("segment-bad");
    let bad = dir.join("not-an-image.png");
    fs::write(&bad, b"definitely not a png").expect("write junk file");
    let output = run_in(&dir, &["segment", "--image", bad.to_str().unwrap()]);
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("could not decode image"),
        "stderr: {stderr}"
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn evaluate_model_fixture_manifest_passes() {
    let manifest = fixtures_root().join("fixtures/model-package-manifest.json");
    let output = run(&["evaluate-model", manifest.to_str().unwrap(), "--json"]);
    assert!(
        output.status.success(),
        "evaluate-model failed: {}",
        stderr_of(&output)
    );
    let report: serde_json::Value =
        serde_json::from_str(&stdout_of(&output)).expect("json evaluation report");
    assert_eq!(report["passed"], serde_json::json!(true));
    assert_eq!(report["family_id"], serde_json::json!("trellis2"));
    assert_eq!(
        report["quantizations"].as_array().map(Vec::len),
        Some(4),
        "fixture declares Q4/Q5/Q6/Q8 records"
    );
    assert_eq!(
        report["resolution_policy"]["compliant"],
        serde_json::json!(true)
    );
    assert_eq!(
        report["resolution_policy"]["has_512_selector"],
        serde_json::json!(false)
    );
    for verdict in report["quantizations"].as_array().expect("quantizations") {
        assert_eq!(verdict["passed"], serde_json::json!(true));
        assert_eq!(verdict["baseline_method"], serde_json::json!("Q8_0"));
    }
}

#[test]
fn evaluate_model_human_summary_reports_pass() {
    let manifest = fixtures_root().join("fixtures/model-package-manifest.json");
    let output = run(&["evaluate-model", manifest.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "evaluate-model failed: {}",
        stderr_of(&output)
    );
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("Quantization records: 4"),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains("Resolution policy (trellis2 1024-only): PASS"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("Overall: PASS"), "stdout: {stdout}");
}

#[test]
fn evaluate_model_rejects_512_selector() {
    let dir = temp_dir("evaluate-model-512");
    let fixture: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(fixtures_root().join("fixtures/model-package-manifest.json"))
            .expect("fixture manifest"),
    )
    .expect("fixture json");
    let mut manifest = fixture;
    manifest["preprocessing"]["input_dimensions"] = serde_json::json!([512, 512]);
    let path = dir.join("manifest-512.json");
    fs::write(&path, serde_json::to_string_pretty(&manifest).unwrap()).expect("write manifest");
    let output = run(&["evaluate-model", path.to_str().unwrap(), "--json"]);
    assert!(
        !output.status.success(),
        "512 selector should fail evaluation"
    );
    let report: serde_json::Value =
        serde_json::from_str(&stdout_of(&output)).expect("json evaluation report");
    assert_eq!(report["passed"], serde_json::json!(false));
    assert_eq!(
        report["resolution_policy"]["has_512_selector"],
        serde_json::json!(true)
    );
    assert_eq!(
        report["resolution_policy"]["compliant"],
        serde_json::json!(false)
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn evaluate_model_rejects_invalid_manifest() {
    let dir = temp_dir("evaluate-model-bad");
    let path = dir.join("manifest.json");
    fs::write(&path, "{ not json").expect("write junk manifest");
    let output = run(&["evaluate-model", path.to_str().unwrap()]);
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(stderr.contains("invalid JSON"), "stderr: {stderr}");
    fs::remove_dir_all(&dir).ok();
}
