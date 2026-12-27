# Format Strategy

Prioritize reliable round-trip interchange over a long list of partially supported formats.

| Data | First target | Later candidates | Notes |
|---|---|---|---|
| Project | Versioned img2mesh manifest + artifacts | ZIP package | Schema migration and hashes |
| Images | JPEG, PNG, WebP | TIFF, HEIF/HEIC, AVIF, video | Decoder and metadata vary |
| Cameras/SfM | Internal schema; evaluate COLMAP text/binary | OpenMVG | Preserve camera models/observations |
| Point cloud | PLY ASCII/binary | PCD, LAS/LAZ, XYZ | Attribute mapping and CRS explicit |
| Mesh | GLB/glTF, OBJ/MTL, PLY, STL | OFF, 3MF, USD | Sidecars, units and materials differ |
| Gaussian splat | Gaussian PLY | SOG, SPZ, glTF KHR_gaussian_splatting, compressed PLY | Validate variant/version/SH/axes |
| Geospatial raster | Later mapping milestone | GeoTIFF/COG, DEM/DSM | CRS/geotransform validation |
| Texture | PNG, JPEG, WebP | KTX2 | UV/color-space rules |

## Import/export policy

- Inspect magic bytes and structural headers; extensions are hints only.
- Parse in bounded buffers and reject malformed/excessive declarations.
- Preserve original assets and import report.
- Preview compatibility: dropped attributes, axis/unit changes, quantization, texture packaging and unsupported metadata.
- Make exports deterministic where possible.
- Record axis, coordinate frame, units, color space and provenance.
- Never describe lossy SOG/SPZ or quantized conversion as lossless.
- Review licenses before bundling SDKs/format implementations.

## Gaussian format notes

Gaussian PLY is a useful baseline but not every PLY contains splat attributes. Validate named Gaussian attributes, rotations/scales, opacity and SH fields. PlayCanvas documents standard/compressed PLY, SOG, streamed SOG, SPZ, GLB with KHR_gaussian_splatting and LCC2; this is an ecosystem reference, not a support promise.

SOG uses quantized image payloads and is lossy. SPZ is a compressed interchange option. Streamed formats need chunk/LOD-aware scene abstractions.
