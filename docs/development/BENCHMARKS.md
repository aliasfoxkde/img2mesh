# Reproducible Core Benchmarks

`img2mesh bench` runs deterministic timing benchmarks over fixtures checked into the repository. Every benchmark exercises a pure core operation, so results are reproducible without network access, model downloads or proprietary data.

## Running

```bash
cargo run -p img2mesh-cli -- bench --iterations 100 --output bench_report.json
```

- `--fixtures` (default `examples`): root directory containing `fixtures/` and `masks/`.
- `--iterations` (default 100): timed runs per benchmark; one warmup run precedes them.
- `--output` (default `bench_report.json`): JSON report path.

The report is JSON with `schema_version`, `tool`, `version`, `iterations` and a `benchmarks` array. Each entry records `name`, `fixture`, `iterations`, `min_ms`, `mean_ms`, `max_ms` and operation-specific `stats` (counts, sizes). Timings vary per machine and load; the report structure and statistics are deterministic.

## Benchmarks

| Name | Fixture | Operation |
|---|---|---|
| `relief_extrude` | `examples/masks/rounded-object.json` | Deterministic silhouette extrusion to a triangle mesh |
| `glb_mesh_parse` | `examples/fixtures/tetrahedron.glb` | GLB mesh import |
| `ply_point_cloud_parse` | `examples/fixtures/point-grid.ply` | PLY point cloud import |
| `splat_ply_parse` | `examples/fixtures/splat-cluster.ply` | Gaussian splat PLY import |
| `model_package_validate` | (synthetic, in-memory) | Manifest validation plus SHA-256 file verification |

## Fixtures

All fixtures are checked in under `examples/`:

- `examples/fixtures/tetrahedron.glb` — minimal textured tetrahedron mesh.
- `examples/fixtures/point-grid.ply` — regular grid point cloud.
- `examples/fixtures/splat-cluster.ply` — small Gaussian splat cluster.
- `examples/masks/rounded-object.json` — 5 × 5 binary foreground mask.

Fixture provenance and licenses are recorded in `docs/LICENSE-AUDIT.md`. New fixtures must follow the same rules: redistributable, small, deterministic and documented.

## Scope and limits

These benchmarks measure core parsing and geometry operations only. They do not measure:

- Reconstruction quality (SfM, dense reconstruction, mesh generation) — those require image fixtures and ground truth; see `docs/planning/TEST-STRATEGY.md`.
- Browser/WASM performance — measure separately in the CSR application.
- Model inference — no model weights are checked in; inference benchmarks require a model package and a device.

When adding a benchmark, keep it deterministic (no randomness, no network, no clock-dependent input), record its statistics in the report, and document the fixture here.