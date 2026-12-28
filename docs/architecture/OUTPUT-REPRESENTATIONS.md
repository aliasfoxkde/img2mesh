# Output Representations

Meshes, point clouds and Gaussian splats are first-class outputs with distinct schemas, operations, viewers and format adapters. They share cameras, transforms, bounds and provenance, but are not interchangeable.

## Point cloud

Attributes: XYZ in declared project/local frame; optional RGB/color space, normals, confidence, class labels, point IDs and source observations; optional CRS/world transform.

Operations: crop, coordinate transform, voxel downsample, outlier filtering, normal estimation/orientation, attribute coloring, sampling, chunking and LOD.

Validation: finite coordinates, coherent attribute lengths, bounds, units, CRS, count limits and no accidental float precision truncation.

## Mesh

Attributes: vertex positions, face/index topology, optional normals, UV sets, vertex colors, materials and texture references; object transform, frame, units and provenance; optional geospatial transform separate from local vertices.

Operations: recompute normals, inspect components, remove duplicate/degenerate elements, diagnose non-manifold edges, inspect/repair holes, smooth, decimate, crop, transform, UV/texture bake and export.

Validation: index bounds, finite coordinates, winding, degeneracy, normals, manifold status, texture references and unit/transform consistency.

## Gaussian splat scene

Attributes: Gaussian mean/center, scale or covariance, orientation, opacity, base color and optional spherical-harmonic coefficients; optional IDs, confidence, coordinate metadata and provenance.

Operations: preview, select/cull, transform, crop, opacity/color adjustment, reduce/optimize, progressive LOD and format conversion. SH-band loss or quantization must be disclosed.

Validation: finite parameters, valid rotations/scales, bounded opacity, supported SH degree, coordinate convention, count, bounds and format/version.

## Cross-representation relationships

A project may contain sparse cloud, dense cloud, mesh and splat results simultaneously. These are linked artifacts from shared capture inputs. A mesh may derive from a cloud; splats are optimized from calibrated views and are not automatically derivable from triangle surfaces.

## Coordinate and unit policy

Define project right-handed frame, up axis, handedness, length unit, camera convention and transform storage before implementation. Geospatial projects also store CRS (EPSG/authority or PROJ/WKT), horizontal units, vertical datum and local origin. Never silently flip axes, change scale or reinterpret ellipsoidal heights as orthometric.


## Implemented project contract (foundation slice)

The shared Rust core now includes a tagged `ArtifactDetails` enum with independent metadata structures:

- `MeshDetails`: vertex/triangle counts, normals, UVs, materials, textures and optional watertight status.
- `PointCloudDetails`: point count, RGB/normals/intensity/classification flags, CRS and vertical datum.
- `GaussianSplatDetails`: splat count, spherical-harmonics degree, anisotropic scale/rotation flags, encoding and compression.

A manifest rejects a mismatch between `ArtifactKind` and the associated details variant. This is metadata/manifest validation only; geometry parsing, binary codecs, renderers and exporters remain separate implementation milestones.
