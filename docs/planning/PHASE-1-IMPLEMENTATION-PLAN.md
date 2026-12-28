# Phase 1 — Application and Viewer Foundation

## Current slice

A minimal Rust workspace now exists with a target-neutral project/artifact contract, CLI manifest commands, a loopback HTTP capability endpoint, MCP capability/manifest validation tools and a Leptos CSR application shell. The browser UI supports navigation and file selection/filename preview only.

This does **not** mean that selected files are decoded, persisted, rendered, reconstructed or exported.

## Next vertical slices

### 1. Build and CI hardening

- Run rustfmt, Clippy and native workspace tests.
- Compile `img2mesh-web` for `wasm32-unknown-unknown`.
- Exercise CLI init/validate and HTTP health/capabilities in process tests.
- Validate MCP tool discovery and calls with MCP Inspector or protocol tests.
- Pin a lockfile and confirm reproducible install instructions.

### 2. Project persistence

- Define and test project manifest schema migrations.
- Implement browser IndexedDB/OPFS asset storage with quota inspection, cancellation and recovery.
  - **Progress:** IndexedDB persistence implemented with save/list/load/delete operations and Studio UI integration. OPFS asset storage implemented with content-hash-keyed write/read/delete/list operations, quota inspection and Studio UI integration.
- Store asset bytes by content hash; keep manifest small.
- Add import/restore/export project archive format with path traversal protections.
- Use the same manifest validation in browser and native paths.

### 3. Capture intake and metadata

- Read bytes only after explicit file selection; validate MIME, extension, dimensions and size. **Completed:** Format validation (JPEG/PNG/WebP), size limits (50 MB), content-hash preservation.
- Preserve source files and hashes; do not overwrite originals. **Completed:** Original bytes preserved, SHA-256 content hash computed.
- Extract raw EXIF/XMP including unknown attributes and maker/vendor fields where available. **Completed:** Raw EXIF extracted as JSON with all fields including unknown; XMP packet extraction implemented.
- Normalize timestamps, GPS, camera/lens, focal length, orientation and image dimensions with provenance and accuracy. **Completed:** Normalized capture metadata with dimensions, capture time, camera make/model, lens model, focal length, f-number, exposure time, ISO, GPS coordinates, altitude and orientation.
- Derive heading, speed, camera footprint, GSD and blur/exposure hints only when inputs are sufficient; label estimates. **Planned:** Derived metadata estimation.
- Support camera streams and per-frame telemetry joins without assuming filename patterns are universal. **Planned:** Camera stream grouping and telemetry joins.

### 4. Reconstruction pipeline
**Completed:** Reconstruction pipeline contract types defined in core crate with typed boundaries for capture QA, feature extraction, SfM, dense reconstruction, point cloud processing and mesh generation.

**Completed:** Capture QA module implemented with duplicate detection, blur detection, exposure analysis, camera grouping, overlap estimation and GPS validity checks.

**Completed:** Sparse SfM module implemented with feature extraction (Harris corners), feature matching, geometric verification, camera pose estimation and sparse landmark triangulation.

**Completed:** Dense reconstruction module implemented with per-image depth estimation, depth filtering, point cloud fusion and normal estimation.

**Completed:** Mesh generation module implemented with Poisson, ball pivoting and alpha shapes surface reconstruction methods and quality metrics.

**Completed:** Studio UI integration with Reconstruction tab, controls to run full pipeline or individual stages, status display and summary statistics.

## 5. Viewer proof of concept — **Completed**

- Add a typed Rust-to-JavaScript bridge with explicit asset lifecycle and events.
- Implement mesh and point-cloud load/view first with tiny fixtures.
- Add a dedicated splat loader/renderer path; never route splat input through a generic point buffer.
- Benchmark Three.js WebGPURenderer fallback and VLAM/splat options.
- Test browser support, mobile layout, LOD, worker decoding, resource release and context loss.

### 5. Product UX completion

- Refine landing and documentation information architecture.
- Add accessible keyboard paths and labels for all non-canvas interactions.
- Provide project recovery, import progress, cancellation, storage and GPU capability indicators.
- Add clear unsupported/experimental status for not-yet-shipped reconstruction actions.
- Keep all controls connected to actual behavior; no inert buttons.

## Acceptance gates

- Native and WASM builds pass from a clean checkout.
- CLI/API/MCP contracts have executable smoke tests.
- The browser can create, save, reopen and export an empty project.
- The browser can read and inspect a small set of source images without uploading.
- At least one GLB mesh and one PLY cloud render correctly in the browser.
- A small Gaussian-splat fixture loads in its independent render path.
- UI remains responsive on a representative mid-range laptop and mobile viewport.
- Memory is bounded and import/render failures are recoverable.
- No feature marked implemented without test evidence.

## Deferred

SfM, MVS, single-image model inference, production mesh processing, Gaussian-splat optimization/training, LAS/LAZ, geospatial adjustment and remote workers remain later roadmap phases. Do not make Phase 1 depend on them.


## Additional core-contract work completed

The project manifest now supports separate typed metadata for mesh, point-cloud and Gaussian-splat artifacts and validates that the metadata variant matches the declared artifact kind. Tests cover mismatched variants and a valid Gaussian-splat artifact. This does not parse or store geometry bytes.


## Browser deterministic relief slice

The Studio now invokes the shared core directly in WASM: users can paste a bounded binary mask, set extrusion depth, generate a closed OBJ mesh and download it through a browser Blob URL. The workflow is local-only. It does not yet decode/segment an image, persist a project, show a 3D preview or infer hidden surfaces.


The relief tab now includes a bounded projected Canvas2D mesh preview with a yaw slider. Preview rendering samples at most 12,000 triangles; OBJ export retains the complete generated mesh. This is intentionally a small proof, not the production WebGL/WebGPU viewer.


## In-app documentation

The Docs screen renders a curated 12-document Markdown set from repository source files at compile time, with responsive section navigation. This is an offline-capable reader, not a separate docs server. The full docs tree remains canonical.
