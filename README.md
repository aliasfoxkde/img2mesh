# img2mesh

**Free, open-source photogrammetry and 3D reconstruction in your browser.**

img2mesh is a browser-first 3D reconstruction toolkit built around a reusable Rust foundation. It is designed to turn overlapping photographs into inspectable 3D assets with three first-class output families: **meshes, point clouds and 3D Gaussian splats**. A separate Image-to-3D workflow will infer a complete plausible object from one image.

> **Status: foundation / research phase.** This branch establishes product definition, architecture, research, roadmap, development guidance and Wiki source pages. The reconstruction engine and runnable application have not yet been implemented. Planned capabilities are not shipped features.

## Product direction

- Browser-first CSR: Rust + WebAssembly (WASM), Leptos CSR and static hosting.
- Local-first: source media stays on-device unless the user explicitly chooses remote processing.
- Three distinct output paths: mesh, point cloud and Gaussian splat, each with its own model, processing, viewer and export semantics.
- Shared Rust foundation for browser, CLI, API and MCP interfaces.
- Multiple execution profiles: browser WASM, native local binaries and optional remote CPU/GPU workers.
- Optional AI with visible provenance; inferred geometry is never presented as measured reconstruction.
- Professional workflow: capture QA, stage diagnostics, checkpoints, reproducible settings and open formats.

Not every advanced algorithm can run efficiently in every browser. GitHub Pages must work without cross-origin-isolated threads or WebGPU. Advanced MVS, single-image generation and Gaussian training may use optional local or remote compute.

## Planned capabilities

| Area | Direction |
|---|---|
| Capture intake | Images, folders, ZIPs, selected video frames, EXIF/XMP and optional flight telemetry |
| Capture QA | Blur/exposure, duplicates, overlap/coverage, camera grouping, GPS/pose review |
| Sparse reconstruction | Feature extraction/matching, geometric verification, camera calibration, SfM and bundle adjustment |
| Dense reconstruction | MVS depth maps, filtering, fusion and dense point clouds |
| Point clouds | Color, normals, confidence, georeferencing, filtering, cropping, downsampling, LOD and export |
| Meshes | Surface reconstruction, topology diagnostics, cleanup, decimation, UVs, materials and texturing |
| Gaussian splats | Camera-pose-conditioned optimization, rendering, culling, cleanup, compression and export |
| Single-image 3D | Deterministic silhouette extrusion/relief, optional AI image-to-mesh, future multi-view generation |
| Drone/geospatial | Flight metadata, RTK/GCP pose priors, CRS, georeferenced outputs, later orthomosaic/terrain |
| AI assistance | Segmentation, masks, image diagnostics, semantic labeling and proposed repairs |
| Delivery | Browser CSR, CLI, optional HTTP API, MCP server, local compute and remote workers |

See [Product Requirements](docs/product/REQUIREMENTS.md).

## Three first-class 3D outputs

- **Meshes:** vertices, faces, normals, optional UVs/materials/textures. Planned interchange: GLB/glTF, OBJ/MTL, PLY and STL.
- **Point clouds:** unstructured 3D samples with optional color, normals, confidence and provenance. PLY is the first target; PCD and LAS/LAZ are candidates.
- **Gaussian splats:** oriented anisotropic Gaussian primitives with opacity, appearance and optional spherical harmonics. Gaussian PLY is the initial interchange baseline; SOG, SPZ and glTF Gaussian-splat extension support are evaluated separately.

They share source images, camera calibration, transforms and provenance, but are not interchangeable. A point cloud is a valid deliverable; a mesh is not merely a point-cloud display mode; a Gaussian splat is not a mesh.

## Single-image to 3D

A separate Image-to-3D workflow accepts one image and aims to produce a complete object, including plausible unseen sides, back, top and bottom. It offers:
1. **Deterministic 2.5D:** mask-based silhouette extrusion and relief. Useful without AI, but not a reconstruction of hidden surfaces.
2. **On-device generative 3D:** optional lazy-loaded model, initially evaluate TripoSR exported to ONNX with ONNX Runtime Web/WebGPU.
3. **Higher-quality local/remote generation:** optional adapters for larger models, with explicit resource and data-transfer disclosure.

