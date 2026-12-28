# Getting Started

## Current availability

The repository now includes a starter Rust workspace, Leptos CSR landing/Studio/docs shell, project-manifest CLI commands, a loopback capability API and MCP starter tools. The Studio can list selected file names, but does not yet decode or persist files. No photogrammetry engine, 3D renderer or AI model is connected.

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

## Planned multi-view workflow

1. Create and persist a project.
2. Add overlapping photographs or selected video frames.
3. Review capture quality and raw/normalized metadata.
4. Choose mesh, point-cloud and/or Gaussian-splat outputs.
5. Select a supported execution mode.
6. Run reconstruction and inspect each stage.
7. Review output quality and export.

## Single-image workflow

Add one image, choose deterministic relief or AI full-object generation, review/download an optional model and rotate the generated result. AI predicts unseen surfaces; it does not measure them.

## Execution modes

Browser CSR/WASM for validated bounded tasks; native CLI/local service for larger jobs; optional remote workers after explicit data-transfer consent. WebGPU, shared-memory threads and codecs are capability-detected, not mandatory browser assumptions.


## Try the browser relief tool

In Studio, open **Relief tool**. A small example mask is loaded by default. Choose a positive depth, generate the OBJ locally, inspect the projected preview with the yaw slider, and download it. You can replace the mask JSON with your own row-major boolean pixels (`true` means object). The current limit is 512 × 512 pixels.

This creates 2.5D extruded silhouette geometry only. It does not find a mask from a photograph or generate the unseen back/top/sides.
