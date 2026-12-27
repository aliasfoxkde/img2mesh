# Architecture Overview

## Goals

- Keep reconstruction/domain logic independent of UI framework.
- Reuse project, metadata, format and runtime contracts across WASM/native.
- Model meshes, point clouds and Gaussian splat scenes as distinct artifacts.
- Keep browser CSR useful without a server.
- Gate acceleration and AI behind capability/provider interfaces.
- Make expensive stages observable, cancellable and resource-bounded.
- Support portable projects, schema migration and geospatial provenance.

## Logical layers

~~~text
┌──────────────────────────── Interfaces ──────────────────────────────┐
│ Leptos CSR app │ CLI │ HTTP API │ MCP stdio │ optional worker service│
└───────────────────────────────┬──────────────────────────────────────┘
                                │ use cases / job contracts
┌───────────────────────────────▼──────────────────────────────────────┐
│ Application: project lifecycle, pipeline, jobs, progress,           │
│ cancellation, capability routing, budgets and provenance             │
└───────────────────────────────┬──────────────────────────────────────┘
                                │
┌───────────────────────────────▼──────────────────────────────────────┐
│ Domain: Project, CaptureMetadata, Camera, Pose, ControlPoint,         │
│ PointCloud, Mesh, GaussianSplatScene, Transform, Artifact, Stage      │
└───────────────────────────────┬──────────────────────────────────────┘
                                │
┌──────────────────────────────────────────────────────────────────────┐
│ Engines/adapters: SfM, MVS, cloud processing, meshing, splat training,│
│ single-image inference, codecs, EXIF/XMP, geospatial, AI and viewer   │
└──────────────────────────────────────────────────────────────────────┘
                                │
                  browser WASM / native / remote compute
~~~

## Proposed workspace boundaries

Crate names/splits remain subject to ADRs and target compile tests. Prefer few useful crates; split when dependency isolation, target support or independent testing justifies it.

| Crate | Responsibility |
|---|---|
| img2mesh-domain | Project, capture metadata, camera/pose, control points, artifacts and geometry types |
| img2mesh-core | Target-neutral algorithms, validation and shared orchestration |
| img2mesh-formats | Import/export adapters and format registry |
| img2mesh-sfm | Feature extraction/matching, geometric verification, camera solve and bundle adjustment |
| img2mesh-mvs | Depth estimation, filtering, fusion and dense points |
| img2mesh-pointcloud | Point attributes, filters, normals, sampling, georeferencing and LOD |
| img2mesh-mesh | Surface reconstruction, topology, cleanup, decimation and textures |
| img2mesh-splat | Gaussian parameters, editing, optimizer interface and formats |
| img2mesh-image3d | Deterministic 2.5D and AI model adapters for single-image generation |
| img2mesh-geospatial | CRS, coordinate frames, telemetry joins and survey control |
| img2mesh-runtime | Backends, job state, progress, cancellation and resource budgets |
| img2mesh-web | Leptos CSR, browser storage, worker coordination and app state |
| img2mesh-viewer | Viewer adapters for mesh/cloud/cameras/splats |
| img2mesh-cli | Native CLI |
| img2mesh-server | Optional Axum HTTP control plane |
| img2mesh-mcp | Optional MCP stdio server |

Do not create every crate before its dependency graph and target boundaries are proven. Start with a compiling workspace and split when justified.

## Dependency direction

Domain types must not depend on Leptos, Axum, MCP SDKs, GPU runtimes or vendor AI clients. Adapters translate external formats/backend results into validated domain types. Interfaces depend on application use cases, not internal algorithms.

## Target split

- **Target-neutral:** schemas, transforms, metadata, validation, geometry containers and portable algorithms.
- **WASM:** media preprocessing, supported reconstruction, image-to-3D inference, import/export, viewer coordination and browser storage.
- **Native:** parallel execution, larger memory, local files, GPU and external engine adapters.
- **Remote:** API/job controller and dedicated CPU/GPU workers, separate from static frontend.

## Project model

A project contains a versioned manifest plus content-addressed sources and derived artifacts. Each artifact records type, schema, producer/version, input references, settings hash, coordinate frame, units, bounds, counts, time and provenance. Large arrays/binaries live in chunks/files, not the manifest.

## Coordinate policy

Choose a project right-handed frame, up axis, camera convention, length unit and transform representation before geometry code. Imported formats normalize at adapter boundaries or retain explicit transforms. Geospatial coordinates use declared CRS and a numerically stable local frame.

## Errors and events

Typed errors distinguish invalid input, unsupported feature/format, insufficient data, numerical failure, resource limit, backend unavailable, cancellation, IO and internal failure. Stage events include stable ID, status, progress, timing and diagnostics. Do not leak source paths/private image metadata in telemetry.
