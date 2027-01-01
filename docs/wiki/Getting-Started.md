# Getting Started

## Current availability

The repository now includes a Rust workspace, a Leptos CSR landing/Studio/docs application, a native CLI with real reconstruction commands, a loopback capability/job API and MCP tools. The Studio decodes and persists capture images (raw EXIF/XMP preserved), runs the local reconstruction pipeline (capture QA, SfM, dense cloud, mesh) and renders meshes, point clouds and Gaussian splats in a Three.js viewer. The reconstruction algorithms are simplified implementations; no AI model is connected yet.

## Requirements

- Stable Rust toolchain from `rust-toolchain.toml`.
- `wasm32-unknown-unknown` target.
- Trunk for local browser development.
- Current browser with WebAssembly support.

## Build

```bash
rustup target add wasm32-unknown-unknown
cargo fmt --all -- --check
cargo test --workspace --exclude img2mesh-web
cargo check -p img2mesh-web --target wasm32-unknown-unknown
```

## Run the browser shell

```bash
cargo install trunk
cd crates/web
trunk serve
```

## Try the CLI

```bash
cargo run -p img2mesh-cli -- capabilities
cargo run -p img2mesh-cli -- init --name "Sample project" --output project.img2mesh.json
cargo run -p img2mesh-cli -- validate project.img2mesh.json
```

## Multi-view workflow

1. Create and persist a project.
2. Add overlapping photographs or selected video frames.
3. Review capture quality and raw/normalized metadata.
4. Choose mesh, point-cloud and/or Gaussian-splat outputs.
5. Select a supported execution mode.
6. Run reconstruction and inspect each stage.
7. Review output quality and export.

Steps 1–4 and 6 run locally in the browser today (browser-only execution mode); step 7 export and native/remote execution modes are still being expanded.

## Single-image workflow

Add one image, choose deterministic relief or AI full-object generation, review/download an optional model and rotate the generated result. AI predicts unseen surfaces; it does not measure them.

## Execution modes

Browser CSR/WASM for validated bounded tasks; native CLI/local service for larger jobs; optional remote workers after explicit data-transfer consent. WebGPU, shared-memory threads and codecs are capability-detected, not mandatory browser assumptions.


## Try the browser relief tool

In Studio, open **Relief tool**. A small example mask is loaded by default. Choose a positive depth, generate the OBJ locally, inspect the projected preview with the yaw slider, and download it. You can replace the mask JSON with your own row-major boolean pixels (`true` means object). The current limit is 512 × 512 pixels.

This creates 2.5D extruded silhouette geometry only. It does not find a mask from a photograph or generate the unseen back/top/sides.
