# Development

## Start here

Read root AGENTS.md and:
- docs/product/REQUIREMENTS.md
- docs/architecture/OVERVIEW.md
- docs/architecture/RECONSTRUCTION-PIPELINE.md
- docs/architecture/OUTPUT-REPRESENTATIONS.md
- docs/architecture/SINGLE-IMAGE-TO-3D.md
- docs/architecture/GEOREFERENCING.md
- docs/planning/ROADMAP.md
- docs/planning/QUALITY-GATES.md

## Model

Rust owns domain and reconstruction logic. Leptos CSR is the browser UI. CLI/API/MCP call shared project/use-case interfaces. Do not build a complete SfM engine before proving build, project schema and viewer.

## Contribution

Use atomic work, requirement IDs, tests/benchmarks, docs updates and license review. Never copy source code from reference projects or add unlicensed models/datasets.
