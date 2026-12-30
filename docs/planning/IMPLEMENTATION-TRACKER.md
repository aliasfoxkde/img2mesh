# Implementation Tracker

Last updated: 2026-12-29

## Status policy

- **Implemented:** code exists and the relevant automated tests pass.
- **Validated:** acceptance criteria, output quality, supported environments and performance evidence are recorded.
- **Planned:** documentation or scaffolding exists, but the user-facing capability is not operational.
- **Research:** candidate evaluated; no production dependency/integration decision.

## Current implementation branch
`main` - documentation, workspace foundation, project persistence, image ingestion, viewer adapter and reconstruction pipeline contract types. It is not a photogrammetry release.

| Area | Status | Evidence / next step |
|---|---|---|
| Reconstruction pipeline | Implemented | Contract types, capture QA, SfM, dense reconstruction, mesh generation modules; Studio UI integration |
| Product definition and requirements | Drafted | Product brief, requirements, user journeys and UX spec |
| Architecture and ADRs | Drafted | Rust core/CSR boundary, three output types, AI inference, deployment and coordinate policies |
| Lux3D research | Documented | `docs/research/LUX3D-TECHNICAL-REVIEW.md`; model contracts, canonical weights, quantization and parity lessons |
| Drone/geospatial research | Documented | EXIF/XMP retention, frame telemetry, pose priors, CRS/accuracy and QA |
| Rust workspace | Bootstrapped | `Cargo.toml`, five packages; clean native/wasm CI validation pending |
| Core project contract | Implemented foundation slice | Manifest schema v1, capture/artifact records, typed mesh/cloud/splat metadata, origin/provenance enum, kind consistency and path/reference validation |
| CLI | Implemented | `capabilities`, `init`, `validate`, `relief`, `capture-qa`, `sfm`, `dense-reconstruction`, `mesh-generation`, `export-artifact`, `validate-splat`, `validate-crs`, `georeference`, `fit-transform`, `validate-model-package`, `bench`; all commands run real core pipelines over image directories and interchange files |
| HTTP API | Implemented | Loopback health/capability, `POST /api/v1/relief`, `POST /api/v1/splats/validate` (PLY body) and `POST /api/v1/crs/validate` endpoints |
| MCP | Implemented | `capabilities`, `validate_project_manifest`, `extrude_mask`, `validate_crs`, `inspect_project` and `export_project` stdio tools |
| Leptos CSR UI | Starter implementation | Landing, 12-page offline-capable Markdown docs reader, Studio shell, local file-selection preview, and WASM relief-to-OBJ with bounded Canvas2D preview/yaw |
| Browser project persistence | Implemented | IndexedDB schema v1 with projects/files stores, save/list/load/delete operations; Studio saves original capture bytes with the manifest under a stable project ID, supports reopening (manifest + assets) and deleting saved projects |
| OPFS asset storage | Implemented | Content-hash-keyed asset storage in OPFS with write/read/delete/list operations, quota inspection, Studio UI integration with store/inspect buttons and storage status display |
| Image decode and metadata | Implemented | Safe JPEG/PNG/WebP decoding with format validation, raw EXIF/XMP preservation, normalized capture metadata (dimensions, timestamp, camera, lens, focal length, exposure, GPS, orientation) and provenance tracking |
| 3D viewer | Implemented | Three.js viewer adapter with byte-based mesh/point-cloud/splat loaders, content-based format detection, dedicated splat point-sprite renderer (documented approximation of 3DGS), pending-model queue drained on init; viewer UI in Studio with canvas, controls and status display |
| Mesh import/export | Implemented | `artifact_io`: OBJ (mixed face formats, negative indices, polygon fan triangulation) and STL (ASCII + binary) import; OBJ/binary-STL export; CLI `export-artifact`; 11 unit tests incl. round trips. GLB/glTF, OBJ/MTL materials planned |
| Point-cloud import/export | Implemented | `artifact_io`: PLY (ASCII + binary little-endian) and XYZ import; ASCII PLY export with colors/normals; CLI `export-artifact`. PCD, LAS/LAZ with geospatial validation planned |
| Gaussian-splat import/export | Implemented (ASCII PLY + .splat) | Header-driven PLY parser (property-name resolution, `f_dc_*`/RGB, sigmoid opacity, rotation, anisotropic scale) with validation (NaN/Inf checks, quaternion normalization, bounding box); `.splat` format parser (32-byte LE records: position, scale, sRGB color, alpha, quaternion rotation); binary PLY explicitly unsupported; SOG/SPZ/KSPLAT formats planned |
| Sparse SfM | Implemented (FAST-12 + ORB-style) | FAST-12 corner detection (threshold 20, radius 3 circle), ORB-style 128-bit binary descriptors (17×17 patch, pairwise intensity comparisons), Hamming distance matching with ratio test, Hartley-normalized 8-point RANSAC geometric verification (Sampson threshold, least-squares refinement), two-view relative pose (5-parameter polar translation, multi-start Levenberg–Marquardt on the Sampson cost), DLT triangulation with sign/depth verification, incremental registration with reprojection-error gating and rollback, and Gauss–Newton bundle adjustment (`sfm_geometry` module: axis-angle conversions, numerical Jacobian, PnP, bundle adjustment). End-to-end synthetic scene test: 3 cameras / 10 landmarks, all registered, single component. CLI `sfm` verified end-to-end over 3 synthetic images (3/3 registered). COLMAP/native/browser benchmark remain planned |
| Dense MVS | Implemented (simplified algorithms) | Luma-proxy depth estimation, confidence filtering, voxel-sampled fusion and local-plane normals; CLI `dense-reconstruction` verified end-to-end (416 points from 3 images). MVS/learning-based depth, proper voxel fusion and confidence-weighted normals remain planned |
| Mesh reconstruction | Implemented (genuine geometric pipeline) | PCA best-fit-plane projection + Bowyer-Watson Delaunay triangulation (`triangulation` module, corrected symmetric-3×3 eigen solver) with consistent orientation; method-specific filtering (ball-pivoting circumradius/normal agreement, alpha-shape circumradius, Poisson Laplacian smoothing); watertight/genus derived from the real edge graph (Euler characteristic, connected/boundary components). 152 core tests; CLI `mesh-generation` verified end-to-end over planar-grid, sphere and collinear fixtures with all three methods. True implicit-surface Poisson, hole repair and decimation remain planned |
| Single-image deterministic relief | Implemented (mask input + extrusion) | Bounded binary-mask extrusion to closed triangle mesh/OBJ via shared core, browser/WASM, CLI, loopback API and MCP; browser mask segmentation and production WebGL/WebGPU viewer remain planned; current preview is a bounded Canvas2D projection |
| Single-image AI inference | Contract types implemented | Model package manifest, runtime adapter interface, preprocessing contracts for TripoSR/TripoSG/TRELLIS.2; model package inspection implemented (manifest validation, SHA-256 file verification, strict mode, CLI `validate-model-package`); browser ONNX/WebGPU experiment and model validation planned |
| TRELLIS.2 1024-only strategy | Planned | No 512 selector; audit shared vs resolution-specific transformers; benchmark standalone-1024 vs 1024-cascade on quality/topology/memory/performance |
| GGUF quantization evaluation | Implemented (contract) | `QuantizationRecord` and `BackendValidation` types in `model_package`: quantization method, baseline reference, quality/performance/memory ratios, per-backend validation results (CUDA/Vulkan/WebGPU); `ModelPackageManifest::quantizations` field; 16 unit tests. Actual quantization evaluation and per-backend benchmarks remain planned |
| Component-aware model registry | Implemented (core + capacity) | `model_registry`: per-component register/load/release with device/system residency, memory budgets with `BudgetExceeded` enforcement, `release_all`, per-model listing, `MemoryReport` (device/system bytes, budgets, capacity, remaining, loaded count), `set_device_capacity`/`set_system_capacity` for runtime probes; 11 unit tests. Adapter integration (browser/native reporting real device memory) planned |
| Backend-neutral inference interface | Implemented (contract + pipeline) | `ExecutionLocation` (InBrowser/LocalNative/Remote), `InferenceProvider::location()` and `RuntimeAdapter::execution_location()` distinguish true in-browser WebGPU/WASM from local native and remote execution; `ExecutionPipeline` with adapter selection, provenance verification (remote consent enforcement) and `MemoryProbe` trait for runtime capacity reporting; `ModelExecutionRequest::consent_remote_execution` field; 5 unit tests. Concrete adapter execution remains planned |
| Reproducible benchmark + documentation | Implemented (core + .splat) | CLI `bench`: deterministic timing benchmarks (relief extrusion, GLB/PLY/splat parse, .splat binary parse, model package validation) over checked-in fixtures and synthetic data, versioned JSON report; `docs/development/BENCHMARKS.md`; CLI doc refreshed. Inference/browser benchmarks remain planned |
| Gaussian-splat optimization/training | Planned | Native/remote first; browser training separately researched |
| Geospatial contracts | Implemented | CRS, vertical datum, GCP, flight path, georeferencing transform and accuracy types with validation; transform application (identity, affine 3×4, Helmert 7-parameter), residual computation and detailed residual reports; point-cloud transform workflow (`transform_point_cloud`, `compute_gcp_residuals` over `GcpObservation` pairs); GCP adjustment (`fit_affine_transform`, `fit_helmert_transform`, `fit_transform_parameters`) with 21 unit tests |
| CLI reconstruction commands | Implemented | capture-qa, sfm, dense-reconstruction, mesh-generation, validate-splat, validate-crs commands wired to real core pipelines (image loading, feature extraction/matching, depth estimation, mesh generation, splat PLY parsing, CRS validation) |
| API job queue and workers | Implemented (loopback starter) | Core `jobs` module: disk-first JSON job store with atomic writes, claim/complete/fail lifecycle, restart recovery (running → failed), stage-boundary cancellation; server endpoints submit/status/list/cancel/artifact with a 50 ms in-process worker; terminal-job retention (`prune_terminal` + `RetentionPolicy`, `IMG2MESH_JOB_RETENTION_MS`/`IMG2MESH_JOB_RETENTION_MAX`, pruned on startup and every 60 s); dedicated worker process (`img2mesh worker`) with `IMG2MESH_API_NO_WORKER=1` to run the API without an in-process worker; 12 core unit tests plus live HTTP e2e (retention pruning and cross-process worker). Mid-execution checkpoints planned |
| MCP job tools | Implemented | `submit_job`, `job_status`, `list_jobs`, `cancel_job`, `job_artifact` over the shared `IMG2MESH_JOBS_DIR` store; verified cross-process (MCP submit → server worker completes → MCP artifact retrieval) |
| MCP project tools | Implemented | `inspect_project` (manifest validation + project/capture/artifact summary JSON) and `export_project` (bounded ZIP of manifest + referenced capture/artifact files); sandboxed by explicit `IMG2MESH_PROJECT_ROOT`, canonical path checks rejecting escapes, 10 MiB manifest cap, 4096-file / 512 MiB export bounds; verified by live stdio e2e (inspect summary, archive round-trip through core reader, escape + missing-root rejection) |
| Wiki publication | Pending | Source pages under `docs/wiki/`; external Wiki pages still require synchronization |
| CI | Validated | Rust fmt/tests/clippy/native + WASM compile workflow passed on `main` (run 52598856615, 2026-12-29); Documentation CI and GitHub Pages deployment also passed |
| GitHub Pages | Deployed | Pages deployment workflow passed on `main` (run 52598856499, 2026-12-29) |
| Benchmark fixtures | Documented | Fixture categories for reconstruction, single-image-to-3D, Gaussian splat and geospatial validation |
| License audit | Documented | Dependency license tracking, model package verification, compliance checklist |
| Release packaging | Documented | Build process, packaging steps, release checklist, distribution guidelines |

