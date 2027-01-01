# Implementation Roadmap

Outcome-based phases. Each phase is delivered in small, testable vertical slices; the roadmap is not a claim that all capabilities already exist.

## Phase 0 — Product and engineering foundation

**Status: documentation and first workspace bootstrap available.**

- Product requirements, user journeys, UX specification, architecture and ADRs.
- Three typed output families and single-image inferred-geometry policy.
- Lux3D model/runtime research and drone/geospatial metadata research.
- Rust workspace and initial contracts/CLI/API/MCP/CSR shell.

**Exit:** clean native and WASM builds; approved schemas, coordinate conventions, dependency/license policy and CI.

## Phase 1 — Browser application, projects and viewer

**Status: in progress.**

- Harden workspace and CI; commit lockfile and build instructions.
- Build project create/save/reopen/migrate and asset storage (IndexedDB/OPFS).
  - **Progress:** IndexedDB persistence implemented with save/list/load/delete operations and Studio UI integration. OPFS asset storage implemented with content-hash-keyed write/read/delete/list operations, quota inspection and Studio UI integration (store/list/verify/delete controls; verify re-reads each asset and re-computes its content hash).
- Decode selected images, preserve raw EXIF/XMP and normalize capture metadata. **Completed:** JPEG/PNG/WebP decoding with format validation, raw EXIF/XMP preservation, normalized capture metadata (dimensions, timestamp, camera, lens, focal length, exposure, GPS, orientation) and provenance tracking.
- Implement a typed browser viewer adapter and prove GLB mesh + PLY point-cloud rendering. **Completed:** Three.js viewer adapter with byte-based mesh/point-cloud/splat loaders, content-based format detection, continuous render loop started on init, pending-model queue and WebGL2/WebGPU capability report; viewer UI in Studio with canvas, controls and status display.
- Implement a dedicated Gaussian-splat loader/renderer proof; test SOG/SPZ/PLY format options. **In progress:** header-driven PLY parser (property-name resolution, `f_dc_*`/RGB, sigmoid opacity, rotation, anisotropic scale) now supports ASCII, binary little-endian and binary big-endian records (typed scalar properties, list properties rejected), plus a dedicated point-sprite splat renderer with per-splat size/opacity/color; SOG/SPZ/SPLAT/KSPLAT and oriented-ellipse projection remain planned.
- Complete responsive landing/docs/studio, accessibility, errors, cancellation and resource indicators. **In progress:** projects save original capture bytes under a stable ID with reopen/delete; reconstruction has cooperative cancellation and a Cancel button; status regions use `aria-live="polite"`. Responsive layout and resource indicators remain.

**Exit:** browser creates, persists and reopens a project, reads capture media locally and renders one fixture of each output representation on documented browser/device classes.

## Phase 2 - Reconstruction pipeline
**Completed:** Three.js viewer adapter with mesh and point cloud loading; viewer UI in Studio with canvas, controls and status display.

**Progress:** IndexedDB persistence implemented with save/list/load/delete operations and Studio UI integration. OPFS asset storage implemented with content-hash keyed write/read/delete/list operations, quota inspection and Studio UI integration.

**Completed:** JPEG/PNG/WebP decoding with format validation, raw EXIF/XMP preservation, normalized capture metadata (dimensions, timestamp, camera, lens focal length, exposure, GPS, orientation) and provenance tracking.

**Completed:** Reconstruction pipeline contract types and implementation modules: capture QA (duplicate detection, blur detection, exposure analysis, camera grouping, overlap estimation, GPS validity), sparse SfM (feature extraction, feature matching, geometric verification, camera pose estimation, sparse landmark triangulation), dense reconstruction (depth estimation, depth filtering, point cloud fusion, normal estimation) and mesh generation (Poisson, ball pivoting, alpha shapes with quality metrics). Studio UI integration with reconstruction controls and status display.

**Next:** Complete responsive layout/docs/accessibility, errors, cancellation and resource indicators.

## Phase 3 - Capture QA and project metadata

- Per-image/camera metadata archive, normalized metadata and provenance.
- Blur/exposure/duplicate detection; camera grouping and overlap/coverage diagnostics.
- Optional GPS/IMU/RTK/PPK telemetry joins, GCP records and flight-path view.
- Derived headings, speed, footprints, GSD and quality indicators only when required inputs are present.
- Explicit CRS, vertical datum, coordinate frame, transform and accuracy.

