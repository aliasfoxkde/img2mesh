# AI Model Runtime and Packaging

## Purpose

Provide a model-independent way to discover, validate, download, run and record AI-assisted 3D operations across browser, native and remote execution. Model details remain in adapters; the project and artifact model must not depend on one vendor or runtime.

## Model-family contract

Each registered model family must define:

- Stable family ID, display name, upstream repository/revision and task.
- Supported input types, dimensions, image orientation and color-space requirements.
- Preprocessing steps and their versioned parameters.
- Tensor names, shapes, dtypes, ranges and device requirements.
- Required model and auxiliary assets.
- Output representation and decoder/surface-extraction parameters.
- Supported execution providers and known unsupported operations.
- Memory/download estimates and minimum capability requirements.
- Model-code, weight, auxiliary-asset and dataset license records.
- Known quality limitations, evaluation fixtures and baseline metrics.

Avoid a universal tensor schema. Normalize the external model output into typed img2mesh domain objects at the adapter boundary.

## Model package

A package is immutable and identified by family, upstream revision, packaging revision and content hashes. A manifest should include:

- `schema_version`, `model_id`, `family`, `version`, `upstream_revision`;
- `files[]` with relative path, byte length, SHA-256, role and optional tensor inventory;
- resolved architecture/preprocessing configuration;
- supported devices/providers and required runtime/operator set;
- separate license records for code, weights and auxiliary assets;
- source URLs, authorship/attribution and retrieval date;
- published quality/performance baseline references.

Reject traversal paths, mismatched hashes, unexpected files where strict mode is enabled, incomplete packages and unsupported manifest versions. Do not execute model-supplied code during package inspection.

The core crate implements this contract: `ModelPackageManifest::validate()` checks schema version, required identifiers, path safety, duplicates, declared roles, hash format, license records and attribution; `verify_package_files()` checks presence, byte length and SHA-256 of declared files and rejects undeclared files in strict mode. The CLI exposes both as `validate-model-package`.

## Component-aware model registry

The core crate provides `model_registry::ModelRegistry`: components (weights, decoders, configs) are registered independently and loaded/released on demand into device or system residency. Configurable memory budgets reject loads that would exceed them (`BudgetExceeded`); `release_all` frees everything; `MemoryReport` snapshots device/system bytes, budgets, remaining capacity and loaded-component count. Adapters report real device memory into the registry; the registry itself performs no I/O and executes no model code.

## Runtime adapters

