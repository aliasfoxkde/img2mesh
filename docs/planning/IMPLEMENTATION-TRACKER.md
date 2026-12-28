# Implementation Tracker

Last updated: 2026-12-28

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
| CLI | Starter implementation | `capabilities`, `init`, `validate`, deterministic `relief` OBJ generation; smoke-test automation pending |
| HTTP API | Starter implementation | Loopback health/capability and deterministic `POST /api/v1/relief` endpoint |
| MCP | Starter implementation | `capabilities`, `validate_project_manifest`, `extrude_mask` stdio tools |
| Leptos CSR UI | Starter implementation | Landing, 12-page offline-capable Markdown docs reader, Studio shell, local file-selection preview, and WASM relief-to-OBJ with bounded Canvas2D preview/yaw |
| Browser project persistence | Implemented | IndexedDB schema v1 with projects/files stores, save/list/load/delete operations, Studio UI integration with save/load buttons and project status display |
| OPFS asset storage | Implemented | Content-hash-keyed asset storage in OPFS with write/read/delete/list operations, quota inspection, Studio UI integration with store/inspect buttons and storage status display |
| Image decode and metadata | Implemented | Safe JPEG/PNG/WebP decoding with format validation, raw EXIF/XMP preservation, normalized capture metadata (dimensions, timestamp, camera, lens, focal length, exposure, GPS, orientation) and provenance tracking |
| 3D viewer | Implemented | Three.js viewer adapter with mesh and point cloud loading; viewer UI in Studio with canvas, controls and status display |
| Mesh import/export | Planned | GLB/glTF, OBJ/MTL, PLY, STL fixtures and adapters |
| Point-cloud import/export | Planned | PLY/XYZ/PCD; LAS/LAZ with geospatial validation later |
| Gaussian-splat import/export | Planned | Gaussian PLY, SOG, SPZ, SPLAT/KSPLAT and glTF evaluation |
| Sparse SfM | Planned | Benchmark COLMAP/native/browser options and small browser fixture |
| Dense MVS | Planned | Depth estimation, filtering, fusion and point cloud |
| Mesh reconstruction | Planned | Poisson/ball pivoting/alpha-shape comparison and cleanup |
| Single-image deterministic relief | Implemented (mask input + extrusion) | Bounded binary-mask extrusion to closed triangle mesh/OBJ via shared core, browser/WASM, CLI, loopback API and MCP; browser mask segmentation and production WebGL/WebGPU viewer remain planned; current preview is a bounded Canvas2D projection |
| Single-image AI inference | Research | TripoSR ONNX/WebGPU first browser spike; TripoSG/TRELLIS.2 local/remote comparisons |
| Gaussian-splat optimization/training | Planned | Native/remote first; browser training separately researched |
| API job queue and workers | Planned | Durable jobs, progress, cancellation and artifact retrieval |
| Wiki publication | Pending | Source pages under `docs/wiki/`; external Wiki pages still require synchronization |
| CI | Added, pending run | Rust fmt/tests/clippy/native + WASM compile workflow |
| GitHub Pages | Workflow added or planned | Repository Pages setting must be switched to GitHub Actions; deployment not yet claimed |
| Release packaging | Planned | Platform matrix, lockfile, SBOM, checksums, license audit and reproducible builds |

## Next milestone

Complete Phase 1: make CI green, persist/reopen a project, decode and retain selected image assets, implement a typed browser viewer bridge, then render one GLB mesh, one PLY point cloud and one Gaussian-splat fixture through independent adapters.


### Latest validation

Commit `8d59682` (IndexedDB project persistence) passed local validation: `cargo fmt --all`, `cargo test -p img2mesh-core` (19 tests), `cargo clippy -p img2mesh-core --all-targets -- -D warnings`, native binary builds for core/cli/server/mcp, and `cargo check -p img2mesh-web --target wasm32-unknown-unknown`. Workspace-wide validation requires the managed host queue.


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
