# img2mesh

**Free, open-source photogrammetry and 3D reconstruction in your browser.**

img2mesh is a browser-first toolkit for turning photographs into inspectable 3D assets. Its three primary outputs are **triangle meshes, point clouds and 3D Gaussian splats**. It also plans a separate **single-image-to-3D** workflow that uses learned shape priors to infer plausible unseen geometry — including the back, sides, top and bottom — from one image.

> **Status: working foundation, not a photogrammetry release.** The workspace now contains project persistence (IndexedDB/OPFS), image ingestion with raw EXIF/XMP retention, a Three.js viewer for meshes, point clouds and Gaussian splats, a genuine reconstruction pipeline (capture QA, SfM, dense reconstruction, mesh generation), mesh decimation and a durable job queue. Single-image AI inference remains at the contract/evaluation-harness stage pending model runtimes. See the implementation tracker for per-area status, evidence and known limitations.

## Product principles

- **Browser-first CSR:** Rust + WebAssembly and static hosting. No account or backend is required for the intended local workflow.
- **Local by default:** source media is not uploaded unless the user explicitly selects a remote-processing operation.
- **Three distinct 3D representations:** mesh, point-cloud and Gaussian-splat artifacts have separate schemas, renderers and format adapters.
- **One shared Rust foundation:** domain contracts and use cases are reused by the browser, CLI, local API and MCP.
- **Optional compute:** browser WASM for bounded workloads; native local binaries or remote workers for heavier jobs.
- **Honest provenance:** measured multi-view reconstruction, single-image inference, generated content and manual edits remain distinguishable.
- **Engineering evidence:** no feature is marked complete without acceptance tests, quality fixtures, performance/memory evidence and a license review.

## Current implementation

| Component | Current state |
|---|---|
| Rust workspace | Starter workspace with core, web, CLI, server and MCP packages |
| Core domain | Versioned project manifest, capture/artifact records, three output kinds and validation |
| CLI | 21 commands: project init/validate, image segmentation, capture QA, SfM, dense reconstruction, mesh generation, mesh decimation, artifact export, splat/LAS/CRS/model-package validation, model evaluation, georeferencing, benchmarks and job worker/queue |
| HTTP API | Loopback health/capability, relief/splat/CRS validation endpoints and a durable job queue (submit/status/list/cancel/artifact) |
| MCP | Capability discovery, manifest validation, mask extrusion, CRS validation, project inspect/export and job tools over stdio |
| Browser UI | Leptos CSR landing page, offline docs reader, Studio with 3D viewer (mesh/cloud/splat), reconstruction pipeline, OPFS/IndexedDB persistence and relief tool |
| Persistent projects | Implemented: IndexedDB project save/reopen/delete and OPFS content-hash asset storage |
| Image decoding / EXIF / XMP | Implemented: safe JPEG/PNG/WebP decode, raw EXIF/XMP preservation and normalized capture metadata |
| 3D import / renderer | Implemented: Three.js viewer with mesh/point-cloud/splat loaders, dedicated splat renderer and OBJ material application |
| SfM / MVS / surface reconstruction | Implemented: FAST-12/ORB SfM with RANSAC and bundle adjustment, dense reconstruction and Delaunay-based mesh generation (Poisson/ball-pivoting/alpha-shapes) |
| Single-image AI inference | Contract types, model-package validation, component registry and provenance recording implemented; browser inference planned |
| Gaussian splat optimization/training | Planned: native/remote first; browser training separately researched |

The Studio imports capture images and model/mesh files, runs the reconstruction pipeline locally and renders results in the 3D viewer. The relief tool accepts a user-provided binary mask (or segments a source image locally into one), runs the shared Rust/WASM extrusion core, shows a bounded projected preview with yaw control and downloads the full OBJ; it produces 2.5D derived geometry and does not infer hidden surfaces.

## Three first-class outputs

| Representation | Data model | Initial interchange targets |
|---|---|---|
| **Meshes** | Vertices, indexed faces, normals, UVs, materials and textures | GLB/glTF, OBJ/MTL, PLY, STL |
| **Point clouds** | XYZ samples with optional RGB, normals, confidence, classes and CRS | PLY, XYZ, PCD; LAS/LAZ after geospatial support |
| **Gaussian splats** | Mean, anisotropic scale/covariance, orientation, opacity, color and optional spherical harmonics | Gaussian PLY, SOG, SPZ, SPLAT/KSPLAT and evaluated glTF support |

These formats are not interchangeable. A point cloud is a valid output, a mesh has explicit surface topology, and a Gaussian-splat scene represents view-dependent radiance. Conversion must be explicit and disclose data loss.

## Single-image to 3D

A single image cannot uniquely determine hidden geometry. The Image-to-3D workflow is intended to synthesize plausible missing surfaces using learned priors, rather than pretending those surfaces were measured.

Planned modes:

1. **Deterministic relief:** mask-based extrusion and depth relief. Runs without a generative model, but is not full hidden-surface reconstruction.
2. **On-device generative inference:** optional, lazy-loaded model; TripoSR ONNX/WebGPU is the first browser proof candidate.
3. **Higher-quality local or remote models:** adapters for larger models such as TripoSG or TRELLIS.2, selected according to device resources and license terms.

