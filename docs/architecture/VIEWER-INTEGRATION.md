# 3D Viewer Integration

## Product requirement

The viewer is a common inspection surface with three representation-specific render paths: triangle meshes, point clouds and Gaussian splats. It shares scene state, cameras, transforms, selection semantics and UI chrome, but not the underlying vertex/point/Gaussian representation or draw algorithm.

## Proposed boundary

Leptos owns navigation, project state, workflow panels, settings, dialogs, job progress and accessibility. A small browser adapter owns the 3D scene/canvas, GPU resources and representation-specific controls. Keep the JavaScript surface narrow and typed; pass asset IDs, URLs/handles, scene settings and events rather than duplicating project state.

A viewer bridge should expose:
- initialize/destroy and capability discovery;
- load/unload typed asset handles;
- camera framing, orbit, pan, zoom and view presets;
- visibility, selection, clipping and transform commands;
- per-representation rendering settings;
- progressive load status, warnings and resource estimates;
- context-loss/recovery and deterministic disposal.

## Technology candidates

### Three.js

Three.js is the initial general mesh/point-cloud renderer candidate. Its newer `WebGPURenderer` supports a WebGL2 fallback; this is separate from the legacy `WebGLRenderer`. Prototype with actual target devices before adopting the dependency.

### Gaussian splats

Do not render splats as ordinary points. Splat rendering needs covariance/orientation-aware projected footprints, opacity and view-dependent appearance (including spherical-harmonic coefficients where present), depth ordering or an equivalent order-independent solution, and careful blending.

Candidates for a proof of concept:
- Three.js Gaussian-splat APIs; the current documented `GaussianSplat` path is associated with `WebGPURenderer`, so it is not a drop-in WebGLRenderer feature.
- `@voluma/vlam`, an MIT-licensed Three.js-oriented project with worker-based scene loading and broad format support, subject to version, browser, API and license review at adoption time.
- SuperSplat / PlayCanvas formats and tooling as a compatibility/reference surface.

No viewer dependency is approved solely by documentation. Pin an exact release and establish a license, security, load-time and memory budget before inclusion.

## Format evaluation

Use real fixtures for:
- mesh: GLB/glTF, OBJ/MTL, PLY, STL;
- point cloud: PLY, XYZ/PCD, LAS/LAZ where browser support and CRS metadata are handled;
- splats: Gaussian PLY, SOG, SPZ, SPLAT, KSPLAT and glTF extension experiments.

Record what each format can preserve. STL cannot carry typical materials/vertex colors; OBJ texture references may be multi-file; point-cloud LAS carries geospatial conventions; splat compression may reduce SH degree or quantize fields. Warn on information loss.

## Performance requirements

- Never block the UI thread to parse or upload large geometry.
- Use workers for decode and transferable buffers where safe.
- Progressive/chunked loading; avoid cloning multi-GB typed arrays.
- Use frustum/LOD/culling and bounded draw budgets.
- Track load duration, bytes, point/face/Gaussian count, GPU memory estimate and frame time.
- Recover from WebGL/WebGPU context loss and release GPU resources on asset switch.
- Support reduced-motion and keyboard-accessible non-canvas controls.
- Provide useful empty/error states for unsupported formats or GPU capabilities.

## Validation fixtures

For each representation include: tiny unit cube/colored point set/small splat set; medium and large stress fixtures; invalid/non-finite/truncated inputs; known coordinate transforms; expected bounds/counts; screenshots or deterministic camera snapshots where appropriate.

## References

- [Three.js GaussianSplat](https://threejs.org/docs/pages/GaussianSplat.html)
- [Three.js WebGPURenderer](https://threejs.org/docs/pages/WebGPURenderer.html)
- [VLAM repository](https://github.com/Voluma-ai/vlam)
- [VLAM capabilities](https://github.com/Voluma-ai/vlam/blob/main/docs/capabilities.md)
- [VLAM scene loading](https://github.com/Voluma-ai/vlam/blob/main/docs/guide/loading-scenes.md)
- [SuperSplat](https://github.com/playcanvas/super-splat)


## Current prototype status

The browser's deterministic relief tab now displays a bounded Canvas2D projected mesh preview (sampling up to 12,000 triangles) with a yaw control. This previews only the mask-extrusion mesh. It is not the production renderer and does not provide general mesh editing, point-cloud rendering or Gaussian-splat rendering. Those remain separate viewer milestones.
