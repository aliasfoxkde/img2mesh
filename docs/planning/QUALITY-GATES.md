# Quality Gates

## Before implementation
- Requirement ID and acceptance criteria exist.
- Architecture/ADR impact reviewed.
- Dependency, license, target support and data exposure assessed.
- Tests and benchmark datasets planned before algorithm changes.

## Every pull request
- Formatting/lint clean; no unexplained warnings.
- Unit and integration tests pass.
- Native and WASM targets compile for shared crates where applicable.
- Errors, cancellation and invalid input tested.
- User docs and Wiki source updated.
- No secrets/private media/unlicensed assets committed.
- No unrelated refactor or dead placeholder functionality.

## Compute changes
Record stage runtime, peak memory, CPU/GPU use and artifact size. Include machine/browser/backend/build flags/input dimensions. Validate output quality, not just completion. Compare with deterministic or bounded-tolerance fixtures. Test cancellation, resource-limit and recovery behavior.

## Geometry and photogrammetry
Track camera registration and reprojection; point-cloud completeness/accuracy/density/outliers/normals; mesh surface deviation/topology/texture; splat count/SH/appearance/frame time; and geospatial CRS/units/datum/control residuals.

## Security and governance
Fuzz parsers and archives. Bound files, decompression, recursion and allocations. Constrain MCP paths. Make remote transfer explicit. Keep secrets out of CSR. Keep AI geometry labeled/reversible. Review licenses for code, weights, datasets and assets.

## Release gate
Review workflows, compatibility, known limitations, checksums, license notices, migrations, accessibility, recovery and docs before stable release.