**Exit:** repeatable capture report with source values, derived estimates and clear uncertainty/accuracy.

## Phase 3 — Sparse reconstruction (SfM)

- Evaluate feature detectors/descriptors and matching.
- Geometric verification, camera calibration, incremental/global camera solve and bundle adjustment.
- Use GPS/IMU as optional priors; preserve raw priors and optimized estimates separately.
- Benchmark a small native/browser envelope against COLMAP reference fixtures.

**Exit:** reproducible sparse scene/camera recovery with measurable reprojection error, pose error, completeness and memory limits.

**Completed:** Sparse SfM geometry rewritten with genuine algorithms: FAST-12 corner detection with ORB-style 128-bit binary descriptors, Hamming-distance matching with ratio test, Hartley-normalized 8-point RANSAC geometric verification (Sampson thresholding, least-squares refinement), two-view relative pose (5-parameter polar translation, multi-start Levenberg–Marquardt), DLT triangulation with depth/sign verification, incremental registration with reprojection-error gating and rollback, and Gauss–Newton bundle adjustment (`sfm_geometry` module). End-to-end synthetic scene test registers 3/3 cameras into a single component; 14 SfM-related core tests pass. COLMAP reference benchmarking remains planned.

## Phase 4 — Dense reconstruction and point clouds

- Per-image depth estimation or MVS, depth consistency and filtering.
- Fusion into dense clouds; estimate normals and confidence.
- Crop, transform, downsample, outlier filter, chunk and build LOD.
- PLY/XYZ/PCD first; geospatial formats after CRS correctness.

**Exit:** validated dense point cloud with documented accuracy and resource profile.

## Phase 5 — Surface reconstruction and mesh workflow

- Compare Poisson, ball pivoting, alpha shapes and other surface methods.
- Topology checks, cleanup, hole repair, smoothing and decimation.
- UV generation, material/texture projection and bake.
- GLB/glTF, OBJ/MTL, PLY and STL round-trip fixtures.

**Completed:** Genuine mesh-generation pipeline replacing the placeholder fan/neighborhood triangulation: PCA best-fit-plane projection, Bowyer-Watson Delaunay triangulation with a corrected symmetric-3×3 eigen solver (degenerate-eigenvalue fallback), consistent triangle orientation, method-specific filtering (ball-pivoting circumradius/normal agreement, alpha-shape circumradius, Poisson Laplacian smoothing) and real topology metrics (watertight, genus from the edge graph). Verified by 152 core tests and CLI end-to-end runs over planar-grid, sphere and collinear fixtures with all three methods.

**Exit:** surface generation with completeness, topology, deviation and texture quality checks.

## Phase 6 — Single-image-to-3D

**Completed:** Deterministic mask/silhouette relief and extrusion implemented via `extrude_binary_mask` in core crate, available through CLI, loopback HTTP API and MCP. Browser Studio exposes deterministic relief tool with Canvas2D preview and OBJ download.

**Completed:** Model package contract types implemented with manifest schema, file inventory, license records, attribution and baseline references. Model package inspection implemented: manifest validation (schema version, traversal-safe paths, duplicate/zero-byte/unknown-role rejection, SHA-256 format, license records, attribution) and file verification (presence, byte length, SHA-256, strict-mode unexpected-file rejection) with CLI `validate-model-package`. Runtime adapter interface implemented with backend-neutral trait for WebGPU, CUDA and remote execution. Preprocessing contracts implemented for TripoSR (512×512), TripoSG (1024×1024) and TRELLIS.2 (1024×1024) with exact preprocessing steps (foreground isolation, alpha bounds cropping, square padding, subject framing, resizing, background compositing).

**Research:** TripoSR browser ONNX/WebGPU experiment planned. Community converter reports ~485 MB INT8 triplane model plus 0.2 MB decoder. Model-on-demand, not a tiny app asset. Treat as experimental until independently validated.

**Research:** TripoSG and TRELLIS.2 comparison on local/remote backends planned. TRELLIS.2 requires 4B parameters and documented Linux/NVIDIA setup with at least 24 GB GPU memory. Not a tiny browser model.

**In progress:** TRELLIS.2 1024-only output strategy. Policy enforcement implemented in the evaluation harness (`inference_eval`): trellis2 manifests must declare 1024×1024 input dimensions and must not expose a 512 resolution selector; CLI `evaluate-model` reports compliance and exits non-zero on violation. Audit of shared vs resolution-specific transformers and standalone-1024 vs 1024-cascade benchmarks remain planned (require model weights).

