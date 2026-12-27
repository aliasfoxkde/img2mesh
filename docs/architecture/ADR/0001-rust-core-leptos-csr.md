# ADR 0001: Rust Core and Leptos CSR Frontend

- Status: Accepted initial direction; validate with vertical slice.
- Date: 2026-12-27

## Context

The product needs browser app and lightweight local tools sharing project and processing semantics. Primary experience is browser-first CSR on static hosting.

## Decision

Use Rust for domain/core and target-compatible processing. Use Leptos CSR with Trunk as initial browser UI. Provide native CLI, optional Axum API and MCP stdio binaries over shared interfaces.

A small isolated JavaScript/TypeScript bridge is acceptable for rendering or ONNX Runtime Web where browser ecosystem support/performance is better. Domain state remains Rust-owned and structured.

## Consequences

Shared schemas can be tested native/WASM. CSR supports static hosting but marketing SEO and initial WASM size need attention. Native dependencies that do not compile to WASM stay behind target adapters. Revisit if prototypes prove a materially better choice.
