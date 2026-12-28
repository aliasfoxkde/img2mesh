# Agent Handoff — img2mesh Implementation

## Mission

Systematically build img2mesh as a free, open-source Rust toolkit with a Leptos CSR browser app, reusable native core, CLI, optional HTTP API/MCP, and three separate 3D output families: meshes, point clouds and Gaussian splats. Single-image generation must synthesize plausible hidden surfaces and explicitly record inferred geometry.

## Read first

1. [AGENTS.md](../../AGENTS.md)
2. [Product requirements](../product/REQUIREMENTS.md)
3. [UX/UI specification](../product/UX-UI-SPEC.md)
4. [Architecture overview](../architecture/OVERVIEW.md)
5. [Output representations](../architecture/OUTPUT-REPRESENTATIONS.md)
6. [Viewer integration](../architecture/VIEWER-INTEGRATION.md)
7. [AI model runtime](../architecture/AI-MODEL-RUNTIME.md)
8. [Single-image-to-3D](../architecture/SINGLE-IMAGE-TO-3D.md)
9. [Geospatial](../architecture/GEOREFERENCING.md)
10. [Lux3D technical review](../research/LUX3D-TECHNICAL-REVIEW.md)
11. [Drone metadata research](../research/RESEARCH-SUMMARY.md)
12. [Roadmap](ROADMAP.md), [tracker](IMPLEMENTATION-TRACKER.md), [quality gates](QUALITY-GATES.md)

## Current code baseline

The foundation branch has a minimal workspace with:
- `img2mesh-core`: versioned project manifest, artifact/capture records, coordinate frame, output kinds, validation.
- `img2mesh-cli`: capabilities, project init and manifest validation.
- `img2mesh-server`: loopback health and capability endpoints.
- `img2mesh-mcp`: capability and manifest-validation tools over stdio.
- `img2mesh-web`: Leptos CSR landing/docs/studio shell, browser file-selection preview, IndexedDB persistence with save/list/load/delete operations and Studio UI integration, and OPFS asset storage with content-hash-keyed write/read/delete/list operations, quota inspection and Studio UI integration.

Do not mistake filename previews or capability declarations for decoding, storage, rendering or reconstruction. The persistence and asset storage modules are implemented with UI integration.

## Execute Phase 1 in order

1. Validate Rust formatting, native tests, Clippy and WASM compile; fix CI failures first.
2. Add/commit Cargo.lock and reproducible toolchain/build documentation.
3. Implement project migration, IndexedDB/OPFS asset storage and safe project archive import/export.
4. Implement image byte intake, decoding, raw EXIF/XMP retention and normalized/derived capture metadata.
5. Build typed Leptos-to-viewer adapter; test mesh and point-cloud display, then add an independent Gaussian-splat renderer/loader.
6. Complete responsive UX, accessibility, import progress/cancel, recovery and capability/error states.
7. Update tests, fixtures, benchmark results, docs/Wiki sources and tracker in the same PR.

## Non-negotiables

- Meshes, point clouds and Gaussian splats are separate typed artifacts.
- Single-image outputs include plausible unseen geometry and are labelled inferred, not measured.
- Original images and raw EXIF/XMP are preserved; unknown metadata is not discarded.
- GPS/IMU/RTK/PPK/GCP have source, accuracy and datum. Pose priors are not automatically ground truth.
- Browser CSR on GitHub Pages stays useful without WebGPU or SharedArrayBuffer.
- Heavy MVS, large AI models and splat training may use optional native/remote compute.
- No silent uploads; credentials never enter CSR bundles.
- Model packages are versioned, checksum-verified and carry per-asset license metadata.
- Quantization and alternate GPU backends require per-model parity and performance evidence.
- Do not claim algorithms, renderers, exports or deployments are complete without tests.
- Avoid placeholder crates and inert UI controls; deliver small tested vertical slices.

## Delivery report

For each atomic PR, include changed paths, requirement IDs, tests and benchmarks, browser/device coverage, license review, known limitations and the next phase. Keep the implementation tracker current.
