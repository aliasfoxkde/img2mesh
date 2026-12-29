# Changelog

This project has not shipped an application release.

## Unreleased — Foundation

- Establish product definition, requirements, architecture and delivery model.
- Define meshes, point clouds and Gaussian splats as first-class outputs.
- Define deterministic 2.5D and AI-assisted single-image-to-3D paths.
- Define optional drone/telemetry/geospatial support.
- Add research, roadmap, quality strategy, Wiki sources and repository governance.
- Implement IndexedDB project persistence with save/list/load/delete operations and Studio UI integration.
- Add single-image AI contract types: model package manifest, runtime adapter interface (WebGPU/CUDA/remote), preprocessing contracts for TripoSR/TripoSG/TRELLIS.2.
- Add Gaussian splat contract types with PLY parser and validation (NaN/Inf checks, quaternion normalization, bounding box).
- Add geospatial contract types: CRS, vertical datum, GCP, flight path, georeferencing transform and accuracy records with validation.
- Expand CLI with real reconstruction commands: capture-qa, sfm, dense-reconstruction, mesh-generation, validate-splat, validate-crs.
- Expand HTTP API with splat PLY validation and CRS validation endpoints.
- Expand MCP with CRS validation tool.
- Add benchmark fixtures documentation, license audit and release packaging guides.
- Add mesh and point-cloud interchange adapters (`artifact_io`): OBJ/STL import and export, PLY/XYZ point-cloud import and export, CLI `export-artifact` command.
- Add minimal GLB (glTF binary) parser with POSITION/NORMAL/TEXCOORD_0 attributes and indices (BYTE/UNSIGNED_BYTE/SHORT/UNSIGNED_SHORT/UNSIGNED_INT/FLOAT component types).
- Add checked-in fixtures: tetrahedron GLB mesh, 5×5 colored PLY point cloud, 8-splat cluster PLY.
- Wire browser viewer: fixture loading buttons (GLB mesh, PLY cloud, splat PLY), reconstruction-to-viewer loading, settings controls (background color, grid, axes) with apply button.
- Record amended handoff phases in roadmap and tracker: TRELLIS.2 1024-only strategy, GGUF quantization evaluation, component-aware model registry, backend-neutral inference interface, reproducible benchmark + documentation.
- Add license attribution requirements to AI-MODEL-RUNTIME architecture: per-asset license records, redistribution terms, commercial use statements, quantization derivative works.
- Rewrite the Gaussian splat PLY parser to be header-driven: vertex properties resolve by name (column order independent), `f_dc_*`/RGB color, sigmoid opacity, rotation quaternion and anisotropic scale are parsed; binary PLY returns an explicit unsupported error.
- Add byte-based viewer loaders (`load_mesh_bytes`, `load_point_cloud_bytes`, `load_splat_bytes`) with content-based format detection; fixtures and model imports now load real bytes instead of lossy string conversion.
- Add a dedicated Gaussian splat renderer: per-splat size (anisotropic scale), opacity and color vertex attributes with a soft Gaussian-falloff point-sprite shader. Documented as a point-sprite approximation of 3DGS (no oriented-ellipse projection or depth sorting).
- Studio project actions now save original capture bytes with the manifest, reuse a stable project ID across saves, and support reopening and deleting saved projects (manifest plus OPFS assets).
- Add a durable job queue in `img2mesh-core` (`jobs` module): disk-first JSON store with atomic writes, claim/complete/fail lifecycle, restart recovery and stage-boundary cancellation; HTTP API endpoints submit/status/list/cancel/artifact with a single in-process worker; `IMG2MESH_JOBS_DIR` and `IMG2MESH_API_PORT` environment settings; core `validate_relief_inputs` extracted for submit-time validation.
- Add MCP job tools (`submit_job`, `job_status`, `list_jobs`, `cancel_job`, `job_artifact`) over the shared `IMG2MESH_JOBS_DIR` store; verified cross-process (MCP submit → server worker completes → MCP artifact retrieval).
- Add terminal-job retention to the job queue: `JobQueue::prune_terminal` with a `RetentionPolicy` (max age and max keep) removes completed/failed/cancelled records and their artifacts while never touching queued/running jobs; the HTTP API prunes on startup and every 60 s via `IMG2MESH_JOB_RETENTION_MS`/`IMG2MESH_JOB_RETENTION_MAX`. 3 unit tests.
- Add a dedicated job worker process: `img2mesh worker` CLI command claims and executes jobs from the shared store, and `IMG2MESH_API_NO_WORKER=1` runs the HTTP API without an in-process worker; verified cross-process (API queues → dedicated worker completes → artifact served).
- Implement georeferencing transform application (identity, affine 3×4 matrix, Helmert 7-parameter) and residual error computation in core with 5 unit tests.
- Model imports and fixtures load into the viewer immediately; assets imported before viewer initialization are queued and drained on init.
- Reconstruction pipeline gains cooperative cancellation between stages with a Cancel button; status regions use `aria-live="polite"`.
- Add model package inspection: `ModelPackageManifest::validate()` (schema version, required identifiers, traversal-safe paths, duplicate/zero-byte/unknown-role rejection, SHA-256 format, license records, attribution) and `verify_package_files()` (presence, byte length, SHA-256, strict-mode unexpected-file rejection); 12 unit tests.
- Add CLI `validate-model-package` command: validates a manifest JSON and verifies package directory files recursively with optional `--strict`.
- Add component-aware model registry (`model_registry`): per-component registration with on-demand load/release into device or system residency, configurable memory budgets with `BudgetExceeded` enforcement, `release_all`, per-model listing and a `MemoryReport` snapshot (device/system bytes, budgets, remaining capacity, loaded count). 11 unit tests.
- Add backend-neutral execution location: `ExecutionLocation` (InBrowser/LocalNative/Remote) with `InferenceProvider::location()` mapping and `RuntimeAdapter::execution_location()` default method, distinguishing true in-browser WebGPU/WASM from local native and remote execution. 3 unit tests.
- Add reproducible core benchmark harness: CLI `bench` command runs deterministic timing benchmarks (relief extrusion, GLB/PLY/splat parsing, model package validation) over checked-in fixtures and emits a versioned JSON report. Documented in `docs/development/BENCHMARKS.md`; CLI command list refreshed in `docs/development/CLI-API-MCP.md`.
- Wire the georeferencing workflow: `transform_point_cloud` transforms point-cloud positions with the full transform and rotates/renormalizes normals by the linear part; `ResidualReport` plus `compute_gcp_residuals` report per-point/RMS/mean/max residuals from typed `GcpObservation` pairs; CLI `georeference` command loads PLY/XYZ/JSON clouds, validates source/target CRS, applies the transform, optionally prints GCP residuals and writes PLY/XYZ/JSON output. 6 new core unit tests; live CLI run verified.
- Fix pre-existing `clippy::needless_question_mark` failure in the server job-artifact endpoint introduced by the newer local toolchain (clippy 1.100.0).
- Add GCP adjustment: `fit_affine_transform` (per-coordinate least squares with a partial-pivoting linear solver), `fit_helmert_transform` (Gauss-Newton with numerical Jacobian) and `fit_transform_parameters` dispatch over `GcpObservation` pairs; CLI `fit-transform` command emits a fitted `GeoreferencingTransform` JSON with residual RMS. 7 new core unit tests; live CLI runs verified.
- Add MCP project inspection and export tools: `inspect_project` (manifest validation plus project/capture/artifact summary JSON) and `export_project` (bounded ZIP archive of the manifest plus every referenced capture and artifact file). Sandboxed by an explicit `IMG2MESH_PROJECT_ROOT`, canonical path checks that reject escapes, a 10 MiB manifest cap and 4096-file / 512 MiB export bounds. Verified by a live stdio end-to-end run.
- Verify the reconstruction pipeline end to end over synthetic images: `capture-qa` (3 analyzed), `sf-m` (3/3 registered), `dense-reconstruction` (416 points), `mesh-generation` (414 triangles) and `export-artifact` round trip. Tracker rows for sparse SfM, dense MVS and mesh reconstruction corrected from "Planned" to "Implemented (simplified algorithms)" with the production-algorithm gaps recorded.
- Replace placeholder mesh generation with a genuine geometric pipeline: PCA best-fit-plane projection, Bowyer-Watson Delaunay triangulation (`triangulation` module with a corrected symmetric-3×3 eigen solver), consistent triangle orientation, and method-specific filtering (ball-pivoting circumradius/normal agreement, alpha-shape circumradius, Poisson Laplacian smoothing). Quality metrics now derive watertightness and genus from the real edge graph (Euler characteristic, connected and boundary components). 152 core tests pass; CLI `mesh-generation` verified end-to-end over planar-grid, sphere and collinear fixtures with all three methods.