## Next milestone

Phase 1 browser slice is complete: projects persist and reopen with original capture bytes, image decode and metadata retention work, and the viewer renders GLB mesh, PLY point cloud and Gaussian-splat fixtures through byte-based loaders with a dedicated splat renderer. The model-packaging architecture phase is complete: model package manifest with checksum verification and license metadata, component-aware model registry with memory budgets, backend-neutral execution location, and a reproducible core benchmark harness. The API job queue slice is complete: durable jobs with progress, stage-boundary cancellation, restart recovery and artifact retrieval over HTTP, verified by unit tests and a live end-to-end run. Full CI (Rust/WASM, Documentation, GitHub Pages) passed on `main`. MCP job tools and dedicated worker dispatch (plus terminal-job retention) are complete. Next: image-to-3D inference evaluation.


### Latest validation

Working tree (header-driven splat PLY parser, byte-based viewer loaders, dedicated splat renderer, real-byte project save/reopen/delete, pending-model queue, cooperative reconstruction cancellation) passed local validation: `cargo fmt --all -- --check` (clean), `cargo test -p img2mesh-core -p img2mesh-cli -p img2mesh-server -p img2mesh-mcp` (77 tests, 0 failures), `cargo clippy` on the same crates `--all-targets -- -D warnings` (clean), `cargo check -p img2mesh-web --target wasm32-unknown-unknown` (compiles; remaining warnings are dead-code notices for viewer methods not yet wired into the UI), and `cargo build -p img2mesh-cli -p img2mesh-server -p img2mesh-mcp` (native binaries built). Splat parser tests cover header-driven property resolution, column reordering, `f_dc_*` vs RGB color, sigmoid opacity, quaternion/scale parsing, NaN/Inf rejection and binary-PLY rejection.

