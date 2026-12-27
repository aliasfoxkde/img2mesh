# Primary User Journeys

## 1. Multi-view reconstruction

1. Create a project; choose object, room/interior or outdoor-scene capture profile.
2. Add photos or selected video frames.
3. Review metadata, duplicates, blur, exposure, camera grouping and coverage warnings.
4. Select point cloud, mesh, Gaussian splat or a supported combination.
5. Choose browser, configured local engine or explicitly selected remote backend.
6. Inspect stage progress/diagnostics and cancel safely where supported.
7. Inspect each output in its own viewer mode and compare synchronized cameras.
8. Refine supported geometry, export and save project history/provenance.

## 2. Single-image to 3D

1. Open Image-to-3D and add one image.
2. Isolate/crop the subject; preview segmentation and correct the mask if necessary.
3. Choose deterministic relief or AI full-object generation.
4. For AI, review model download/runtime requirements and optional category/prompt constraints.
5. Generate a preview; rotate it to inspect inferred sides, back, top and bottom.
6. Adjust generation controls or regenerate. Hidden geometry is a prediction, not a measurement.
7. Edit/clean the mesh, save as a project and export with inferred-provenance metadata.

The UI must never imply that hidden surfaces were observed. Preserve the input-view match and label synthesized completion.

## 3. Drone capture

Import drone photos and optional telemetry. Extract EXIF/XMP and retain raw fields. Associate frames by identity and timestamp. Review unmatched files, camera streams, GPS quality, altitude datum and orientation conventions. Optionally import GCP/RTK/PPK with declared CRS/accuracy. Inspect map/flight path, run with weighted pose priors, inspect residuals and export in requested CRS/units.

GPS-only back-projection may be offered for constrained preview/mapping but must not be presented as full SfM/MVS.

## 4. Inspect existing outputs

Point clouds show count, bounds, attributes, frame, units and CRS. Meshes show topology, normals, UV/material/texture state. Splats show count, SH degree, format version and renderer support. Each has representation-specific operations and exports.

## 5. Use AI assistance

Select an action, review data-transfer notice, choose local or remote provider, preview, then apply or reject. Store model/provider, inputs, settings and approval state.

## Recovery

Unsupported media identifies file/decoder gap. Failed solves retain diagnostics. Poor GPS joins show unmatched files, clock offsets and confidence. Out-of-memory retains last valid checkpoint. Missing browser capabilities show local/remote options and never silently upload. Export failure preserves the project.