A single image does not uniquely determine hidden geometry. The model uses learned shape priors to synthesize plausible completion. Users may supply category, prompt, mask, symmetry hint or reference images to constrain inference. The generated hidden surfaces are marked as inferred. See [Single-Image to 3D](docs/architecture/SINGLE-IMAGE-TO-3D.md).

## Drone and geospatial support

An optional capture metadata layer preserves GPS and accuracy, altitude and vertical datum, capture timestamps, camera make/model/serial, focal length, gimbal/IMU orientation, camera streams, RTK/PPK fixes and GCPs. These values are pose priors and geospatial references with explicit source/accuracy—not unquestioned ground truth.

The plan draws on patterns from the owner's private [Drone-Flight-Data-Processing](https://github.com/aliasfoxkde/Drone-Flight-Data-Processing) repository: EXIF/XMP retention, frame telemetry, image-to-position joins, QA, camera-stream separation, resource-aware processing and geospatial validation. No code, credentials, datasets or vendor integrations are copied. See [Drone/Geospatial](docs/architecture/GEOREFERENCING.md).

## Architecture and deployment

The intended architecture is a Rust workspace with dependency-light domain/core, target-specific reconstruction adapters, Leptos CSR UI and separate native binaries.

- **GitHub Pages:** canonical static CSR app; no SSR, server APIs or threaded WASM dependency.
- **Cloudflare Pages:** optional static deployment with response headers and cross-origin isolation where all resources comply.
- **Vercel or similar:** optional SSR for marketing/docs if discoverability justifies it; editor remains CSR.
- **Native local runtime:** CLI and optional loopback HTTP service for larger jobs and local acceleration.
- **Remote compute:** opt-in API and queued CPU/GPU workers.

Empty, non-compiling placeholder crates are intentionally not added during this documentation-only foundation phase.

## Documentation

- [Documentation index](docs/README.md)
- [Product brief](docs/product/PRODUCT-BRIEF.md)
- [Requirements](docs/product/REQUIREMENTS.md)
- [User journeys](docs/product/USER-JOURNEYS.md)
- [UX/UI specification](docs/product/UX-UI-SPEC.md)
- [Architecture overview](docs/architecture/OVERVIEW.md)
- [Reconstruction pipeline](docs/architecture/RECONSTRUCTION-PIPELINE.md)
- [Output representations](docs/architecture/OUTPUT-REPRESENTATIONS.md)
- [Single-image to 3D](docs/architecture/SINGLE-IMAGE-TO-3D.md)
- [Drone/geospatial integration](docs/architecture/GEOREFERENCING.md)
- [Research summary](docs/research/RESEARCH-SUMMARY.md)
- [Technology evaluation](docs/research/TECHNOLOGY-OPTIONS.md)
- [Roadmap](docs/planning/ROADMAP.md)
- [Agent handoff](docs/planning/AGENT-HANDOFF.md)
- [Wiki sources](docs/wiki/README.md)

Repository docs are the source of truth. Wiki pages are user-facing mirrors.

## First implementation sequence

1. Confirm project/data contracts, output representations, coordinate policy and ADRs.
2. Build a minimal compilable Rust workspace and Leptos CSR shell.
3. Implement marketing/docs, responsive workspace and multi-representation viewer spike.
4. Establish project lifecycle, storage, safe media intake, metadata and import/export contracts.
5. Prove bounded browser SfM on versioned fixtures.
6. Add dense cloud reconstruction and a validated mesh path.
7. Prototype deterministic relief, then TripoSR browser ONNX inference.
8. Add Gaussian-splat import/view/export and native/remote optimization.
9. Add CLI, API, MCP, AI, release automation and hardening.

No feature is complete without acceptance tests, benchmark evidence, license review, updated docs and stated limitations.

## License

The project is intended to use MIT for original code/docs. Third-party code, model weights, sample datasets, fonts and assets retain their own licenses and attribution obligations.
