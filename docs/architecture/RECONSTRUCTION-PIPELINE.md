# Reconstruction Pipeline

## Multi-view photogrammetry

~~~text
Photos / selected video frames / telemetry sidecar
  │
  ▼
Import → decode → raw EXIF/XMP → normalized capture metadata
  │
  ▼
QA: duplicates / blur / exposure / camera groups / overlap / GPS checks
  │
  ▼
Masks + preprocessing + image pair selection
  │
  ▼
Feature extraction → matching → geometric verification
  │
  ▼
Structure-from-Motion: camera poses + sparse landmarks
  │
  ▼
Bundle adjustment + optional pose/GCP priors + georeference alignment
  │
  ├────────────── Sparse points + cameras ─────────────────────────┐
  │                                                               │
  ▼                                                               ▼
Dense MVS branch                                            Gaussian branch
Depth estimation                                            Initialize Gaussians
Depth filtering                                              Optimize shape/appearance
Consistency/fusion                                           Densify/prune/regularize
  │                                                               │
  ▼                                                               ▼
Dense point cloud                                             Gaussian splat scene
  │
  ├── cloud filtering / normals / LOD / export
  │
  ▼
Surface reconstruction
  │
  ▼
Mesh cleanup / topology / UV / texture / decimation
  │
  ▼
Mesh output
~~~

## Intake and preparation

Validate file content, not extension. Preserve original media and raw EXIF/XMP. Normalize camera/lens, dimensions, focal length, orientation, capture time, GPS and IMU values. Missing metadata is not fatal; calibration may estimate intrinsics.

Warn about mixed lenses, blur, exposure changes, duplicates, repeated video frames, moving objects, low overlap, poor coverage and inconsistent timestamps. Masks are derived inputs with provenance, not destructive edits.

## Feature extraction and matching

Evaluate SIFT and faster local feature families on native and WASM. Benchmark repeatability, matching precision, memory, speed and license. Use exhaustive matching for small sets, sequential/retrieval approaches for larger sets. Geometrically verify matches.

## Structure-from-Motion

Estimate intrinsics/extrinsics and sparse landmarks. Track registered/unregistered images, observations, reprojection error, camera model and component connectivity. Bundle adjustment refines cameras and structure. Diagnose disconnected components, rolling shutter, motion blur, weak baseline and degeneracy.

## Pose priors and georeferencing

GPS/IMU/RTK values may seed or constrain poses only when accuracy and conventions are known. Carry explicit uncertainty/weights and compare with visual reprojection. GCPs need surveyed coordinates, image observations and CRS. See GEOREFERENCING.md.

## Dense reconstruction

MVS estimates per-image depth/normal maps, filters inconsistent estimates and fuses them into dense points. This is memory/compute intensive. Enforce resource estimates; offer reduced scale or local/remote execution.

## Point cloud branch

A point cloud is an independent final product. Support color, normals, confidence, coordinate frame, crop, filtering, downsampling, chunking and LOD. Do not place huge datasets in one unbounded WASM/JS allocation.

## Mesh branch

Surface reconstruction consumes a point set and usually oriented normals. Compare Poisson, ball pivoting and alpha-shape methods. Method choice depends on density, topology, noise and watertightness. Preserve source cloud. UV generation and texture baking are separate stages tied to camera visibility and image projection.

## Gaussian-splat branch

Gaussian splatting is a distinct optimization process, not a mesh conversion. It uses calibrated cameras and source imagery; sparse points can initialize Gaussian centers. Optimize anisotropic scales/covariance, orientation, opacity, color and optional spherical harmonics. GPU requirements may be substantial; prioritize import/view/export and native/remote training before promising browser training.

## Pipeline contract

Each stage defines stable ID/version, typed inputs/outputs, serializable settings, diagnostics, progress, cancellation/checkpoint policy, compute estimate, fixture tests and provenance. Never replace a valid artifact until the new one validates and commits.
