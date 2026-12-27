# Product Requirements

Planned items are not claims of implementation. Implementation tasks reference IDs and attach test evidence.

## P0 — Foundation
| ID | Requirement | Acceptance |
|---|---|---|
| BASE-01 | Browser CSR | Static app works without SSR/API. |
| BASE-02 | Shared Rust domain/core | Native/WASM share project and geometry contracts where feasible. |
| BASE-03 | Three typed outputs | Mesh/cloud/splat have distinct metadata, operations, viewers and exporters. |
| BASE-04 | Project schema | Versioned manifest/assets/artifacts save, reopen and migrate. |
| BASE-05 | Governance | Docs, Wiki source, issue forms, policies and CI exist. |
| BASE-06 | License provenance | Third-party code/models/data/assets tracked separately. |
| BASE-07 | Provenance | Artifacts record source, engine/model/version and measured/inferred status. |

## P1 — Browser workspace
| ID | Requirement | Acceptance |
|---|---|---|
| APP-01 | Project lifecycle | Create/open/rename/duplicate/save/close/recover. |
| APP-02 | Media intake | Images, folders where allowed, ZIP, video frames and telemetry sidecars. |
| APP-03 | Validation | Malformed/unsupported files, dimensions, duplicates, blur/exposure and metadata. |
| APP-04 | Capture guide | Overlap, viewpoint, lighting, baseline, scale and known failures. |
| APP-05 | Capability detection | WASM, WebGL2, WebGPU, memory/thread, storage and backend capabilities. |
| APP-06 | Jobs | Progress, cancellation where possible, diagnostics and safe partial outputs. |
| APP-07 | Viewer | Cameras, sparse/dense clouds, meshes and splats with per-type controls. |
| APP-08 | Responsive | Core workflows on desktop/tablet/mobile; heavy tasks gated. |

## P2 — Capture metadata
| ID | Requirement | Acceptance |
|---|---|---|
| CAP-01 | EXIF | Camera/lens, dimensions, focal length, orientation, time and GPS. |
| CAP-02 | XMP | Preserve raw attributes; normalize known vendor fields. |
| CAP-03 | Telemetry join | Associate by identity/time with confidence and audit. |
| CAP-04 | Camera streams | Group camera serial/lens streams; no silent mixing. |
| CAP-05 | Pose metadata | GPS, altitude datum, yaw/pitch/roll, gimbal and uncertainty separate from solved pose. |
| CAP-06 | CRS | Coordinate reference, units and vertical datum. |
| CAP-07 | Survey control | GCP/RTK/PPK input with accuracy and residuals. |
| CAP-08 | QA | Per-image and coverage diagnostics. |

## P3 — Photogrammetry
| ID | Requirement | Acceptance |
|---|---|---|
| GEO-01 | Feature extraction | Versioned detectors/descriptors with fixture tests. |
| GEO-02 | Matching | Exhaustive/sequential/retrieval strategies by dataset size. |
| GEO-03 | Verification | Robust outlier rejection and inlier stats. |
| GEO-04 | Sparse SfM | Camera solve and sparse points with reprojection diagnostics. |
| GEO-05 | Bundle adjustment | Refinement with convergence/residual reports. |
| GEO-06 | Dense MVS | Depth estimation/filter/fusion where backend supports. |
| GEO-07 | Checkpoints | Recoverable, version-validated stage artifacts. |

## P4 — Point clouds
| ID | Requirement | Acceptance |
|---|---|---|
| PC-01 | Attributes | Position, color, normals, confidence, class and provenance. |
| PC-02 | Editing | Crop, transform, outlier filters, voxel sampling and LOD. |
| PC-03 | Export | PLY first; PCD/LAS/LAZ after CRS/attribute review. |
| PC-04 | Large data | Chunking/streaming and LOD. |
| PC-05 | Georeference | Preserve CRS, units, origin and height datum. |

