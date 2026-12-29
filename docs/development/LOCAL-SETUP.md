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

## Reproducible builds

`Cargo.lock` is committed at the repository root and must never be gitignored. All native binaries (CLI, API, MCP) and the CI lockfile upload resolve dependencies from this lockfile; use `--locked` in scripts and release packaging so dependency versions cannot drift:

```bash
cargo build --workspace --locked
cargo test --workspace --exclude img2mesh-web --locked
```

The toolchain is pinned by `rust-toolchain.toml` (stable channel with `rustfmt`, `clippy` and the `wasm32-unknown-unknown` target). CI runs the same commands listed above plus a native binary build, and uploads the resolved `Cargo.lock` as a build artifact. Release packaging (platform matrix, SBOM, checksums) is a later milestone; until then, `--locked` builds from the committed lockfile are the reproducibility contract.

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
