# Technology Options and Decision Gates

This is an evaluation list, not dependency approval. Prototype before adding dependencies.

## Application and domain

| Area | Candidate | Evaluation |
|---|---|---|
| UI | Leptos CSR + Trunk | Main direction; startup, routing, accessibility and WASM UX |
| Schema | Serde + versioned project manifest | Migration, artifact references and backwards compatibility |
| Math | nalgebra/faer/maintained Rust math crates | Native/WASM performance, precision, license |
| Image processing | image/imageproc + targeted codecs | WASM size, EXIF/XMP, codecs, memory |
| Parallelism | Web Workers; native Rayon | Cross-origin isolation needed for shared-memory WASM threads |
| Storage | IndexedDB; OPFS where available | Quota, multi-GB streaming, cancellation, eviction/recovery |
| Geospatial | PROJ/GDAL adapters and Rust geodesy/CRS candidates | WASM portability, CRS grid support, license and native cost |

## SfM/MVS

- **COLMAP:** leading native adapter/reference. Prototype CLI interoperability, camera formats, license and build dependencies.
- **OpenMVG/OpenMVS:** modular native alternative and architecture reference; review every component/license.
- **AliceVision/Meshroom:** strong graph/workflow reference; assess MPL-2.0 obligations and bundled terms.
- **Custom Rust SfM:** evaluate detector/descriptor and bundle-adjustment crates. A feature detector is not a complete SfM pipeline.
- **Browser MVS:** investigate WebGPU/depth methods; experimental until validated on fixtures.

## Viewer

- **PlayCanvas/SuperSplat:** candidate for Gaussian viewer/editing, PLY/SOG/SPZ and streamed LOD.
- **Three.js:** mature mesh/point rendering; test WebGL2 and splat/WebGPU constraints.
- **SplatTransform:** candidate format transform utility; pin and review source/API/license.

Benchmark mesh, multi-million-point cloud and splat on same browser matrix with camera controls, selection, LOD and memory metrics.

## Surface reconstruction

Compare Poisson, ball pivoting and alpha shapes. Measure topology, completeness, surface deviation and performance; record normals/parameter requirements and failure cases.

## Single-image 3D

- **TripoSR:** first browser proof candidate. Official code/model state MIT. Community ONNX export documents an INT8 triplane model around 485 MB plus 0.2 MB decoder, with WebGPU inference. Test preprocessing and output quality; upstream conversion is not yet trusted or bundled.
- **Stable Fast 3D:** quality/texture comparison; Stability AI Community License imposes enterprise licensing for revenue above USD 1M annually. This is a distribution/commercial-policy consideration.
- **TRELLIS.2:** advanced native/remote benchmark; 4B parameters, documented at least 24 GB NVIDIA GPU; project states MIT, dependencies separately licensed.
- **Deterministic relief:** implement first as Rust geometry from user-confirmed mask. It is not a full-object inference substitute.

## Gaussian training

gsplat/Nerfstudio are native GPU references and possible adapters. Browser optimization is a separate WebGPU research spike. Browser rendering does not prove browser training viability.

## AI runtime

Use ONNX Runtime Web for candidate browser inference; compare WebGPU and WASM providers. WebGPU supports only subsets of model operators; fallback may be incomplete/slow. Model weights must be lazy-loaded, version/hash checked, cached, licensed and size-disclosed. Segmenter can be user-provided mask first.

## Geospatial

Preserve raw EXIF/XMP; use explicit CRS/vertical datum. ODM's per-image geolocation format is a useful reference. Evaluate GeoTIFF/COG, LAS/LAZ, GCP/RTK/PPK only after coordinate/precision policy exists. Consumer GPS is not survey accuracy.

## Dependency acceptance

Exact repo/version/license; transitive/bundled terms; native/WASM support; reproducible build; fixture correctness; runtime/memory/GPU/WASM size; security; model/data rights; adapter exit strategy.
