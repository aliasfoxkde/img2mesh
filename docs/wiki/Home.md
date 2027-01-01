# img2mesh

**Free, open-source photogrammetry and 3D reconstruction in your browser.**

img2mesh is designed to turn overlapping photographs into 3D assets using a local-first workflow. The browser application decodes and persists captures, runs a local reconstruction pipeline and renders meshes, point clouds and Gaussian splats in a Three.js viewer; the reconstruction algorithms are simplified implementations and no AI model is connected yet.

## Three output types

- **Meshes** — editable surfaces with topology, normals, materials and textures.
- **Point clouds** — colored 3D samples for inspection and downstream processing.
- **Gaussian splats** — view-dependent 3D Gaussian scenes for realistic interactive viewing.

These are separate representations, not interchangeable names for one model.

## Also: Image-to-3D

The planned Image-to-3D workflow will support deterministic 2.5D relief without AI and optional AI that predicts a complete plausible object from one image, including its unseen sides/back/top/bottom. Those hidden surfaces are generated predictions, not observed geometry.

## Start here

- [Getting Started](Getting-Started)
- [Capture Guide](Capture-Guide)
- [Reconstruction Workflow](Reconstruction-Workflow)
- [Outputs and Formats](Outputs-and-Formats)
- [Single-Image to 3D](Single-Image-to-3D)
- [Drone and Geospatial](Drone-and-Geospatial)
- [FAQ](FAQ)
- [Privacy and AI](Privacy-and-AI)
- [Development](Development)

## Project status

img2mesh is in early implementation. Capture persistence, the reconstruction pipeline and 3D rendering work locally in the browser, but the algorithms are simplified, AI inference is not connected and production exports are incomplete. Check the repository's implementation tracker for verified status.