**In progress:** Q4/Q5/Q6/Q8 GGUF quantization evaluation. Evaluation harness implemented (`inference_eval` + CLI `evaluate-model`): Q8-family baseline gate, minimum quality parity 0.95, positive finite performance/memory ratios, per-backend (CUDA/Vulkan/WebGPU) coverage checks derived from claimed providers; synthetic compliant fixture in `examples/fixtures/model-package-manifest.json`. Actual per-backend benchmarks against real weights remain planned.

**In progress:** Component-aware model registry implemented in core (`model_registry`): per-component register/load/release with device/system residency, memory budgets with `BudgetExceeded` enforcement, `release_all`, per-model listing and `MemoryReport` (device/system bytes, budgets, remaining capacity, loaded count). Adapter integration reporting real device memory remains planned.

**In progress:** Backend-neutral execution location implemented in the contract layer: `ExecutionLocation` (InBrowser/LocalNative/Remote), `InferenceProvider::location()` and `RuntimeAdapter::execution_location()` distinguish true in-browser WebGPU/WASM from local native and remote execution. Concrete adapter execution remains planned.

**In progress:** Reproducible core benchmark harness implemented: CLI `bench` runs deterministic timing benchmarks (relief extrusion, GLB/PLY/splat parsing, model package validation) over checked-in fixtures with a versioned JSON report; documented in `docs/development/BENCHMARKS.md`. Inference and browser benchmarks remain planned.

**In progress:** Record complete output as single-image-inferred; support category/prompt/mask/symmetry/reference hints. Provenance recording implemented in core (`build_single_image_provenance` + `GeometryOrigin`): full record from request + manifest, user-constraint hint extraction, inferred-geometry marking. Wiring into concrete adapter execution remains planned (adapters are placeholders until model runtimes land).

**Exit:** deterministic relief works without AI; one AI model reliably generates full plausible objects on a documented support matrix.

## Phase 7 — Gaussian-splat scene workflow

**Completed:** Typed Gaussian representation implemented with `GaussianSplat` and `GaussianSplatCloud` contract types. PLY format parser implemented with validation for position, scale, rotation, color and opacity. Validation includes NaN/Inf checks, quaternion normalization warnings and bounding box computation.

**Planned:** SOG/SPZ/SPLAT/KSPLAT format support. Dedicated viewer/worker loader with culling, transforms, selection and compression diagnostics.

**Research:** Native/remote training/optimization from calibrated images and sparse camera initialization. Browser optimization evaluated separately; rendering does not imply training support.

**Exit:** interoperable splat import/view/edit/export and documented native/remote training path.

## Phase 8 — Geospatial, API, CLI and MCP expansion

**Completed:** CRS and georeferencing contract types implemented with `CoordinateReferenceSystem`, `VerticalDatum`, `GeoreferencingAccuracy`, `GroundControlPoint`, `GeoreferencingTransform`, `GeoreferencedArtifact`, `FlightPath` and `FlightWaypoint` types. Validation functions for CRS and GCP implemented.

**Completed:** CLI expanded with `capture-qa`, `sfm`, `dense-reconstruction`, `mesh-generation`, `validate-splat` and `validate-crs` commands. Commands provide placeholder implementations with clear notes about required full implementation.

**Completed:** Durable Axum API job queue (`crates/server/src/jobs.rs`): JSON job store with atomic writes under `IMG2MESH_JOBS_DIR`, submit/status/list/cancel/artifact HTTP endpoints, single in-process worker with 50 ms polling, restart recovery (interrupted running jobs marked failed) and stage-boundary cancellation. Verified by 9 unit tests and a live end-to-end HTTP run.

**Completed:** MCP job tools (`submit_job`, `job_status`, `list_jobs`, `cancel_job`, `job_artifact`) operate on the shared disk-first job store (`IMG2MESH_JOBS_DIR`), verified cross-process against the API server's worker.

**Completed:** Georeferencing transform application (identity, affine 3×4 matrix, Helmert 7-parameter) and residual error computation implemented in core with 5 unit tests.

