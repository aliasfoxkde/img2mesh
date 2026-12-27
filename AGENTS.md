# Agent Instructions

## Mission

Build img2mesh as a free, open-source, browser-first photogrammetry toolkit with reusable Rust components and three first-class output families: meshes, point clouds and Gaussian splats. Preserve general object/scene reconstruction while adding single-image generation and optional drone/geospatial workflows.

## Source of truth

1. Product requirements: docs/product/REQUIREMENTS.md
2. Architecture and ADRs: docs/architecture/
3. UX contract: docs/product/UX-UI-SPEC.md
4. Roadmap/status: docs/planning/
5. Research: docs/research/
6. User-facing Wiki source: docs/wiki/

If sources conflict, document the discrepancy and propose an ADR or requirement update.

## Engineering rules

- Plan/document before substantial implementation; use atomic tasks.
- Keep project/domain/processing logic in Rust; framework/browser bindings at application boundaries.
- Browser CSR is default. No mandatory server, account, telemetry or cloud upload.
- Mesh, point cloud and Gaussian splat are distinct typed artifacts.
- Preserve original media and raw EXIF/XMP; retain unknown metadata.
- Single-image outputs distinguish inferred geometry from multi-view reconstruction.
- GPS/RTK/PPK, camera angles and GCPs are observations with source and accuracy, not automatically ground truth.
- Keep coordinate frames, units, altitude datums and camera/body/optical conventions explicit.
- Never block UI with reconstruction/inference; use workers, chunking, streaming or local/remote backend.
- Settings must be explicit and serializable. Avoid hidden mutable state and side effects.
- Long jobs need progress, cancellation semantics, resource budgets, checkpoints and safe partial-output handling.
- AI is opt-in, provider-configured, provenance-aware and non-destructive. Label inferred geometry.
- Never put provider credentials in browser bundles or committed config.
- Review every dependency, algorithm, model, codec, dataset and asset license.
- Reference repositories inform design; do not copy source or proprietary data.
- Avoid placeholders, dead code and unrelated broad refactors.

## Required workflow

1. Read requirements, architecture, roadmap and known limitations.
2. Audit current code/branch before changes.
3. Update plan and tests for the task.
4. Implement the smallest coherent vertical slice.
5. Run format, lint, unit/integration, native/WASM and fixture tests.
6. Benchmark runtime, memory, model download and quality for compute/inference changes.
7. Update user docs, Wiki sources, changelog and tracker.
8. Report changed files, requirements, tests/evidence, gaps and next task.

## Definition of done

Compilation alone is insufficient. Meet acceptance criteria, handle failure paths, preserve project compatibility, maintain accessibility, explain warnings, record license provenance and document measured limits.
