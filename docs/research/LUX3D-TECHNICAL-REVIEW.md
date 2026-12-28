# Lux3D Technical Review

**Reviewed:** 2026-12-27  
**Reference:** [FerrisMind/Lux3D](https://github.com/FerrisMind/Lux3D)  
**Purpose:** Architecture and engineering research for img2mesh. This is not a code-import plan.

## Executive assessment

Lux3D is a useful reference because it brings model inference, model contracts, weight tooling, geometry conversion and native runtime concerns into one Rust workspace. It demonstrates a path beyond a UI that shells out to unrelated Python scripts: typed Rust contracts can define how each model family receives input, how its weights are normalized, what tensors it emits and how geometry is exported.

Its current design is CUDA-first, with experimental Vulkan/WGPU paths, and includes multiple single-image and multi-view model families. It is not a drop-in browser photogrammetry engine. Its native Candle runtime, model dependencies, memory profile, GPU assumptions and model licenses need separate assessment.

## Architecture lessons to adopt

### 1. Model-family contracts, not a generic opaque inference call

Lux3D organizes contracts by model family. A model adapter has explicit expectations for:
- raw source inputs and image dimensions;
- preprocessing and normalization;
- tensor shapes, data types and normalization ranges;
- model architecture/configuration and required auxiliary assets;
- decoded scene representation;
- geometry generation and export settings.

img2mesh should adopt this model. A TripoSR adapter, a future TripoSG/TRELLIS adapter and a multi-view VGGT/Pi3 adapter should not be forced through one undocumented tensor interface. They should implement a shared capability contract while retaining family-specific configuration and validation.

### 2. Reproducible model packages

Lux3D's canonical package layout is a strong pattern:

| File | Purpose |
|---|---|
| `model.safetensors` or a supported quantized package | Model tensors |
| `resolved_config.json` | Architecture and preprocessing settings |
| `manifest.json` | Model family, tensor inventory, revision and packaging metadata |
| `checksums.json` | Content hashes checked before loading |
| `LICENSES/` or license metadata | Upstream code, weight and auxiliary asset obligations |

img2mesh should use a versioned manifest and SHA-256 verification. Never assume a model's Rust package license also governs downloaded weights, segmentation models, tokenizer data or auxiliary assets. Weight updates must be explicit and reproducible.

### 3. Quantization needs per-family parity gates

Lux3D demonstrates FP16 and GGUF/Q8-style weight paths plus measured fidelity checks. That is useful, but quantization is not a universally safe switch. Precision drift can alter occupancy and therefore surface topology. img2mesh must benchmark each model/precision/backend combination against reference tensors and geometry fixtures before enabling it by default.

### 4. Geometry is a first-class subsystem

Separate mesh and point-cloud export modules make format contracts testable without running a neural network. img2mesh should similarly keep representation code independent from model inference:
- point-cloud validation and PLY/XYZ/PCD/LAS-family adapters;
- mesh topology checks, cleanup, decimation, normals, UVs and GLB/glTF export;
- Gaussian-splat parameter validation and dedicated splat format adapters.

A model's native output is not necessarily every product output. Conversion between representations must be explicit and may lose information.

### 5. Backends are capabilities with measured support

Lux3D's published measurements show that CUDA, Vulkan and WGPU do not deliver equivalent performance. Its own model-specific validation is a better standard than exposing a backend toggle and assuming it works.

img2mesh should report runtime capabilities by exact device/provider/model/operator combination. Unsupported combinations must be disabled or reported clearly. Keep CPU fallback where reasonable, but do not imply that large neural models are practical on CPU or that browser WebGPU has native-CUDA parity.

### 6. Testing should include contracts, fixtures, parity and real runs

Adopt a validation ladder:
1. schema and preprocessing contract tests without weights;
2. tiny synthetic tensors and deterministic geometry fixtures;
3. known upstream/reference output parity;
4. small real-weight smoke tests;
5. end-to-end image-to-artifact tests;
6. runtime, download, memory and quality benchmarks per backend.

A successful compilation is not proof that a model is numerically correct or that the exported geometry is useful.

## Model-family implications

The Lux3D README and model guide document these model tasks:

| Family | Task described by Lux3D | img2mesh relevance |
|---|---|---|
| Pi3 / Pi3X | Multi-view point clouds; Pi3X adds visual-odometry and conditioning paths | Candidate research for fast feed-forward multi-view geometry |
| VGGT | Multi-view camera/depth/point inference and COLMAP-related outputs | Candidate for camera and point-cloud initialization |
| TripoSR | Single-image mesh from a triplane representation and surface extraction | First browser ONNX experiment candidate, but validate the converted graph and outputs |
| TripoSG | Single-image image-to-mesh, with additional conditioning paths | Higher-quality single-image benchmark; model/runtime cost to measure |
| TRELLIS.2 | Image-to-3D, mesh texturing and O-Voxel representation conversion | High-end native/remote benchmark, not the browser MVP |

These are candidates, not committed dependencies. Re-check upstream revisions, checkpoint availability, model card terms and architecture at implementation time.

## What not to assume or copy

- Lux3D's CUDA-first Candle runtime is not automatically compatible with WebAssembly.
- A Vulkan/WGPU build is not equivalent to a browser WebGPU backend.
- A successful image-to-mesh model does not implement multi-view SfM/MVS.
- Point-cloud/mesh conversion does not supply a Gaussian-splat training pipeline.
- A model's source-code license does not necessarily cover its weights or auxiliary models.
- Its code, weight files, canonical packages and benchmark assets should not be copied into img2mesh. Implement original adapters against documented upstream contracts and preserve attribution/licensing.

## Gaussian-splat gap

The reviewed Lux3D tree contains strong mesh and point-cloud geometry/export subsystems, but it is not the basis for a full Gaussian-splat product pipeline. img2mesh must retain an independent splat data model, renderer, import/export and optional optimization adapter.

## Decisions for img2mesh

1. Add a provider-neutral model registry and explicit model-family contracts.
2. Use canonical, hash-verified model packages with independent license manifests.
3. Keep browser ONNX/WebGPU, native Candle/other runtimes and remote inference behind separate backend adapters.
4. Maintain model-specific accuracy, topology, runtime and memory baselines.
5. Keep mesh, point cloud and Gaussian splat processing independent.
6. Treat Lux3D as an architecture/benchmark reference, not a dependency or implementation donor.

## Primary references

- [Lux3D README](https://github.com/FerrisMind/Lux3D)
- [Lux3D model support and licensing](https://github.com/FerrisMind/Lux3D/blob/main/docs/models.md)
- [Lux3D inference guide](https://github.com/FerrisMind/Lux3D/blob/main/docs/inference.md)
- [Lux3D weight packaging and quantization](https://github.com/FerrisMind/Lux3D/blob/main/docs/weights.md)
- [Lux3D performance measurements](https://github.com/FerrisMind/Lux3D/blob/main/docs/performance.md)
- [Lux3D server architecture](https://github.com/FerrisMind/Lux3D/blob/main/docs/server.md)
