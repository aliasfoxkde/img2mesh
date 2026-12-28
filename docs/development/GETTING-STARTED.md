# Getting Started

## Current state

The foundation branch contains a starter Rust workspace and a minimal Leptos CSR application. The CLI can create and validate project manifests; the loopback API exposes health/capability endpoints; MCP exposes capability and manifest-validation tools. The browser Studio currently previews selected filenames only.

Photogrammetry, image decoding, persistent project storage, actual 3D rendering, exports and AI inference are not implemented yet.

## Prerequisites

- Stable Rust toolchain from `rust-toolchain.toml`.
- Cargo, rustfmt and Clippy components.
- `wasm32-unknown-unknown` target.
- Trunk for browser development/build.
- Current browser supporting WebAssembly.

## First build

```bash
rustup show
rustup target add wasm32-unknown-unknown
cargo fmt --all -- --check
cargo test --workspace --exclude img2mesh-web
cargo check -p img2mesh-web --target wasm32-unknown-unknown
cargo build --workspace --exclude img2mesh-web
```

## Run the browser app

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

## Try the optional local API

```bash
cargo run -p img2mesh-server
curl http://127.0.0.1:8787/health
curl http://127.0.0.1:8787/api/v1/capabilities
```

The starter server binds to loopback only.

## Run MCP

```bash
cargo run -p img2mesh-mcp
```

Configure that executable as a stdio MCP server in your MCP client.

## Contributor workflow

1. Read [AGENTS.md](../../AGENTS.md) and the product requirements.
2. Review the architecture and current implementation tracker.
3. Work in atomic, testable slices.
4. Run formatting, lint, tests and browser-target checks.
5. Update docs, fixtures, license notes and tracker with the implementation.


## Try the browser deterministic relief tool

Open **Studio → Relief tool**. The sample 5 × 5 binary mask is preloaded. Select a positive extrusion depth, then choose **Generate OBJ locally** and download the result and inspect its projected preview using the yaw slider. Replace the JSON with your own row-major `pixels` array (`true` = foreground). Masks are limited to 512 × 512 pixels.

This is 2.5D silhouette extrusion, not full hidden-surface reconstruction. Automatic image masking, project save/reopen and the 3D preview are not yet implemented.


The application **Documentation** tab now has an in-app reader for 12 curated product, architecture, setup, AI, geospatial, API/MCP, roadmap and research source documents. It embeds Markdown from the repository at build time, so the selected pages are available offline.
