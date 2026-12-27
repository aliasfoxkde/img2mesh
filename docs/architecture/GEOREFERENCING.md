# Drone, Telemetry and Geospatial Workflows

## Purpose

Support general object/scene reconstruction first, with an optional drone/aerial/survey workflow. The design is informed by the owner's private Drone-Flight-Data-Processing repository: EXIF/XMP inspection, frame telemetry, camera-stream handling, QA, resource presets and geospatial artifact validation. This is architecture transfer, not code transfer. Do not copy code, credentials, Flyscan integration, private patrol data or vendor assumptions.

## Normalized capture metadata

Every source image has a stable asset ID and normalized record. Fields retain provenance (EXIF, XMP namespace/tag, sidecar, user override, telemetry join or service) and raw values where feasible.

| Category | Fields |
|---|---|
| Identity | Asset ID, original filename/path, content hash, camera serial, stream ID, frame |
| Time | EXIF datetime, GPS timestamp, timezone/offset, UTC normalization, clock basis/offset, join confidence |
| Camera | Make/model/lens, focal length, sensor/image dimensions, orientation, calibration hint |
| Position | Latitude/longitude, altitude, CRS, height datum, horizontal/vertical accuracy, RTK/PPK status |
| Orientation | Yaw/heading, pitch, roll, gimbal orientation, IMU source, axis convention, camera/body transform |
| Flight | Flight/pass ID, sequence, speed, track, waypoint/mission ID, source reference |
| Terrain | DEM/terrain elevation and vertical datum |
| Audit | Raw EXIF inventory, raw XMP fields, warnings, source precedence and user edits |

Unknown vendor metadata must not be discarded because the schema does not understand it yet.

## Metadata association

Join using exact asset identity/filename, frame/camera identity, timestamp with timezone/clock-offset policy, or bounded nearest-time matching only when enabled. Report matched, ambiguous and unmatched frames. Never join by list order unless source format declares it. Derive multi-camera streams before temporal calculations.

## Pose priors are not truth

GPS/IMU may seed or constrain poses only with known uncertainty and conventions. Camera center, aircraft orientation and gimbal orientation are separate measurements. Camera/body/gimbal/optical transforms must be explicit and tested. Do not assume aircraft yaw equals camera heading when gimbal can rotate.

Store horizontal/vertical uncertainty separately. Compare optimized poses with priors and expose residuals/conflicts. Consumer GPS is not survey-grade. RTK/PPK quality depends on fix status, corrections, frame, time, baseline and processing.

## CRS and height policy

Preserve WGS84 only when source supports it. Support EPSG/authority and PROJ/WKT. Use numerically stable local Cartesian frame for reconstruction. Record coordinate epoch where relevant, horizontal units, geoid/vertical datum and altitude meaning. Distinguish ellipsoidal, orthometric/MSL, terrain-relative and arbitrary relative altitude. Never combine datums without conversion. Consider projection distortion for large areas.

## GCP / RTK / PPK

GCPs have declared CRS, coordinates, accuracy and image observations. Separate optimization controls from independent check points. Report residuals, distribution and warnings. RTK/PPK positions are weighted priors; retain fix type, correction source, reference station and time correlation.

## Coverage and mapping outputs

Visualize time-ordered positions, heading/frustum, altitude and camera streams. Show GPS gaps/unmatched frames. Coverage is approximate until calibration/FOV known; path spacing alone is not image overlap.

Orthomosaic, DSM/DTM and GIS tiles are later optional products with separate raster artifacts/QA: CRS, geotransform, dimensions, bands, nodata, coverage, seams and file durability. Georeferenced 3D does not imply a correct orthomosaic.

## Internal reference concepts reviewed

The private reference repository demonstrates EXIF/XMP raw retention, telemetry fields for GPS/altitude/heading/speed/IMU/focal length/camera serial, time normalization, camera-stream separation, QA, resource presets and CRS-aware GeoTIFF validation. Relevant references include drone_processor core/exif.rs, core/metadata.rs, core/ortho_config.rs, ortho/native/sfm.rs, geo.rs, docs/ARTIFACT_SCHEMAS.md and docs/ORTHO_TUNING.md. Reimplement cleanly against img2mesh requirements.