Model package inspection (manifest validation, SHA-256 verification, strict mode) passed local validation: 89 core tests (0 failures), clippy clean on core/cli/server/mcp, `cargo check -p img2mesh-web --target wasm32-unknown-unknown` compiles. CLI `validate-model-package` verified end-to-end: valid package passes, tampered file rejected with size/hash mismatch, traversal path rejected, strict mode rejects undeclared files.

Component-aware model registry passed local validation: 100 core tests (0 failures, 11 registry tests), clippy clean on core/cli/server/mcp `--all-targets -- -D warnings`, `cargo fmt --all -- --check` clean, wasm check compiles. Registry tests cover register/load/release, duplicate/unknown/double-load rejection, device and system budget enforcement, `release_all`, per-model listing and memory-report remaining capacity.

Backend-neutral execution location passed local validation: 103 core tests (0 failures), clippy clean, fmt clean, wasm check compiles. Tests cover provider→location mapping for all six providers, `ExecutionLocation` serialization and adapter `execution_location()` defaults.

Georeferencing workflow passed local validation: 124 workspace tests (0 failures; 14 geospatial tests including `transform_point_cloud` identity/affine/Helmert, normal rotation, residual report and GCP residuals), `cargo fmt --all` clean, clippy clean on core/cli/server/mcp `--all-targets -- -D warnings` (after fixing a pre-existing `needless_question_mark` failure in the server artifact endpoint under clippy 1.100.0), wasm check compiles. CLI `georeference` verified end-to-end: XYZ input + affine transform + GCP observations printed RMS 0.3536/mean 0.2500/max 0.5000 and wrote PLY/XYZ/JSON outputs with the target coordinate frame; invalid transform JSON, missing input and unsupported output extension each produce a clear error.