## P5 — Mesh
| ID | Requirement | Acceptance |
|---|---|---|
| MESH-01 | Surface reconstruction | Documented point-to-surface method and input requirements. |
| MESH-02 | Cleanup | Diagnose invalid/degenerate/non-manifold geometry non-destructively. |
| MESH-03 | Texturing | Image-to-surface provenance, UV and bake phase. |
| MESH-04 | Optimization | Decimation/smoothing with before/after metrics/history. |
| MESH-05 | Export | GLB/glTF, OBJ/MTL, PLY, STL compatibility reporting. |
| MESH-06 | Geospatial | Separate world transform to preserve local vertex precision. |

## P6 — Gaussian splats
| ID | Requirement | Acceptance |
|---|---|---|
| GS-01 | Model | Means, scales/covariance, rotation, opacity, color, SH. |
| GS-02 | Training | Initialize from cameras/sparse points and optimize views. |
| GS-03 | Viewer | Correct renderer with WebGPU/WebGL capability policy. |
| GS-04 | Editing | Cull/crop/transform/color/opacity/reduce preserving fields. |
| GS-05 | Formats | Gaussian PLY baseline; SOG/SPZ/glTF extension tested. |
| GS-06 | Provenance | Imported/reconstructed/optimized/inferred distinctions. |

## P7 — Single-image 3D
| ID | Requirement | Acceptance |
|---|---|---|
| IMG3D-01 | Deterministic 2.5D | Masked silhouette extrusion/relief without model; disclose unseen surfaces are absent/artist-defined. |
| IMG3D-02 | Full inferred object | Generate plausible sides/back/top/bottom using learned priors; mark hidden geometry inferred. |
| IMG3D-03 | Browser inference | Optional lazy-loaded/cached model with size/runtime disclosure and capability gate. |
| IMG3D-04 | Conditioning | Category/prompt, mask, symmetry hint and optional references where model supports. |
| IMG3D-05 | Editing/export | Preview, rotate, regenerate, edit and export mesh; cloud/splat derivation only if validated. |
| IMG3D-06 | Provenance | Store model/license/version, weights hash, source, prompt/settings and backend. |

## P8 — Geospatial/mapping
| ID | Requirement | Acceptance |
|---|---|---|
| GEOREF-01 | Flight path | Time-ordered camera positions/headings and photo associations. |
| GEOREF-02 | Pose priors | Weighted GPS/IMU priors with accuracy/residuals. |
| GEOREF-03 | GCP | Image associations and CRS residuals. |
| GEOREF-04 | Ortho/terrain | Optional orthomosaic, DSM/DTM and GIS tiles. |
| GEOREF-05 | Survey QA | Datum, accuracy, control residuals and warnings. |

## P9 — Delivery
| ID | Requirement | Acceptance |
|---|---|---|
| CLI-01 | Native CLI | Inspect/import/reconstruct/resume/validate/export; stable JSON and exit codes. |
| API-01 | HTTP API | Versioned project/job endpoints, limits, progress, cancellation and result links. |
| MCP-01 | MCP | Stdio tools with explicit filesystem scope. |
| API-02 | Remote compute | Optional only; explicit consent, disclosure, auth and retention. |

## P10 — AI assistance
| ID | Requirement | Acceptance |
|---|---|---|
| AI-01 | Provider interface | Local/remote capabilities, limits, version and location. |
| AI-02 | Image assistance | Segmentation, blur/exposure QA and object isolation. |
| AI-03 | Geometry assistance | Semantic labels/repair proposals, labeled and undoable. |
| AI-04 | Data governance | Per-action transfer disclosure; no browser secrets. |

## Quality requirements

Deterministic fixtures cover geometry, coordinate math, formats and failures. Performance records stage time, WASM heap, native RSS, GPU memory, frame time and artifact size. Reliability covers cancellation, checkpointing, resource bounds and recovery. Accessibility targets WCAG 2.2 AA for chrome. Security includes parser/archive bounds, MCP confinement and no frontend secrets. Support matrices list browser/backend/format limitations.