Generated artifacts will record the model/package hash, runtime, seed/settings and inference provenance. The UI should label the result as inferred and let users provide category, prompt, mask, symmetry and reference-image hints.

See [Single-Image to 3D](docs/architecture/SINGLE-IMAGE-TO-3D.md) and [AI model runtime](docs/architecture/AI-MODEL-RUNTIME.md).

## Quick start

### Requirements

- Rust stable toolchain (see `rust-toolchain.toml`).
- `wasm32-unknown-unknown` target for the browser app.
- Trunk for the CSR development server/build.
- Git and a current browser for the UI.

### Build the workspace

```bash
rustup show
rustup target add wasm32-unknown-unknown
cargo fmt --all -- --check
cargo test --workspace --exclude img2mesh-web
cargo check -p img2mesh-web --target wasm32-unknown-unknown
cargo build --workspace --exclude img2mesh-web
```

### Run the browser app

```bash
cargo install trunk
cd crates/web
trunk serve
```

Open the local URL printed by Trunk. The current application is a UI foundation; photogrammetry and 3D viewing are not yet connected.

### CLI

```bash
# Print implemented and planned runtime capabilities.
cargo run -p img2mesh-cli -- capabilities

# Create a project manifest.
cargo run -p img2mesh-cli -- init --name "My first capture" --output project.img2mesh.json

# Validate a manifest.
cargo run -p img2mesh-cli -- validate project.img2mesh.json

# Generate a deterministic 2.5D OBJ relief from a confirmed binary mask.
cargo run -p img2mesh-cli -- relief --mask examples/masks/rounded-object.json --depth 0.2 --output relief.obj
```

### Optional local HTTP API

```bash
cargo run -p img2mesh-server
curl http://127.0.0.1:8787/health
curl http://127.0.0.1:8787/api/v1/capabilities
```

The starter server binds to loopback only. It exposes a bounded deterministic silhouette-extrusion endpoint; it is not a public production API and does not yet dispatch SfM/MVS or AI jobs.

### MCP

```bash
cargo run -p img2mesh-mcp
```

Configure the binary as an MCP stdio server in your MCP client. The current tools expose capability discovery, project-manifest validation and bounded deterministic silhouette extrusion.

## Architecture

- [Architecture overview](docs/architecture/OVERVIEW.md)
- [Reconstruction pipeline](docs/architecture/RECONSTRUCTION-PIPELINE.md)
- [Output representations](docs/architecture/OUTPUT-REPRESENTATIONS.md)
- [Viewer integration](docs/architecture/VIEWER-INTEGRATION.md)
- [AI model runtime and packaging](docs/architecture/AI-MODEL-RUNTIME.md)
- [Single-image-to-3D](docs/architecture/SINGLE-IMAGE-TO-3D.md)
- [Geospatial and drone capture](docs/architecture/GEOREFERENCING.md)
- [Runtime/deployment](docs/architecture/RUNTIME-DEPLOYMENT.md)

The workspace starts deliberately small. Additional algorithm crates should be split only when target-specific dependencies, testing or ownership justify it; do not create dozens of empty crates up front.

## Research references

- [Lux3D technical review](docs/research/LUX3D-TECHNICAL-REVIEW.md) — model contracts, canonical weight packages, precision parity, GPU capability and geometry pipeline lessons.
- [Research summary](docs/research/RESEARCH-SUMMARY.md)
- [Technology options](docs/research/TECHNOLOGY-OPTIONS.md)
- [Research references](docs/research/REFERENCES.md)

The private [Drone-Flight-Data-Processing](https://github.com/aliasfoxkde/Drone-Flight-Data-Processing) project informed the optional drone/geospatial design: raw EXIF/XMP retention, frame telemetry joins, camera-stream grouping, QA and explicit coordinate/accuracy metadata. No code, credentials or datasets are copied.

## Development, CI and deployment

- [Getting started](docs/development/GETTING-STARTED.md)
- [Local setup](docs/development/LOCAL-SETUP.md)
- [Build and deploy](docs/development/BUILD-AND-DEPLOY.md)
- [CLI, API and MCP](docs/development/CLI-API-MCP.md)
- [Implementation tracker](docs/planning/IMPLEMENTATION-TRACKER.md)
- [Roadmap](docs/planning/ROADMAP.md)
- [Agent handoff](docs/planning/AGENT-HANDOFF.md)

GitHub Pages is the canonical static CSR target. Pages deployment requires the repository's Pages source to be configured as **GitHub Actions**. Cloudflare Pages can serve the same static output and optionally add COOP/COEP headers for cross-origin isolation where all loaded resources are compatible. Vercel/SSR is optional for public marketing/docs routes; reconstruction remains a client/native/worker job, not an SSR request.

## License

Original img2mesh code and documentation are intended to use MIT. Third-party packages, models, weights, codecs, assets and sample datasets retain their own terms. See [LICENSE](LICENSE) and the per-model/dependency inventory before redistribution.


## In-app documentation

The CSR application includes an offline-capable documentation reader that embeds selected Markdown source pages at build time. It provides navigation for product requirements, getting started, architecture, reconstruction pipeline, all three output representations, single-image-to-3D, model runtime, drone/geospatial workflows, CLI/API/MCP, roadmap and the Lux3D technical review. The full source reference remains in `docs/`; the separate GitHub Wiki pages are kept in `docs/wiki/`.