GCP adjustment passed local validation: 131 workspace tests (0 failures; 21 geospatial tests including affine recovery of a known 3×4 matrix, Helmert recovery of known 7 parameters, minimum-pair and mismatched-count rejection, dispatch errors for identity/PROJ/empty sets and a fit→apply round trip), `cargo fmt --all` clean, clippy clean on core/cli. CLI `fit-transform` verified end-to-end: affine and Helmert fits over 5 exact GCPs produced zero-residual transforms, the fitted affine round-tripped through `georeference` into a PLY, and unsupported types (`proj`) plus missing GCP files produce clear errors.

MCP project tools passed local validation: 131 workspace tests (0 failures), `cargo fmt --all -- --check` clean, clippy clean on core/cli/server/mcp `--all-targets -- -D warnings`, wasm check compiles. Live stdio e2e verified `inspect_project` (manifest validation plus project/capture/artifact summary), `export_project` (bounded ZIP round-tripped through the core archive reader), path-escape rejection and missing-`IMG2MESH_PROJECT_ROOT` rejection.

Job retention and dedicated worker passed local validation: 134 core tests (0 failures; 12 jobs tests including `prune_removes_oldest_terminal_jobs_beyond_max_keep`, `prune_removes_aged_terminal_jobs_and_their_artifacts` and `prune_never_touches_queued_or_running_jobs`), `cargo fmt --all -- --check` clean, clippy clean on core/cli/server/mcp `--all-targets -- -D warnings`, wasm check compiles. Live HTTP e2e verified retention pruning (`IMG2MESH_JOB_RETENTION_MAX=0` removed a completed job and its artifact, emptying the store) and the cross-process dedicated worker (`IMG2MESH_API_NO_WORKER=1` API queued a relief job; `img2mesh worker` completed it and served the OBJ artifact).

