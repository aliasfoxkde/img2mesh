# Agent Handoff — img2mesh Foundation

## Mission

Implement img2mesh from this foundation: browser-first Rust/WASM toolkit with mesh, point-cloud and Gaussian-splat outputs, single-image 2.5D/AI generation, and optional drone/geospatial workflows.

## Read first

1. AGENTS.md
2. docs/product/REQUIREMENTS.md
3. docs/product/UX-UI-SPEC.md
4. docs/architecture/OVERVIEW.md
5. docs/architecture/RECONSTRUCTION-PIPELINE.md
6. docs/architecture/OUTPUT-REPRESENTATIONS.md
7. docs/architecture/SINGLE-IMAGE-TO-3D.md
8. docs/architecture/GEOREFERENCING.md
9. docs/architecture/RUNTIME-DEPLOYMENT.md
10. docs/research/RESEARCH-SUMMARY.md
11. docs/research/TECHNOLOGY-OPTIONS.md
12. docs/planning/ROADMAP.md
13. docs/planning/QUALITY-GATES.md

## First task

Complete Phase 0 architecture validation and create a minimal compiling Rust workspace plus Leptos CSR app shell. Prove target/dependency boundaries before adding a large crate graph. Then implement landing/docs/app shell and a viewer spike.

## Non-negotiables

- Meshes, point clouds and Gaussian splats are separate typed artifacts.
- Single-image generated back/sides/top/bottom are inferred and explicitly labeled.
- Browser CSR on GitHub Pages is baseline; no mandatory backend.
- Heavy MVS and splat training may use optional native/remote workers.
- Preserve raw EXIF/XMP; drone pose carries source/accuracy/datum.
- Never silently upload media or hide resource limits.
- No AI geometry presented as measured reconstruction.
- Keep docs, tests, benchmarks, license review and tracker current.
- Do not claim planned features are implemented.

## Delivery

Work phase-by-phase with atomic PRs. Report files changed, requirement IDs, tests/benchmarks, known limitations and next task.
