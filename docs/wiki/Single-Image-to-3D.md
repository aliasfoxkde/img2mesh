# Single-Image to 3D

## What it does

Supply one 2D image and generate a complete rotatable 3D object. The model predicts unseen sides, back, top and bottom using learned shape priors. It does not reveal the one true hidden geometry: multiple 3D shapes can explain the same image.

## Modes

- **Relief/extrusion:** deterministic, no model download; creates a shallow or extruded shape from a mask, not a complete hidden object.
- **AI full-object generation:** optional on-device model. TripoSR ONNX/WebGPU is the first browser experiment.
- **High-quality backend:** future local/remote models for devices that cannot run inference in the browser.

## Result quality

The visible view should match the source as closely as possible. Hidden surfaces are a plausible completion and must be labeled inferred. A user can supply category/text hints, masks and references when supported.

## Privacy and model download

AI mode is opt-in. Models are downloaded on demand and cached. The app shows model size, license, device requirements and inference location. No image upload occurs unless the user explicitly selects a remote service.

## Project provenance

Store source image, model/version/weight hash, preprocessing/mask, settings, optional prompt and runtime backend. Preserve generated-vs-measured distinction on export.


## Deterministic relief availability

A bounded pure-Rust mask extrusion operation now creates a closed OBJ mesh from a binary silhouette. It is exposed through the native CLI, local HTTP API and MCP. This is a 2.5D fallback only: it adds thickness and boundary walls but does not infer a complete hidden back/top/side shape. The image-to-3D AI workflow remains planned.
