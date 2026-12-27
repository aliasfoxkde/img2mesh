# Implementation Roadmap

Outcome-based phases; PRs may split milestones into atomic changes. Every feature requires acceptance criteria and evidence.

## Phase 0 — Product and engineering foundation
**Status: documentation baseline drafted on foundation/project-blueprint.**
- Review/approve requirements and ADRs.
- Validate project/artifact schemas, coordinate conventions and workspace boundaries.
- Confirm minimum build toolchain and native/WASM dependency policy.
- Establish license inventory, benchmark fixtures, CI, security policies and Wiki sync.

Exit: reviewed requirements/ADRs, compilable minimal workspace, CI green, dependency/license plan.

## Phase 1 — CSR shell and viewer proof
- Minimal Rust workspace and Leptos CSR/Trunk app.
- Marketing landing page and full docs navigation.
- Responsive editor shell, reusable panels/dialogs/toasts/empty states.
- Prototype mesh, point-cloud, camera/frustum and Gaussian-splat viewer.
- Browser capability detector and browser-storage spike.

Exit: static CSR preview with licensed scenes, accessible responsive UI and no backend requirement.

## Phase 2 — Project and capture intake
- Versioned project manifest/migrations, asset store and processing history.
- Safe image/folder/ZIP/video-frame intake.
- EXIF/XMP/raw-field retention and metadata report.
- Telemetry joins, camera streams, CRS/accuracy model and flight-path view.
- Import/inspect PLY, GLB/glTF, OBJ, STL and Gaussian PLY.

Exit: create/save/reopen project and inspect imported 3D assets without reconstruction.

## Phase 3 — Browser sparse SfM
- Evaluate local features on native/WASM.
- Matching, geometric verification and camera calibration.
- Sparse solve, bundle adjustment and pose-prior experiments.
- Versioned object/scene fixtures and performance/quality reports.

Exit: reproducible bounded browser SfM envelope with error/memory limits.

## Phase 4 — Dense point cloud and mesh
- Evaluate MVS depth backend and fusion.
- Cloud cleanup, normals, downsampling, LOD and export.
- Compare Poisson/ball-pivoting/alpha-shape methods.
- Mesh cleanup, texture projection/baking, decimation and export.

Exit: validated dense point-cloud path and one mesh workflow for supported capture classes.

## Phase 5 — Single-image 3D
- Deterministic 2.5D extrusion/relief MVP.
- Native TripoSR output baseline and model preprocessing.
- Browser ONNX/WebGPU spike; compare INT8/FP16, quality, download and memory.
- Add capability gating, model cache, provenance and export.

Exit: deterministic mode works everywhere; AI mode validated on documented devices with clear limitations.

## Phase 6 — Gaussian splats
- Complete splat schema, import, viewer, editing and format fixtures.
- Gaussian PLY first; SOG/SPZ/glTF support when validated.
- Native/remote training initialized from SfM.
- Benchmark browser optimization separately.

Exit: interoperable splat import/view/export plus documented training backend.

## Phase 7 — Geospatial
- RTK/PPK pose-prior support and GCP workflow.
- CRS transforms and residual reporting.
- Georeferenced point-cloud/mesh exports.
- Optional ortho/DSM/DTM and GIS outputs.

Exit: geospatial workflow with independent checkpoints and accuracy assumptions.

## Phase 8 — CLI, API, MCP and AI
- CLI inspect/import/reconstruct/resume/validate/export.
- Optional Axum API and durable job queue/workers.
- MCP stdio with narrow tools and filesystem sandbox.
- Provider-neutral AI, consent, audit and provenance.
- Local/remote backend discovery and secure configuration.

Exit: contract-tested developer interfaces over shared use cases.

## Phase 9 — Production hardening
- Cross-platform builds, signing/checksums, SBOM and license audit.
- Browser/device compatibility and accessibility audit.
- Security/fuzz testing and large-data streaming.
- Benchmarks, memory/performance optimization and release rehearsal.
- Full docs, migrations, support matrix and known limitations.

Exit: repeatable release with validated outputs, recovery and published limitations.
