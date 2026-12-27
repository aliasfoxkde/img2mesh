# Drone and Geospatial Projects

img2mesh plans optional drone/aerial metadata support.

## Metadata

Read EXIF/XMP and optional flight sidecars for GPS, altitude, accuracy, capture time, frame identity, camera make/model/serial, focal length, yaw/pitch/roll, gimbal orientation, flight/pass and camera stream. Retain raw fields even when not understood.

## Pose and accuracy

GPS/IMU are pose priors, not ground truth. Aircraft orientation and camera/gimbal orientation may differ. Review timestamp matching. RTK/PPK and GCP workflows need explicit accuracy and reference systems. Consumer GPS alone is not survey-grade.

## Coordinate systems

Every georeferenced project declares CRS, units, local frame and vertical datum. Ellipsoidal, orthometric and terrain-relative heights must not be silently mixed.

## Future mapping outputs

Georeferenced point clouds/meshes are planned. Orthomosaics, DEM/DSM and GIS tiles are later optional outputs with separate QA.