Adapters declare their execution location through `RuntimeAdapter::execution_location()`, derived from `InferenceProvider::location()`: `InBrowser` (WebGPU/WASM inside the CSR app), `LocalNative` (CUDA/Vulkan/Metal on the user's machine) or `Remote` (server execution, requiring explicit user consent). Callers must not treat a remote provider as local execution.

### Browser

- Optional ONNX Runtime Web or another proven WebAssembly/WebGPU runtime.
- Lazy model download; never place large weights in the initial CSR bundle.
- Display exact download size, provider, supported browser/device range and approximate memory needs before first use.
- Cache versioned verified files using Cache Storage/IndexedDB/OPFS where available; verify hash before loading.
- Execute inside a worker; support cancellation between safe stages, progress, memory budgets and recoverable failures.
- Keep a CPU/WASM path only for models that meet a measured latency/memory budget.
- WebGPU provider support is operator/model-specific; do not silently claim a complete fallback.

### Native

- Native adapters may use Candle, ONNX Runtime, LibTorch-compatible engines or another reviewed runtime.
- GPU features are opt-in build features and must compile/test per OS, GPU API and architecture.
- CPU builds remain possible without downloading model weights.
- Detect actual device memory, driver/provider capabilities and required operators before accepting a job.

### Remote

- Model and provider keys stay on the server or in a supported local credential store.
- Browser uploads require explicit user approval describing destination, media sent and known retention.
- Long jobs are queued with durable job IDs; never depend on one serverless HTTP request remaining alive.
- Remote services return typed artifact records and provenance, not vendor-specific frontend state.

## Single-image-to-3D execution

The output is a complete plausible object. The model predicts occluded/unseen surfaces from learned 3D shape priors; it does not recover information literally present in the photograph.

1. Preserve the original image and record its hash.
2. Validate orientation, decode, dimensions and color profile.
3. Optionally create a foreground mask locally or accept a user-provided mask.
4. Apply the model family's exact preprocessing contract.
5. Run selected model/backend and record seed, model package hash and settings.
6. Decode latent geometry into a mesh or other native output.
7. Validate geometry and compute quality diagnostics.
8. Store provenance labels for observed, inferred, generated and manually edited regions where the model/adapter can support them. If fine-grained regions cannot be identified, label the complete artifact as single-image-inferred.
9. Allow inspection, undo and export.

Do not imply that one photograph uniquely determines the hidden shape. User hints (object category, description, symmetry, dimensions, mask and additional reference views) should be optional conditioning inputs, recorded in the job.

## Model evaluation plan

Initial evaluation matrix:

| Candidate | Intended role | Initial decision |
|---|---|---|
| TripoSR | Browser single-image proof of concept | Prototype ONNX/WebGPU conversion and compare against upstream native output |
| TripoSG | Higher-quality single-image comparison | Evaluate native first; only consider browser conversion after profiling |
| TRELLIS.2 | High-quality advanced generation/texturing | Native/remote research; not a browser default |
| VGGT / Pi3 family | Multi-view geometry/camera initialization | Compare with SfM baselines; not a replacement for geometric verification |
| RMBG/segmentation family | Optional mask assistance | Keep separate package, contract and license |

### Evaluation harness

`img2mesh-core::inference_eval` evaluates recorded model-package data against the project's policy gates without running any model:

- **Q8 baseline gate.** Every `QuantizationRecord` must declare a Q8-family baseline (`baseline_method` starting with `Q8`).
- **Quality parity gate.** `quality_parity` must be a finite score in [0, 1] and at least `MIN_QUALITY_PARITY` (0.95).
- **Measurement sanity.** `performance_ratio` and `memory_ratio` must be positive finite measurements.
- **Backend coverage.** Every GPU backend a manifest claims (CUDA/Vulkan/WebGPU, derived from `supported_providers`) must carry a passing `BackendValidation` record with a finite quality score in [0, 1], positive latency and non-zero memory. Records for unclaimed backends are reported as informational.
- **TRELLIS.2 1024-only policy.** `trellis2`-family manifests must declare `preprocessing.input_dimensions: [1024, 1024]` and must not expose a 512 resolution selector (keys `resolution`, `input_dimensions`, `width`, `height`, `output_resolution`, `resolution_selector`, `target_resolution`).

The CLI exposes this as `img2mesh evaluate-model <manifest.json> [--json]`; the command exits non-zero when any gate fails, so it can serve as a CI gate. `examples/fixtures/model-package-manifest.json` is a synthetic compliant fixture (Q4/Q5/Q6/Q8 records against a Q8_0 baseline).

The harness consumes recorded data; actual model execution, weight download and per-backend benchmarks remain separate concerns (see the roadmap).

## Precision and parity

No global `fast/quantized` switch. Every model/precision/provider pair must have:
- input preprocessing parity;
- selected tensor parity within stated tolerances;
- geometric quality comparison (surface distance, completeness, topology, color/texture);
- runtime, peak memory and download measurements;
- failure/cancellation tests.

Use FP32/FP16/INT8 or model-specific quantization only after the measured gates pass. Topology-affecting precision changes require stricter checks.

## Licensing

Code, weights, segmentation assets, auxiliary decoders, training data and bundled samples may have different terms. Keep machine-readable per-file/per-family license inventory. A package is not redistributable by default simply because its upstream source repository is public.

## License attribution requirements

Every model package must record:

- **Code license:** SPDX identifier and source URL for the model implementation code (e.g., MIT, Apache-2.0, custom research license).
- **Weight license:** SPDX identifier or explicit terms for the trained weights. Many research models use non-commercial or research-only licenses (e.g., CC-BY-NC-4.0, custom academic licenses).
- **Auxiliary asset licenses:** Separate records for decoders, tokenizers, segmentation models, normalization statistics and bundled samples.
- **Training data license:** When known, record the dataset license and any restrictions on derived outputs.
- **Attribution:** Author names, institution, upstream repository, revision commit and retrieval date.
- **Redistribution terms:** Whether the package may be redistributed, mirrored or cached by third parties. Some models prohibit redistribution even when the source code is public.
- **Commercial use:** Explicit statement of whether commercial use is permitted, restricted or requires separate agreement.

The manifest must include a `licenses[]` array with one record per asset category. Validation rejects packages with missing license records or incompatible license combinations (e.g., non-commercial weights bundled with permissive code without explicit attribution).

## Quantization and derivative works

Quantized models (GGUF Q4/Q5/Q6/Q8, INT8, FP16) are derivative works. Each quantization variant must:

- Inherit the original weight license and add a quantization-specific record.
- Document the quantization method, tool and version.
- Record whether the quantized variant may be redistributed under the original terms or requires separate permission.
- Include parity evidence (quality, memory, performance) per the precision and parity section.

GGUF quantization does not change the underlying model license. A Q8 baseline must be validated before lower-precision variants are accepted.
