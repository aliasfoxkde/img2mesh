# Technology Options and Decision Gates

This is an evaluation list, not dependency approval. Prototype before introducing substantial dependencies. Record exact versions, licenses and measured behavior in an ADR.

## Application and domain

| Area | Candidate | Evaluation |
|---|---|---|
| UI | Leptos CSR + Trunk | Intended UI; startup, routing, a11y, WASM size |
| Schema | Serde + versioned project manifest | Migrations, portable artifact references |
| Storage | IndexedDB + OPFS | Quota, multi-GB streaming, recovery, eviction |
| Image metadata | Rust EXIF/XMP libraries plus custom lossless archive | Preserve unknown tags, maker notes, XMP namespaces |
| Parallelism | Web Workers; native Rayon | SharedArrayBuffer requires cross-origin isolation |
| Math | nalgebra/faer/maintained Rust math candidates | Precision, WASM support, licensing |
| Geospatial | PROJ/GDAL adapters and Rust geodesy candidates | CRS database/grid support, native/WASM build burden |

## SfM and MVS

- **COLMAP:** strong native reference for camera models, feature pipeline, geometric verification, incremental mapping, BA, depth maps, fusion and file formats. Prototype CLI interoperability before porting algorithms.
- **OpenMVG/OpenMVS:** modular native alternatives and algorithm reference.
- **AliceVision/Meshroom:** reconstruction graph and reproducible pipeline reference.
- **Custom Rust/browser SfM:** evaluate features, robust matching and BA independently. Keep the first browser support envelope small and fixture-driven.

## 3D viewer

- **Three.js:** first general mesh/point-cloud viewer candidate. Evaluate WebGPURenderer and its WebGL2 fallback, bundle size, large buffers and context recovery.
- **VLAM (@voluma/vlam):** MIT-licensed Gaussian splat/3D scene loader candidate with worker loading and broad format support. Pin an exact version and review APIs, browser matrix and license before adoption.
- **SuperSplat / PlayCanvas:** splat inspection/editing and format compatibility reference.
- **Direct renderer:** only if existing packages fail explicit product requirements.

## Gaussian splat formats and workloads

Prototype Gaussian PLY, SOG, SPZ, SPLAT, KSPLAT and potential glTF extension support with real round-trip fixtures. Preserve SH degree, covariance/scale, rotation, opacity, coordinate convention and compression metadata. Splat rendering is distinct from point rendering. Native/remote training is the initial optimization path; browser training is a separate experiment.

## Surface reconstruction

Compare Poisson, ball pivoting and alpha shapes. Measure topology, completeness, surface deviation, normal sensitivity and runtime. Keep cloud-to-mesh conversion explicit and reversible where possible.

## Single-image 3D and AI

- **TripoSR:** first browser ONNX/WebGPU prototype. A community INT8 conversion has been reported around 485 MB plus a small decoder. Confirm provenance, exact graph, model outputs, preprocessing and supported ONNX operators; don't bundle upfront.
- **TripoSG:** higher-quality local/remote comparison with family-specific decoder and preprocessing.
- **TRELLIS.2:** advanced native/remote candidate; high memory/compute and model-specific assets.
- **Stable Fast 3D:** compare mesh/material quality and community-license restrictions before use.
- **Deterministic relief:** implement early as pure geometry from user-confirmed mask; do not market as hidden-surface recovery.
- **ONNX Runtime Web:** candidate browser runtime. Test WebGPU operators, WASM fallback, lazy cache and model file size.

## Native AI runtime

Lux3D is a strong architecture reference for model contracts, canonical weight packages, checksums, model-specific quantization and parity. Evaluate Candle as a possible native adapter but do not inherit its CUDA-first assumptions or fork dependencies without a benchmark and maintenance justification.

## Geospatial

Preserve raw EXIF/XMP; use explicit CRS and vertical datum. Drone telemetry should carry timestamp, source, accuracy, camera/body/optical conventions and correction history. Treat GPS/IMU as priors. Evaluate RTK/PPK/GCP, LAS/LAZ, GeoTIFF/COG and orthomosaic/DSM/DTM only after coordinate correctness is testable.

## Dependency acceptance gates

Exact version/revision and source; direct/transitive/bundled licenses; model/data rights; native/WASM support; reproducible build; vulnerability posture; fixture correctness; output parity; performance, memory and bundle size; exit strategy and update policy.