**Completed:** Georeferencing workflow wired end to end: `transform_point_cloud` (positions via the full transform, normals rotated by the linear part and renormalized, coordinate frame updated to the target CRS name), detailed `ResidualReport` (per-point/RMS/mean/max) with `compute_gcp_residuals` over typed `GcpObservation` source/target pairs, and CLI `georeference` command (PLY/XYZ/JSON input detection by content, PLY/XYZ/JSON output by extension, optional GCP residual report, source/target CRS validation). Verified by 6 new core unit tests (14 geospatial total, 124 workspace) and a live CLI run over XYZ input with an affine transform and GCP observations.

**Completed:** GCP adjustment: least-squares fitting of affine 3×4 parameters (per-coordinate normal equations with partial-pivoting solver) and Helmert 7 parameters (Gauss-Newton with numerical Jacobian, centroid/RMS-radius initial estimate) from `GcpObservation` pairs via `fit_transform_parameters`; CLI `fit-transform` command writes a complete `GeoreferencingTransform` JSON with `residual_error_m` from the fitted residual report. Verified by 7 new core unit tests (21 geospatial, 131 workspace) and live CLI runs (affine and Helmert fits with zero residual on exact GCPs, round-trip through `georeference`, clear errors for unsupported types and missing files).

**Completed:** MCP project inspection and export tools with filesystem sandbox and bounded inputs: `inspect_project` (manifest validation plus project/capture/artifact summary JSON) and `export_project` (bounded ZIP archive of manifest plus every referenced capture and artifact file). Sandboxed by an explicit `IMG2MESH_PROJECT_ROOT`, canonical path checks that reject escapes, a 10 MiB manifest cap and 4096-file / 512 MiB export bounds. Verified by a live stdio end-to-end run (inspect summary, archive round-trip through the core reader, escape rejection, missing-root rejection).

**Completed:** Job retention and a dedicated worker process: `JobQueue::prune_terminal` with a `RetentionPolicy` (max age, max keep) removes terminal job records and their artifacts while never touching queued/running jobs, applied by the HTTP API on startup and every 60 s via `IMG2MESH_JOB_RETENTION_MS`/`IMG2MESH_JOB_RETENTION_MAX`; `img2mesh worker` CLI command drives the shared store as a dedicated worker and `IMG2MESH_API_NO_WORKER=1` runs the API without an in-process worker. Verified by 3 new core unit tests (12 jobs total, 134 core) and a live HTTP end-to-end run (retention pruning and cross-process worker completion).

**In progress:** CRS conversion implemented for WGS84 (EPSG:4326) ↔ Web Mercator (EPSG:3857) (`convert_crs_point` with standard Mercator formulas, WGS84 semi-major axis, ±85.06° latitude limit, identity passthrough, clear rejection for unsupported CRS pairs); 6 unit tests with known reference values. RTK/PPK priors implemented (`GcpObservation.accuracy_m` + `observation_weight` inverse-variance weights, weighted affine/Helmert fits, `fit_transform_parameters_weighted`); 7 unit tests. Flight-path validation implemented (`validate_flight_path`); 11 unit tests. Georeferenced meshes implemented (`transform_mesh` over `TriangleMesh`, CLI `georeference` detects mesh inputs and writes OBJ/STL); 3 unit tests + 1 CLI integration test. Orthomosaic/DSM/DTM, full CLI inspect/import/reconstruct/resume/export commands and mid-execution checkpoints remain planned.

**Exit:** contract-tested native interfaces and validated geospatial deliverables.

## Phase 9 — Production hardening and release

**Completed:** Benchmark fixtures documentation created with fixture categories for reconstruction pipeline, single-image-to-3D, Gaussian splat and geospatial validation. License audit documentation created with dependency license tracking, model package license verification and compliance checklist. Release packaging documentation created with build process, packaging steps, release checklist and distribution guidelines.

**Planned:** Cross-platform builds, signing/checksums, SBOM, vulnerability and license audits. Browser/device/a11y tests; memory, throughput and quality benchmarks. Fuzz format parsers, archive handling, project migration and API boundaries. Durable jobs, cancellation/recovery and large-data streaming. Wiki publication, docs audit, release notes and reproducible release rehearsal.

**Exit:** release-grade app with explicit compatibility, quality and limitation statements.

## Global definition of done

Compilation alone is insufficient. Each feature requires user-visible behavior, correct failure handling, tests/fixtures, supported-target evidence, resource measurements, license review, documentation and an updated tracker.
