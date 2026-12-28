# ADR 0005: Isolate the 3D Viewer Behind a Browser Adapter

- **Status:** Proposed
- **Date:** 2026-12-27

## Context

img2mesh is Rust/Leptos CSR, but high-performance browser 3D rendering and format decoding are served by a mature JavaScript/WebGPU/WebGL ecosystem. Reimplementing GPU renderer stacks in Rust/WASM would add substantial risk and would not improve the product boundary.

Meshes, point clouds and Gaussian splats also require different render algorithms. A single generic point renderer would not be correct for all three.

## Decision

Keep Leptos as the application control plane. Introduce a narrow typed viewer adapter for canvas creation, camera/scene state, representation loading, rendering settings and events. Start technical prototypes with Three.js `WebGPURenderer` and its available WebGL2 fallback for supported workloads. Evaluate a dedicated Gaussian-splat adapter such as VLAM/PlayCanvas tooling separately.

Do not approve a viewer dependency until an implementation spike validates supported formats, mobile behavior, accessibility, bundle size, load latency, frame time, memory use, license and security.

## Consequences

- Rust remains the source of truth for project, artifact, workflow and processing contracts.
- JavaScript remains limited to browser APIs and GPU/viewer duties.
- The app can replace a renderer without rewriting project state or processing pipelines.
- Mesh/cloud/splat adapters can have different implementations and test fixtures.
- Browser WebGPU is optional; a usable viewer path must be tested on representative WebGL2-capable browsers.
