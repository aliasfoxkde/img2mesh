# Milestones and Exit Criteria

| Milestone | Deliverable | Evidence required |
|---|---|---|
| M0 Foundation | Requirements, ADRs, docs/Wiki, CI and license policy | Review sign-off, docs check, dependency/source inventory |
| M1 App shell | Static CSR, landing/docs, responsive shell and viewer spike | Pages preview, UI tests, desktop/tablet/mobile review |
| M2 Projects | Schema, storage/recovery, intake and metadata | Round-trip, malformed archive, quota and recovery tests |
| M3 Import/view | Mesh/cloud/splat import and viewer | Format fixtures, browser matrix, memory benchmarks |
| M4 Browser SfM | Bounded sparse reconstruction | Known-pose fixture, reprojection/pose error and resource report |
| M5 Dense cloud/mesh | MVS, cloud filters and surface reconstruction | Completeness, accuracy, topology and export round-trip |
| M6 Image-to-3D | Relief and optional AI inference | Visible-view match, hidden-surface review, model license and device benchmarks |
| M7 Gaussian | Training adapter and splat interchange | View quality, PLY compatibility, compressed format checks |
| M8 Geospatial | Pose priors, GCP, CRS and export | Independent checkpoints, residuals and datum validation |
| M9 Developer interfaces | CLI/API/MCP | Contract, auth, sandbox and stable error tests |
| M10 Release | Packaging/docs/security/support | Reproducible builds, checksums, SBOM, release rehearsal |

Parallel work is permitted only where dependencies/contracts are approved. Incomplete milestones do not authorize claiming unsupported features.
