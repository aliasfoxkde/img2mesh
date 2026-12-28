# Research References

Primary references for the 2026-12-27 baseline. Sources inform evaluation; they do not grant permission to copy code/data. Re-check current versions/specifications/licenses before implementation.

## Photogrammetry
- [COLMAP](https://colmap.github.io/) — SfM/MVS pipeline.
- [COLMAP tutorial](https://colmap.github.io/tutorial.html) — matching, sparse and dense workflow.
- [COLMAP output format](https://colmap.github.io/format.html) — cameras, images, sparse points and dense workspace.
- [COLMAP source/license](https://github.com/colmap/colmap).
- [Meshroom photogrammetry pipeline](https://meshroom-manual.readthedocs.io/en/latest/feature-documentation/core/pipelines/photogrammetry.html).
- [Meshroom source](https://github.com/alicevision/Meshroom).
- [OpenMVG/OpenMVS workflow](https://openmvg.readthedocs.io/en/stable/software/MVS/OpenMVS/).
- [Open3D file IO](https://www.open3d.org/docs/latest/tutorial/geometry/file_io.html).
- [Open3D surface reconstruction](https://www.open3d.org/docs/latest/tutorial/geometry/surface_reconstruction.html).

## Single-image 3D
- [TripoSR source](https://github.com/VAST-AI-Research/TripoSR) — official code repository and MIT license.
- [TripoSR model card](https://huggingface.co/stabilityai/TripoSR) — single-image mesh model details and license.
- [TripoSR paper](https://arxiv.org/abs/2403.02151).
- [TripoSR browser ONNX/WebGPU conversion](https://huggingface.co/cgb/triposr-onnx-webgpu) — community conversion, reported INT8 file size and preprocessing contract. Not official.
- [ONNX Runtime Web](https://onnxruntime.ai/docs/get-started/with-javascript/web.html) — browser execution providers.
- [ONNX Runtime WebGPU tutorial](https://onnxruntime.ai/docs/tutorials/web/ep-webgpu.html).
- [Stable Fast 3D model card](https://huggingface.co/stabilityai/stable-fast-3d) — mesh/material quality and Community License.
- [TRELLIS.2 source](https://github.com/microsoft/TRELLIS.2) — high-end native reference, model scale/hardware and MIT project license.
- [LRM paper](https://arxiv.org/abs/2311.04400) — large reconstruction model family.
- [RealFusion paper](https://arxiv.org/abs/2302.10663) — single-view ambiguity and generated novel-view priors.

## Gaussian splatting
- [3D Gaussian Splatting paper](https://arxiv.org/abs/2308.04079).
- [Nerfstudio Splatfacto](https://docs.nerf.studio/nerfology/methods/splat.html).
- [gsplat](https://github.com/nerfstudio-project/gsplat).
- [PlayCanvas SuperSplat](https://github.com/playcanvas/supersplat).
- [SuperSplat Viewer](https://github.com/playcanvas/supersplat-viewer).
- [PlayCanvas splat formats](https://developer.playcanvas.com/user-manual/gaussian-splatting/formats/).

## Rust and browser
- [Leptos getting started](https://book.leptos.dev/getting_started/index.html).
- [Leptos browser integration](https://book.leptos.dev/web_sys.html).
- [MDN WebGPU](https://developer.mozilla.org/en-US/docs/Web/API/WebGPU_API).
- [MDN SharedArrayBuffer](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/SharedArrayBuffer).
- [MDN COOP](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Cross-Origin-Opener-Policy).
- [MDN COEP](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Cross-Origin-Embedder-Policy).
- [wasm-bindgen-rayon](https://github.com/RReverser/wasm-bindgen-rayon).
- [Cloudflare Pages headers](https://developers.cloudflare.com/pages/configuration/headers/).

## Drone/geospatial
- [OpenDroneMap georeferencing](https://docs.opendronemap.org/geo/).
- [OpenDroneMap map accuracy](https://docs.opendronemap.org/map-accuracy/).
- [OpenDroneMap arguments](https://docs.opendronemap.org/arguments/).
- Owner's private [Drone-Flight-Data-Processing](https://github.com/aliasfoxkde/Drone-Flight-Data-Processing) — internal reference for EXIF/XMP, frame telemetry, camera streams, QA and geospatial artifacts. No source code or proprietary data copied.

## License caveat

Open-source project code does not imply the same license for bundled models, training data, codecs, sample assets or transitive dependencies. Track exact versions, license texts, attribution and redistribution decisions.
