# Local Development Setup

## Prerequisites

- Git.
- Stable Rust toolchain and Cargo as defined by `rust-toolchain.toml`.
- `rustfmt` and `clippy` components.
- `wasm32-unknown-unknown` target.
- Trunk for Leptos CSR build/serve.
- Current Chromium/Firefox/WebKit browser for compatibility testing.
- Node.js is not a runtime requirement for the current Rust application.

Install the web target:

```bash
rustup show
rustup target add wasm32-unknown-unknown
cargo install trunk
```

## Common commands

```bash
cargo fmt --all -- --check
cargo test --workspace --exclude img2mesh-web
cargo clippy --workspace --exclude img2mesh-web --all-targets -- -D warnings
cargo check -p img2mesh-web --target wasm32-unknown-unknown
cargo build --workspace
```

## Run locally

```bash
cd crates/web
trunk serve
```

Native interfaces can be run from the repository root with `cargo run -p img2mesh-cli`, `cargo run -p img2mesh-server` or `cargo run -p img2mesh-mcp`.

## Data and privacy

Use small redistributable fixtures. Keep private drone captures, customer images, API tokens and local model weights outside the repository. The current browser selection UI only displays file names; future media access must remain local unless the user explicitly approves remote processing.

## GPU

GPU SDKs and drivers are optional for core development. Do not install or require CUDA, Vulkan or WebGPU tooling unless a selected backend adapter needs it. CPU-only core and manifest tests must remain runnable.

## Local data directories

Future experiments should use ignored directories such as `.local/`, `.img2mesh/`, `models/` or `samples/private/`. Do not commit raw captures or model weights.
