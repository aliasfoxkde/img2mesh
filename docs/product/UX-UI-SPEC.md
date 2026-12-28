# UX/UI Specification

## Experience direction

A professional creative tool, not a toy upload form and not an overcrowded DCC clone. Use a restrained neutral palette, crisp typography, compact spacing, subtle borders and one restrained accent. Avoid oversized marketing copy inside the editor and permanently open panels competing with the viewport.

## Site structure

- **Home:** focused value proposition, representative outputs, local-first explanation, workflow and CTA.
- **App:** CSR workspace at a stable route.
- **Documentation:** searchable guides, formats, troubleshooting and developer docs.
- **Download:** native releases/checksums once binaries exist.
- **About/Contributing:** roadmap, status, license and community links.

GitHub Pages path prefixes must be tested; avoid hard-coded root-relative assets.

## Editor shell

1. Top bar: product mark, project/save state, job status, backend/capability, export, help/settings.
2. Left navigation: Project, Images, Capture QA, Reconstruction, Outputs, History.
3. Center: 3D viewport with representation switcher and camera/coverage overlays.
4. Right inspector: contextual properties for selected image, camera, cloud, mesh, splat, control point or job.
5. Bottom status: active stage, progress, diagnostics, counts, memory/backend and warnings.

## Layout sketch

~~~text
┌──────────────────────────────────────────────────────────────────────┐
│ img2mesh  Project Name  Saved  Backend/Job state     Export  Settings │
├──────────────┬────────────────────────────────────┬──────────────────┤
│ Project      │                                    │ Inspector        │
│ Images       │                                    │ Selection        │
│ Capture QA   │              3D VIEWPORT           │ Properties       │
│ Reconstruct  │        cameras / points / mesh     │ Stage settings   │
│ Outputs      │        / Gaussian splats            │ Metadata         │
│ History      │                                    │                  │
├──────────────┴────────────────────────────────────┴──────────────────┤
│ Stage progress · diagnostics · resource use · selected counts         │
└──────────────────────────────────────────────────────────────────────┘
~~~

## Main workflow

Add photos → Check capture → Reconstruct → Inspect & export. Advanced controls are collapsed by default but discoverable. Do not hide failures behind an opaque spinner.

## Representation switcher

Expose Cameras/Sparse, Dense Point Cloud, Mesh and Gaussian Splat modes. Only show a mode when an artifact exists. These are distinct artifacts, not shading options. Allow synchronized views when multiple outputs exist.

## Image-to-3D workspace

A separate entry point for one image:
- Large image preview with crop and background-removal/mask editing.
- Mode selector: Relief / Full 3D (AI).
- Model card with exact download size, license, runtime backend and cache state.
- Optional category, text hint, symmetry and reference images.
- Generation controls only when the chosen model supports them.
- Preview viewport that can orbit all sides, with explicit inferred-surfaces indicator.
- Regenerate, accept, edit, save and export.
- No unapproved cloud transfer.

Source-view comparison must distinguish the input projection from synthesized hidden sides. Avoid implying metric dimensions without a scale reference.

## Capture QA and drone UI

Grid/list thumbnails, metadata, include/exclude history, duplicate/blur/exposure status, map/flight path for geotagged frames, camera-stream filters and approximate camera frustums. Coverage estimates must say approximate until calibration is known.

## Viewer controls

Orbit, pan, zoom, reset, fit, focus and orthographic views. Point clouds: point size, RGB/height/class/confidence color and LOD. Meshes: material, wireframe, normals, topology and texture status. Splats: SH quality, opacity, LOD and renderer quality. Large models require chunking and progressive loading.

## Drone/geospatial inspector

Show telemetry match, source, CRS, altitude datum, GPS horizontal/vertical accuracy, timestamp basis, yaw/pitch/roll convention, camera/gimbal frame and GCP residuals. Do not collapse these into one generic GPS accuracy value.

## Responsive behavior

Desktop is the full workstation. Tablet uses collapsible sidebars and overlay inspector in portrait and landscape. Mobile prioritizes capture intake, project review, job monitoring and lightweight viewing; expensive compute/topology editing may be gated. No horizontal overflow.

## Accessibility

Target WCAG 2.2 AA for chrome: keyboard operation, landmarks, focus management, reduced motion, contrast, scalable text, accessible validation and status announcements. Essential viewport actions need labeled controls outside the canvas.

## Required states

Empty project, importing, decoding, validating, partial metadata, capture warnings, ready, queued, stage running, cancelling, complete, recoverable failure, unsupported input, missing capability, offline, storage quota exceeded, model downloading/cached, inference running, remote transfer consent and export success/failure.

## Visual assets

Use licensed sample reconstructions as product proof. Add screenshots only when real features exist; do not advertise mock UI as a working tool.
