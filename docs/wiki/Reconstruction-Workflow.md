# Reconstruction Workflow

## Multi-view photogrammetry

1. Import/decode images.
2. Inspect EXIF/XMP and optional telemetry.
3. Run duplicate, blur, exposure and coverage QA.
4. Extract/match local features.
5. Geometrically verify matches.
6. Solve cameras/sparse points (SfM).
7. Refine with bundle adjustment and optional pose/GCP priors.
8. Generate depth maps and fuse dense points (MVS).
9. Branch to cloud processing, mesh reconstruction or Gaussian-splat optimization.
10. Validate, inspect and export.

Not every stage runs in every browser. Heavy work may use optional native/remote compute after user selection. A cloud-only result is valid. Gaussian training is a distinct optimization branch.

## Single-image generation

A separate path accepts one image. Deterministic mode creates extrusion/relief but does not know hidden sides. AI mode predicts a full plausible shape from learned priors. The predicted back/sides/top/bottom must be labeled inferred and must not be confused with photographed/reconstructed geometry.
