# Getting Started

## Current state

This branch is the product/engineering foundation. It does not yet contain the Rust workspace, web app, reconstruction engine, CLI, HTTP API or MCP server. There are no app commands to run until Phase 0 creates the workspace.

## Contributor workflow

1. Read root AGENTS.md.
2. Review product requirements, architecture, roadmap and quality gates.
3. Check implementation tracker and active branch.
4. Follow .github/CONTRIBUTING.md.
5. Keep work atomic and attach test/benchmark evidence.

## Planned browser toolchain

Target stable Rust, wasm32-unknown-unknown, Trunk and Leptos CSR. Pin exact toolchain and commands after workspace bootstrap. Reference: https://book.leptos.dev/getting_started/index.html.

## First implementation objective

A clean clone should eventually support cargo fmt --all --check, cargo clippy --workspace --all-targets -- -D warnings, cargo test --workspace, trunk serve, and reproducible Pages/release workflows. These are future targets, not runnable in this documentation-only branch.
