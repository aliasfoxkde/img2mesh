# Getting Started

## Current availability

The repository is currently establishing architecture, requirements and roadmap. The app, reconstruction engine, CLI, HTTP API and MCP server are not implemented yet.

## Planned multi-view workflow

1. Create a project.
2. Add overlapping photographs or selected video frames.
3. Review capture quality and metadata.
4. Choose point cloud, mesh and/or Gaussian-splat outputs.
5. Select a supported execution mode.
6. Run reconstruction and inspect each stage.
7. Review output quality and export.

## Single-image workflow

Add one image, choose deterministic relief or AI full-object generation, review/download an optional model and rotate the generated result. AI predicts unseen surfaces; it does not measure them.

## Execution modes

Browser CSR/WASM for supported local tasks; native CLI/local service for larger jobs; optional remote worker after explicit data-transfer consent.

## Requirements

The baseline browser needs WebAssembly and WebGL2. WebGPU, shared-memory threads and specific codecs are optional and feature-detected. Exact minimum versions will be published after testing.
