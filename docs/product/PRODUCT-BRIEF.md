# Product Brief

## Product

img2mesh is a free, open-source photogrammetry and 3D reconstruction toolkit. It provides a browser workspace and reusable Rust tooling to turn multi-view photographs into 3D assets without a proprietary cloud account. A separate Image-to-3D path generates a plausible complete object from one image.

## Problem and value

Reconstruction workflows are fragmented across capture utilities, desktop apps, CLI engines, hosted services, geometry editors and viewers. img2mesh aims to combine guided capture, diagnostics, representation-aware outputs and multiple execution modes while preserving local ownership and professional control.

## Intended users

- Creators scanning objects, props, artwork, rooms and environments.
- 3D artists working with meshes, textures, point clouds and splats.
- Drone operators and survey/mapping teams needing capture metadata/georeferencing.
- Developers needing a library, CLI, HTTP API or MCP interface.
- Educators and researchers exploring 3D vision/reconstruction.

## Principles

1. Local-first: media is not transmitted unless the user explicitly starts a remote action.
2. Honest compute: show resource requirements and backend support before a job.
3. Representation-aware: mesh, cloud and splat have distinct schemas and tools.
4. Evidence before synthesis: multi-view geometry is the measured baseline; AI completion is optional and marked.
5. Progressive complexity: guided defaults, advanced controls when requested.
6. Metadata preservation: retain raw EXIF/XMP/telemetry with normalized fields.
7. Geospatial rigor: CRS, units, altitude datum, pose convention and accuracy are explicit.
8. Reproducibility: record settings, engine/model versions, source hashes and history.
9. Portable assets: prioritize open formats and round-trip validation.
10. Honest single-view inference: hidden surfaces are plausible predictions, not observations.

## Non-goals for initial release

No guarantee of full COLMAP/Meshroom browser parity; no guarantee on reflective/transparent/textureless/moving subjects; no mandatory accounts/cloud; no general-purpose DCC; no survey-grade claim from consumer GPS; no AI geometry described as measured; no unlicensed models/datasets.

## Success measures

Users can create projects, inspect capture feedback, run supported pipelines, view/export assets, reopen projects and recover checkpoints. Mesh/cloud/splat imports work independently of reconstruction support. Single-image users can create relief without AI and optionally generate complete inferred objects. Device limits and data transfer are visible. Quality, accuracy, resource use and performance are measured against versioned fixtures.