Reconstruction pipeline passed end-to-end validation over 3 synthetic 64×64 images: `capture-qa` analyzed 3 images, `sf-m` registered 3/3 cameras with 3 sparse landmarks, `dense-reconstruction` fused 416 points, `mesh-generation` produced 414 triangles (poisson) and `export-artifact` round-tripped the OBJ. The pipeline algorithms remain simplified (grid keypoints, luma-proxy depth, fan/neighborhood triangulation); production descriptors, bundle adjustment, MVS depth and proper surface reconstruction are recorded as planned gaps.

Mesh generation rewrite passed local validation: 152 core tests (0 failures; triangulation tests cover grid Delaunay, cube topology, degenerate/collinear rejection and the corrected eigen solver), `cargo fmt --all -- --check` clean, clippy clean on core/cli/server/mcp `--all-targets -- -D warnings` (after fixing a `ptr_arg` lint in `orient_triangles`), wasm check compiles. CLI `mesh-generation` verified end-to-end over three fixtures with all three methods: planar 8×8 grid (64 vertices, 98 triangles, 28 boundary edges, no non-manifold edges), 200-point sphere (poisson 365 / ball-pivoting 280 / alpha-shapes 358 triangles, all manifold), and a collinear cloud rejected with a clear error.


## Deterministic relief implementation

A pure-Rust binary-mask extrusion operation is now implemented with manifold-edge fixtures for a single pixel and adjacent pixels, input-bound validation and OBJ serialization. The browser Studio accepts mask JSON, creates an OBJ Blob locally and exposes a download link. It is deliberately described as 2.5D derived geometry, not full single-image reconstruction. Browser-side mask creation and actual viewer preview are still outstanding.


### Browser relief preview

The deterministic relief tool displays a bounded Canvas2D projected mesh preview with yaw control (up to 12,000 sampled triangles) and a full OBJ download. This is not the production 3D viewer or a replacement for mesh/cloud/splat render adapters.


## In-app documentation reader

The CSR Docs screen now embeds 12 checked-in source documents at build time and renders Markdown locally, including tables, task lists and code blocks. Raw HTML Markdown events are treated as text before insertion. This makes the core product/architecture guides available without network access; the complete engineering documentation and Wiki source tree remain in the repository.

### Reconstruction pipeline
The reconstruction pipeline contract types are defined in the core crate with typed boundaries for capture QA, feature extraction, SfM, dense reconstruction, point cloud processing and mesh generation. Implementation modules include:
- **Capture QA:** duplicate detection, blur detection, exposure analysis, camera grouping, overlap estimation and GPS validity checks.
- **Sparse SfM:** feature extraction (Harris corners), feature matching, geometric verification, camera pose estimation and sparse landmark triangulation.
- **Dense reconstruction:** per-image depth estimation, depth filtering, point cloud fusion and normal estimation.
- **Mesh generation:** Poisson, ball pivoting and alpha shapes surface reconstruction methods with quality metrics.

The Studio UI now includes a Reconstruction tab with controls to run the full pipeline or individual stages (capture QA, SfM). Results are displayed with status updates and summary statistics. All processing runs locally in the browser using WASM.
