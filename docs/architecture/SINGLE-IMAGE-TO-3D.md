# Single-Image to 3D

## Goal and epistemic limit

Accept one 2D image and generate a complete rotatable 3D object, including plausible unseen sides, back, top, bottom and thickness. This is separate from multi-view photogrammetry.

A single perspective image does not uniquely determine hidden geometry. A generative model uses learned shape priors to synthesize a plausible completion, not recover the objectively true unseen surfaces. The result must be called an inferred/generated object, not a measurement-grade scan.

## Three modes

### A — Deterministic 2.5D

No generative 3D model is required. User masks the subject and creates silhouette extrusion, adjustable depth/bevel, shallow height-field relief, layered cutout planes or a hand-defined back/profile. Useful for logos/artwork/cutouts/decorative objects. It does not infer accurate hidden sides.

### B — Single-image learned reconstruction

A model predicts a full 3D representation in one feed-forward or staged inference pass. Target is a textured mesh that preserves visible appearance while predicting unseen surfaces. Initial candidate is TripoSR due to its stated MIT license and a community ONNX/WebGPU conversion.

Proof plan:
1. Establish native output quality using official TripoSR implementation.
2. Reproduce the converter's documented preprocessing exactly: isolate the foreground into RGBA, crop to alpha bounds, pad to a square, frame the subject at roughly 85% of the square, resize to 512×512, and composite transparent pixels onto mid-grey. The community converter reports that a white background can be interpreted as a large planar surface and produce phantom geometry; the preprocessing contract is model-specific and must be stored in the adapter tests.
3. Validate community ONNX export using ONNX Runtime Web/WebGPU.
4. Compare INT8 weight-only and FP16 variants on output quality, device memory and latency.
5. Place adapter behind an interface; keep domain schema model-independent.
6. Lazy-load model only after opt-in. Show exact download size, cache status, backend and device requirements.
7. Export a validated textured mesh. Deriving point cloud is a separate sampled artifact; do not promise mesh-to-splat conversion.

The current community browser conversion describes an approximately 485 MB INT8 triplane model plus 0.2 MB decoder. This is model-on-demand, not a tiny app asset. Treat as experimental until independently validated.

### C — Higher-quality generation and novel views

A native/remote adapter may offer larger models. A later workflow can generate novel views from one source image, let the user inspect/approve them, then feed them into multi-view reconstruction. Those added views remain generated evidence and must be kept separate from captured photographs.

## Model candidates

| Candidate | Role | Assessment |
|---|---|---|
| TripoSR | Browser prototype/native quality baseline | Official code/weights state MIT; community browser ONNX/WebGPU conversion exists, about 485 MB INT8 encoder + small decoder. Best first experiment, not approved integration yet. |
| Stable Fast 3D | Quality comparison | Produces textured UV-unwrapped meshes/materials; Stability AI Community License has a USD 1M annual-revenue enterprise threshold. Not ideal default for broadly permissive project distribution. |
| TRELLIS.2 | Advanced native/remote reference | Upstream says MIT, but 4B parameters and documented Linux/NVIDIA setup with at least 24 GB GPU memory. Not a tiny browser model. Review dependencies separately. |
| LRM and related work | Research context | Large reconstruction model family; useful for understanding single-view priors, not chosen immediate runtime. |

Re-check model/weight/code licenses, conversion licensing, training-data terms and transitive dependencies before redistribution. Model-card claims do not waive terms of linked components.

## Browser runtime architecture

- Leptos CSR remains the app/UI.
- Use a scoped JS/TS bridge for ONNX Runtime Web if useful; keep Rust domain types independent from ONNX.
- Feature-detect WebGPU and exact supported operators. CPU/WASM fallback is not guaranteed to be practical for a large model.
- Model files live outside initial bundle; lazy-load, hash/version-check and cache.
- Use workers and bounded batches for inference, isosurface extraction and mesh processing.
- Profile memory transfers and GPU-buffer lifetime; avoid duplicate CPU/GPU copies.
- Provide progress, cancellation where backend allows, cleanup and recoverable failure states.
- If the browser lacks required runtime/VRAM, offer deterministic mode or explicitly selected local/remote alternatives.

## Input conditioning

Decode/orient/normalize image. Accept or create a user-correctable foreground mask. Apply exact model crop/padding/background rules. Optional category, text hint, symmetry, dimensions, secondary references and sketch guidance can be added when a selected model supports them. Preserve original and all derived crops/masks. Do not assume a segmentation model is tiny or free; start with user alpha/mask and evaluate a separate model later.

## Output and provenance

Record source image ID/hash, model/version/weights hash/license, runtime/backend/precision, hardware capability, preprocessing/mask, user constraints, settings/seed, timestamp and app version. Mark inferred/synthetic surfaces. Keep input-view appearance and generated hidden geometry traceable. Sidecar provenance is required where target format cannot store it.

The recording path is implemented in core: `build_single_image_provenance` assembles the full record from a `ModelExecutionRequest` and model package manifest, extracts user-constraint hints (category/prompt/mask/symmetry/reference) from request settings, and sets `geometry_origin` to `single_image_inferred` (`GeometryOrigin` distinguishes inferred, multi-view-reconstructed and deterministic-relief geometry). Concrete adapter execution that produces the recorded output remains planned.

## Evaluation

Use licensed/redistributable data across categories, backgrounds and poses. Measure visible-view silhouette/reprojection agreement, geometric similarity where ground truth exists, unseen-surface plausibility, texture consistency, topology/watertightness, degenerate faces, polygon count, export round-trip, download size, inference time and peak CPU/GPU memory. Attractive turntable renders alone are insufficient.

## MVP acceptance

1. Deterministic extrusion/relief from a masked image creates valid geometry without AI.
2. AI mode is opt-in/lazy-loaded with explicit download/runtime disclosure.
3. Browser proof creates a rotatable mesh on documented WebGPU browser/device combinations.
4. Unsupported capability fails cleanly without uploading media.
5. Visible source projection and inferred surfaces are clearly distinguished.
6. Mesh export reopens and retains supported texture/material data.
7. Project records model/weight provenance and user settings.
8. Quality/resource benchmark accompanies validation.


## Deterministic relief implementation status

The deterministic fallback now has a small pure-Rust implementation: `extrude_binary_mask` converts a row-major binary silhouette into a closed prism-like triangle mesh and OBJ. It is available through the CLI, loopback HTTP API and MCP. Inputs are limited to 512 × 512; the user must already have a foreground mask.

This operation supplies thickness and side walls but **does not infer the true back, top or hidden shape**. The complete-object requirement remains in the generative AI track and is not marked implemented.


## Browser proof of concept

The Studio now exposes a deterministic relief tool that accepts a user-confirmed binary mask, calls `extrude_binary_mask` in the shared Rust/WASM core, creates a browser Blob URL and downloads an OBJ. It is local-only and bounded to 512 × 512 pixels. The browser does not yet produce masks from photos or render the generated geometry.
