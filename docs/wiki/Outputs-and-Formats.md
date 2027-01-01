# Meshes, Point Clouds and Gaussian Splats

## Mesh

Vertices and faces, optionally normals, UVs, materials and textures. Planned interchange: GLB/glTF, OBJ/MTL, PLY and STL.

## Point cloud

3D samples with optional color, normals, confidence and class labels. PLY is first planned interchange; PCD and LAS/LAZ later candidates.

## Gaussian splat

Oriented anisotropic Gaussian primitives with opacity, color and optional spherical harmonics. Gaussian PLY first; SOG/SPZ are compressed alternatives and may be lossy. glTF KHR_gaussian_splatting is an interoperability candidate.

## Key differences

A point cloud has no surface topology by default. A mesh does not retain the same view-dependent appearance representation as splats. A splat cannot be converted to a reliable watertight mesh just by changing an extension.

Format availability will be versioned and documented.


## Typed artifact metadata

Project manifests distinguish representation-specific metadata:
- Mesh: vertex/triangle counts, normal/UV/material/texture availability.
- Point cloud: point count, color/normal/intensity/classification availability and coordinate reference.
- Gaussian splat: Gaussian count, SH degree, anisotropic scale/rotation and encoding/compression.

The Rust core validates that metadata type matches the declared artifact type. The browser viewer loads and renders mesh (GLB/OBJ/STL), point-cloud (PLY/XYZ) and Gaussian-splat (PLY/.splat) bytes; splat rendering is a documented point-sprite approximation of 3DGS.
