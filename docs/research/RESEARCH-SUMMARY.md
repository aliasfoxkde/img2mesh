# Research Summary

**Baseline:** 2026-12-27. Re-check model versions, repository activity, specifications, browser support and licenses before adopting dependencies or weights.

## Conclusions

### Rust/CSR is the product foundation, not a promise that all reconstruction runs in the browser

Leptos CSR + Trunk supports a static WASM application suited to GitHub Pages. Use workers, bounded memory and incremental assets. WebGPU is optional and browser-specific; SharedArrayBuffer-backed threaded WASM requires cross-origin isolation. GitHub Pages cannot be assumed to provide COOP/COEP headers. Cloudflare Pages can optionally supply the relevant headers, but only where every loaded resource is compatible.

### SfM and MVS are separate mature problems

COLMAP is a strong native reference for feature extraction/matching, geometric verification, camera calibration, bundle adjustment, depth maps, fusion and formats. It is mature native C++, not a direct browser/WASM drop-in. OpenMVG/OpenMVS and AliceVision/Meshroom provide modular workflow and reconstruction references. A feature detector alone is not a complete SfM system.

### Three output types require three models and viewers

Point clouds store spatial samples and attributes; meshes encode explicit surface topology; Gaussian splats encode anisotropic, view-dependent radiance. Share cameras, transforms, metadata and provenance, not their representation schemas or rendering path.

### Gaussian viewing and training are different scopes

Browser splat viewing/editing is feasible through dedicated WebGPU/WebGL renderer stacks. Three.js documents its new GaussianSplat path through WebGPURenderer, with distinct compatibility considerations from legacy WebGLRenderer. VLAM is an active candidate with workers and broader splat format loaders. Benchmark it against SuperSplat/PlayCanvas and direct Three.js before adoption. Browser rendering does not imply browser training/optimization viability; begin training with native/remote GPU paths.

### Single-image-to-3D must infer unseen surfaces

One photograph cannot uniquely determine occluded geometry. A generative model uses learned 3D priors to synthesize a plausible back, sides, top and bottom. TripoSR is a useful first browser experiment because the upstream code/model is MIT-licensed and a community ONNX/WebGPU conversion has been reported. Its INT8 model is roughly 485 MB plus a small decoder in that community conversion: optional and lazily downloaded, not tiny and not a default-bundle asset. Verify exact preprocessing, output quality, graph/operator support, browser memory and provenance before integration.

TripoSG is a higher-capability single-image comparison; TRELLIS.2 is an advanced native/remote benchmark. Neither should be represented as a small universal browser model. Model code, weights and auxiliary assets can have distinct licenses.

### Lux3D informs a model-independent Rust inference runtime

The source-level review of [FerrisMind/Lux3D](https://github.com/FerrisMind/Lux3D) highlights:
- model-family contracts separating raw/preprocessed inputs, tensor expectations, scene codes and geometry/export settings;
- canonical, versioned weight packages with resolved config, manifest and checksums;
- explicit quantization/precision paths and model-specific parity tests;
- backend-specific measured performance and memory behavior;
- separate geometry, export, benchmark, real-weight smoke and end-to-end test layers;
- per-family licensing that must be reviewed separately from the toolkit license.

Lux3D is CUDA-first and not a direct WASM photogrammetry engine. Its model runtime does not remove the need for a separate Gaussian-splat subsystem. See [Lux3D technical review](LUX3D-TECHNICAL-REVIEW.md).

### Drone metadata improves initialization, not truth

The owner's Drone-Flight-Data-Processing reference demonstrates lossless EXIF/XMP retention, frame-level GPS/time/attitude/focal length/camera identity, camera stream grouping, QA and geospatial artifacts. img2mesh should generalize these patterns with field source, accuracy, CRS and vertical datum. GPS/IMU are pose priors, not optimized camera poses or survey control. Consumer GPS is not survey-grade.

Useful derived values include approximate heading/speed, camera footprint, GSD, spatial/temporal neighbors and image quality estimates; only compute them when inputs and uncertainty are known.

### A staged hybrid is more credible than browser parity claims

Build the app shell, project model, viewer, capture intake and format adapters first. Prove small browser SfM on fixtures. Evaluate COLMAP/native adapters for mature reconstruction rather than implementing a full photogrammetry stack before the first working project. MVS and splat training may remain optional local/remote jobs.

## Reference repository review

- [img2svg](https://github.com/aliasfoxkde/img2svg): Rust workspace, Leptos CSR, shared core, CLI/API/MCP, Trunk and Pages build are a relevant owner-project precedent.
- [Drone-Flight-Data-Processing](https://github.com/aliasfoxkde/Drone-Flight-Data-Processing): metadata, telemetry, camera streams, QA and geospatial patterns. No source code, credentials or private data copied.
- [Lux3D](https://github.com/FerrisMind/Lux3D): typed model contracts, canonical model package, quantization parity, GPU capability/performance and model license patterns. No source code or model weights copied.
- [COLMAP](https://colmap.github.io/): mature native SfM/MVS reference.
- [Three.js GaussianSplat](https://threejs.org/docs/pages/GaussianSplat.html), [VLAM](https://github.com/Voluma-ai/vlam), [SuperSplat](https://github.com/playcanvas/super-splat): candidate splat rendering/tooling stack.

## Product implications

Import/view existing assets before promising full reconstruction. A point-cloud-only result is valid. Meshing, texturing and topology repair are explicit stages. Splat training is separate from viewing. Single-image generation is explicitly inferred. Drone views expose metadata provenance and accuracy. AI assists but does not silently fabricate measurement data.
