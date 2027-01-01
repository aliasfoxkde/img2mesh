# Development

## Start here

Read root AGENTS.md and:
- docs/product/REQUIREMENTS.md
- docs/architecture/OVERVIEW.md
- docs/architecture/RECONSTRUCTION-PIPELINE.md
- docs/architecture/OUTPUT-REPRESENTATIONS.md
- docs/architecture/VIEWER-INTEGRATION.md
- docs/architecture/AI-MODEL-RUNTIME.md
- docs/architecture/SINGLE-IMAGE-TO-3D.md
- docs/architecture/GEOREFERENCING.md
- docs/research/LUX3D-TECHNICAL-REVIEW.md
- docs/planning/ROADMAP.md
- docs/planning/QUALITY-GATES.md
- docs/planning/IMPLEMENTATION-TRACKER.md

## Workspace packages

- `img2mesh-core`: target-neutral project and artifact contracts.
- `img2mesh-web`: Leptos CSR application shell.
- `img2mesh-cli`: native CLI with reconstruction, geospatial, job and benchmark commands.
- `img2mesh-server`: optional loopback Axum capability API.
- `img2mesh-mcp`: stdio MCP capability and manifest-validation tools.

The workspace is intentionally small. Split algorithm crates only when target dependencies, independent tests or maintenance boundaries justify it.

## Local checks

```bash
cargo fmt --all -- --check
cargo test --workspace --exclude img2mesh-web
cargo clippy --workspace --exclude img2mesh-web --all-targets -- -D warnings
cargo check -p img2mesh-web --target wasm32-unknown-unknown
```

## Run the app

```bash
cargo install trunk
cd crates/web
trunk serve
```

## Model and viewer policy

Rust owns project/domain contracts and reconstruction use cases. Leptos CSR is the browser UI. A narrow viewer adapter may use Three.js/WebGPU/WebGL and a dedicated Gaussian-splat loader. AI runtimes are capability-based; model families define their own preprocessing/tensor/geometry contracts and immutable checksummed weight packages.

## Contribution

Use atomic work, requirement IDs, tests/benchmarks, docs updates and license review. Never copy source code from reference projects or add unlicensed models/datasets. Mark a feature implemented only after behavior and validation evidence exist.
