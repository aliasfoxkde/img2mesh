# Research Summary

Research baseline: 2026-12-27. Re-check upstream versions, specifications, browser support and licenses before implementation.

## Conclusions

### SfM and MVS are separate mature problems

COLMAP is a strong reference for feature extraction/matching, geometric verification, incremental mapping, camera calibration, bundle adjustment, depth maps, fusion and data formats. It is mature native C++, not a direct browser/WASM drop-in. Meshroom/AliceVision and OpenMVG/OpenMVS provide pipeline-graph and modular sparse/dense references.

### Browser should be workspace first, compute where proven

Leptos CSR + Trunk matches the Rust/WASM goal. Browser processing should use workers, bounded memory and incremental artifacts. WebGPU is not universal; SharedArrayBuffer requires a secure cross-origin-isolated document. WebGL2 is the practical viewer fallback. GitHub Pages cannot be assumed to provide COOP/COEP, so the static baseline must run without threads/WebGPU.

### Three output types require three models

Point clouds store samples and attributes; meshes encode topology/surfaces; Gaussian splats encode anisotropic volumetric/view-dependent appearance. Share cameras, images, transforms and provenance, not their representation schemas.

### Gaussian viewing and training are different scopes

Browser splat viewing/editing is achievable; training/optimization is a harder GPU workload. Prioritize import/view/edit/export, then native/remote training initialized from calibrated cameras/sparse points. Evaluate Gaussian PLY, SOG, SPZ and glTF KHR_gaussian_splatting with compatibility fixtures.

### Single-image completion is learned inference

One image does not contain enough information to determine hidden surfaces. A model completes the back/sides/top/bottom using priors learned from 3D training data. TripoSR is a promising first experiment because the official repo/model state MIT and a community browser ONNX/WebGPU conversion exists. Its reported INT8 triplane file is about 485 MB plus a small decoder: feasible as an optional cached model, not "tiny" and not part of initial app bundle. Verify output quality, preprocessing, operator support, browser memory and license before integrating.

Stable Fast 3D is a quality comparison, but its Community License has conditions tied to USD 1M annual revenue. TRELLIS.2 is an MIT high-end native/remote candidate; its upstream guide specifies a 4B-parameter model and NVIDIA GPU with at least 24 GB VRAM. Neither is a default small browser model.

### Drone metadata improves initialization, not truth

The private Drone-Flight-Data-Processing reference demonstrates EXIF/XMP raw retention, normalized GPS/altitude/orientation/focal fields, frame telemetry, camera stream separation, QA and geospatial output validation. img2mesh should generalize these with source/accuracy/datum conventions. GPS/IMU are pose priors, not solved camera poses. Consumer GPS does not provide survey-grade accuracy.

### Staged hybrid is more credible than browser parity claims

Build CSR shell, project model, viewer, import/export and metadata QA. Prove small browser SfM on fixtures. Evaluate COLMAP/native adapters for mature reconstruction rather than implementing the whole pipeline before a working baseline. MVS and splat training can use optional local/remote backends.

## Reference repository review

The owner's private Drone-Flight-Data-Processing repository was inspected for design concepts:
- EXIF/XMP normalization and raw-tag retention.
- Flight/frame telemetry with GPS, altitude, heading, speed, IMU, focal length and camera serial.
- Time normalization and multi-camera stream separation.
- Capture QA and resource-aware quality presets.
- Native SfM experimentation; treat it as exploratory, not proven equivalent to mature COLMAP.
- CRS/geotransform, GeoTIFF coverage/validation and tiled-output durability.

No code, credentials, private datasets or Flyscan-specific integrations are copied. See docs/architecture/GEOREFERENCING.md.

## Product implications

Import/view existing geometry before full reconstruction. A point-cloud-only result is valid. Texturing and topology repair are explicit stages. Splat training is separate from viewing. Image-to-3D is explicitly inferred. Drone views expose joins/accuracy/datum. AI assists but does not silently fabricate measurement data.
