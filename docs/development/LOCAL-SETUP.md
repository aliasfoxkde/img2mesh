# Local Development Setup

## Planned prerequisites

- Git.
- Stable Rust toolchain and Cargo.
- wasm32-unknown-unknown target.
- Trunk for Leptos CSR build/serve.
- Current Chromium/Firefox/WebKit browser for compatibility tests.
- Node.js only if a selected viewer/tooling dependency requires it; do not add Node as a runtime requirement without reason.

## Native matrix

Initially validate Linux x86_64 and Windows x86_64 CLI smoke tests, then macOS once dependencies/build agents are proven. Portable Rust code does not itself prove a supported release build.

## Local data

Use small redistributable fixture capture sets. Keep private drone captures, API tokens, customer data and raw images outside the repo. Store experiments in ignored local data directories.

## GPU

GPU SDKs/drivers are optional for core development. Document exact backend toolchains only after adoption. CPU-only path remains testable.

## Bootstrap script target

A future bootstrap script validates Rust, WASM target, Trunk, format/lint tools, env vars and optional GPU prerequisites without silently modifying the system.
