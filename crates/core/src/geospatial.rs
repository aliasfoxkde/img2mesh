//! Coordinate Reference System (CRS) and georeferencing contracts.
//!
//! This module defines the typed boundary for geospatial coordinate systems,
//! transformations and accuracy records.

use serde::{Deserialize, Serialize};

/// Coordinate Reference System identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinateReferenceSystem {
    /// EPSG code (e.g., 4326 for WGS84, 3857 for Web Mercator).
    pub epsg_code: Option<u32>,
    /// CRS name (e.g., "WGS 84", "WGS 84 / Pseudo-Mercator").
    pub name: String,
    /// CRS type (geographic, projected, local).
    pub crs_type: CrsType,
    /// WKT (Well Known Text) definition.
    pub wkt: Option<String>,
    /// Proj string definition.
    pub proj_string: Option<String>,
}

/// CRS type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrsType {
    /// Geographic CRS (lat/lon).
    Geographic,
    /// Projected CRS (e.g., UTM, State Plane).
    Projected,
    /// Local/engineering CRS.
    Local,
}

/// Vertical datum.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerticalDatum {
    /// Datum name (e.g., "EGM96", "NAVD88", "Orthometric").
    pub name: String,
    /// Datum type (orthometric, ellipsoidal, geoid-based).
    pub datum_type: VerticalDatumType,
    /// Geoid height correction (meters), if applicable.
    pub geoid_correction: Option<f64>,
}

/// Vertical datum type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerticalDatumType {
    /// Orthometric height (above geoid).
    Orthometric,
    /// Ellipsoidal height (above ellipsoid).
    Ellipsoidal,
    /// Geoid-based height.
    GeoidBased,
    /// Local datum.
    Local,
}

/// Georeferencing accuracy record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeoreferencingAccuracy {
    /// Horizontal accuracy (meters, 95% confidence).
    pub horizontal_accuracy_m: f64,
    /// Vertical accuracy (meters, 95% confidence).
    pub vertical_accuracy_m: f64,
    /// Accuracy source (GPS, RTK, PPK, GCP, manual).
    pub accuracy_source: AccuracySource,
    /// Number of ground control points used.
    pub gcp_count: Option<u32>,
    /// RMS error (meters).
    pub rms_error_m: Option<f64>,
}

/// Accuracy source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccuracySource {
    /// Standard GPS.
    Gps,
    /// Real-Time Kinematic.
    Rtk,
    /// Post-Processed Kinematic.
    Ppk,
    /// Ground Control Points.
    Gcp,
    /// Manual entry.
    Manual,
    /// Estimated.
    Estimated,
}

/// Ground Control Point (GCP).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroundControlPoint {
    /// GCP identifier.
    pub id: String,
    /// Latitude (degrees).
    pub latitude: f64,
    /// Longitude (degrees).
    pub longitude: f64,
    /// Altitude (meters).
    pub altitude: f64,
    /// Vertical datum.
    pub vertical_datum: VerticalDatum,
    /// Horizontal accuracy (meters).
    pub horizontal_accuracy_m: f64,
    /// Vertical accuracy (meters).
    pub vertical_accuracy_m: f64,
    /// Measurement method (GPS, RTK, PPK, total station).
    pub measurement_method: AccuracySource,
    /// Timestamp (ISO 8601).
    pub timestamp: String,
}

/// Georeferencing transform.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeoreferencingTransform {
    /// Source CRS.
    pub source_crs: CoordinateReferenceSystem,
    /// Target CRS.
    pub target_crs: CoordinateReferenceSystem,
    /// Transform type (affine, helmert, proj).
    pub transform_type: TransformType,
    /// Transform parameters.
    pub parameters: serde_json::Value,
    /// Residual error (meters).
    pub residual_error_m: Option<f64>,
}

/// Transform type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransformType {
    /// Affine transform (2D or 3D).
    Affine,
    /// Helmert transform (7-parameter).
    Helmert,
    /// PROJ pipeline.
    Proj,
    /// Identity (no transform).
    Identity,
}

/// Georeferenced artifact metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeoreferencedArtifact {
    /// Artifact ID.
    pub artifact_id: String,
    /// Coordinate frame.
    pub coordinate_frame: String,
    /// CRS.
    pub crs: CoordinateReferenceSystem,
    /// Vertical datum.
    pub vertical_datum: VerticalDatum,
    /// Georeferencing accuracy.
    pub accuracy: GeoreferencingAccuracy,
    /// Transform from source CRS.
    pub transform: Option<GeoreferencingTransform>,
    /// Ground control points used.
    pub gcps: Vec<GroundControlPoint>,
}

/// Flight path record for drone imagery.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlightPath {
    /// Flight ID.
    pub flight_id: String,
    /// Waypoints.
    pub waypoints: Vec<FlightWaypoint>,
    /// Camera model.
    pub camera_model: String,
    /// Overlap percentage (forward).
    pub forward_overlap: f32,
    /// Overlap percentage (side).
    pub side_overlap: f32,
    /// Ground Sample Distance (cm/pixel).
    pub gsd_cm: f32,
}

/// Flight waypoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlightWaypoint {
    /// Waypoint index.
    pub index: u32,
    /// Latitude (degrees).
    pub latitude: f64,
    /// Longitude (degrees).
    pub longitude: f64,
    /// Altitude (meters AGL or MSL).
    pub altitude: f64,
    /// Altitude reference (AGL, MSL).
    pub altitude_reference: AltitudeReference,
    /// Speed (m/s).
    pub speed: Option<f32>,
    /// Heading (degrees).
    pub heading: Option<f32>,
    /// Timestamp (ISO 8601).
    pub timestamp: String,
}

/// Altitude reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AltitudeReference {
    /// Above Ground Level.
    Agl,
    /// Mean Sea Level.
    Msl,
    /// Above Takeoff Level.
    AboveTakeoff,
}

/// Validate CRS definition.
pub fn validate_crs(crs: &CoordinateReferenceSystem) -> Result<(), String> {
    if crs.name.is_empty() {
        return Err("CRS name cannot be empty".to_string());
    }

    match crs.crs_type {
        CrsType::Geographic => {
            // Geographic CRS should have lat/lon bounds
            if crs.epsg_code.is_none() && crs.wkt.is_none() && crs.proj_string.is_none() {
                return Err("Geographic CRS must have EPSG code, WKT or Proj string".to_string());
            }
        }
        CrsType::Projected => {
            // Projected CRS should have projection parameters
            if crs.epsg_code.is_none() && crs.proj_string.is_none() {
                return Err("Projected CRS must have EPSG code or Proj string".to_string());
            }
        }
        CrsType::Local => {
            // Local CRS can have minimal definition
        }
    }

    Ok(())
}

/// Validate GCP.
pub fn validate_gcp(gcp: &GroundControlPoint) -> Result<(), String> {
    if gcp.id.is_empty() {
        return Err("GCP ID cannot be empty".to_string());
    }

    if gcp.latitude < -90.0 || gcp.latitude > 90.0 {
        return Err(format!("Invalid latitude: {}", gcp.latitude));
    }

    if gcp.longitude < -180.0 || gcp.longitude > 180.0 {
        return Err(format!("Invalid longitude: {}", gcp.longitude));
    }

    if gcp.horizontal_accuracy_m <= 0.0 {
        return Err("Horizontal accuracy must be positive".to_string());
    }

    if gcp.vertical_accuracy_m <= 0.0 {
        return Err("Vertical accuracy must be positive".to_string());
    }

    Ok(())
}

/// Apply a georeferencing transform to a 3D point.
///
/// Supports identity, affine (3×4 matrix) and Helmert (7-parameter) transforms.
/// Returns the transformed point or an error if the transform parameters are invalid.
pub fn apply_transform(
    transform: &GeoreferencingTransform,
    point: [f64; 3],
) -> Result<[f64; 3], String> {
    match transform.transform_type {
        TransformType::Identity => Ok(point),
        TransformType::Affine => apply_affine_transform(&transform.parameters, point),
        TransformType::Helmert => apply_helmert_transform(&transform.parameters, point),
        TransformType::Proj => {
            Err("PROJ pipeline transforms require external CRS library".to_string())
        }
    }
}

/// Apply an affine transform (3×4 matrix) to a point.
fn apply_affine_transform(params: &serde_json::Value, point: [f64; 3]) -> Result<[f64; 3], String> {
    let matrix = params
        .as_array()
        .ok_or("Affine transform requires a 3×4 matrix array")?;
    if matrix.len() != 3 {
        return Err(format!(
            "Affine matrix must have 3 rows, got {}",
            matrix.len()
        ));
    }

    let mut result = [0.0; 3];
    for i in 0..3 {
        let row = matrix[i]
            .as_array()
            .ok_or_else(|| format!("Affine matrix row {} is not an array", i))?;
        if row.len() != 4 {
            return Err(format!(
                "Affine matrix row {} must have 4 columns, got {}",
                i,
                row.len()
            ));
        }
        result[i] = row[0]
            .as_f64()
            .ok_or("Affine matrix contains non-numeric value")?
            * point[0]
            + row[1]
                .as_f64()
                .ok_or("Affine matrix contains non-numeric value")?
                * point[1]
            + row[2]
                .as_f64()
                .ok_or("Affine matrix contains non-numeric value")?
                * point[2]
            + row[3]
                .as_f64()
                .ok_or("Affine matrix contains non-numeric value")?;
    }

    Ok(result)
}

/// Apply a Helmert transform (7-parameter: 3 translations, 3 rotations, 1 scale) to a point.
fn apply_helmert_transform(
    params: &serde_json::Value,
    point: [f64; 3],
) -> Result<[f64; 3], String> {
    let arr = params
        .as_array()
        .ok_or("Helmert transform requires a 7-parameter array")?;
    if arr.len() != 7 {
        return Err(format!(
            "Helmert transform requires 7 parameters, got {}",
            arr.len()
        ));
    }

    let tx = arr[0]
        .as_f64()
        .ok_or("Helmert translation X is not numeric")?;
    let ty = arr[1]
        .as_f64()
        .ok_or("Helmert translation Y is not numeric")?;
    let tz = arr[2]
        .as_f64()
        .ok_or("Helmert translation Z is not numeric")?;
    let rx = arr[3].as_f64().ok_or("Helmert rotation X is not numeric")?;
    let ry = arr[4].as_f64().ok_or("Helmert rotation Y is not numeric")?;
    let rz = arr[5].as_f64().ok_or("Helmert rotation Z is not numeric")?;
    let scale = arr[6].as_f64().ok_or("Helmert scale is not numeric")?;

    // Convert rotations from degrees to radians
    let rx = rx.to_radians();
    let ry = ry.to_radians();
    let rz = rz.to_radians();

    // Build rotation matrix (simplified: small angle approximation for now)
    // In production, this would use the full rotation matrix
    let cos_rx = rx.cos();
    let sin_rx = rx.sin();
    let cos_ry = ry.cos();
    let sin_ry = ry.sin();
    let cos_rz = rz.cos();
    let sin_rz = rz.sin();

    // Rotation matrix R = Rz * Ry * Rx
    let r11 = cos_rz * cos_ry;
    let r12 = cos_rz * sin_ry * sin_rx - sin_rz * cos_rx;
    let r13 = cos_rz * sin_ry * cos_rx + sin_rz * sin_rx;
    let r21 = sin_rz * cos_ry;
    let r22 = sin_rz * sin_ry * sin_rx + cos_rz * cos_rx;
    let r23 = sin_rz * sin_ry * cos_rx - cos_rz * sin_rx;
    let r31 = -sin_ry;
    let r32 = cos_ry * sin_rx;
    let r33 = cos_ry * cos_rx;

    let x = scale * (r11 * point[0] + r12 * point[1] + r13 * point[2]) + tx;
    let y = scale * (r21 * point[0] + r22 * point[1] + r23 * point[2]) + ty;
    let z = scale * (r31 * point[0] + r32 * point[1] + r33 * point[2]) + tz;

    Ok([x, y, z])
}

/// Compute residual errors between transformed points and ground truth.
///
/// Returns the RMS (root mean square) error in meters.
pub fn compute_residuals(
    transform: &GeoreferencingTransform,
    source_points: &[[f64; 3]],
    target_points: &[[f64; 3]],
) -> Result<f64, String> {
    if source_points.len() != target_points.len() {
        return Err(format!(
            "Point count mismatch: {} source vs {} target",
            source_points.len(),
            target_points.len()
        ));
    }

    if source_points.is_empty() {
        return Err("Cannot compute residuals for empty point set".to_string());
    }

    let mut sum_squared_error = 0.0;
    for (src, tgt) in source_points.iter().zip(target_points.iter()) {
        let transformed = apply_transform(transform, *src)?;
        let dx = transformed[0] - tgt[0];
        let dy = transformed[1] - tgt[1];
        let dz = transformed[2] - tgt[2];
        sum_squared_error += dx * dx + dy * dy + dz * dz;
    }

    let rms = (sum_squared_error / source_points.len() as f64).sqrt();
    Ok(rms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crs_validation() {
        let crs = CoordinateReferenceSystem {
            epsg_code: Some(4326),
            name: "WGS 84".to_string(),
            crs_type: CrsType::Geographic,
            wkt: None,
            proj_string: None,
        };

        assert!(validate_crs(&crs).is_ok());
    }

    #[test]
    fn test_gcp_validation() {
        let gcp = GroundControlPoint {
            id: "gcp-1".to_string(),
            latitude: 37.7749,
            longitude: -122.4194,
            altitude: 10.0,
            vertical_datum: VerticalDatum {
                name: "EGM96".to_string(),
                datum_type: VerticalDatumType::GeoidBased,
                geoid_correction: Some(-10.0),
            },
            horizontal_accuracy_m: 0.1,
            vertical_accuracy_m: 0.2,
            measurement_method: AccuracySource::Rtk,
            timestamp: "2026-12-28T12:00:00Z".to_string(),
        };

        assert!(validate_gcp(&gcp).is_ok());
    }

    #[test]
    fn test_gcp_validation_invalid_latitude() {
        let gcp = GroundControlPoint {
            id: "gcp-1".to_string(),
            latitude: 100.0, // Invalid
            longitude: -122.4194,
            altitude: 10.0,
            vertical_datum: VerticalDatum {
                name: "EGM96".to_string(),
                datum_type: VerticalDatumType::GeoidBased,
                geoid_correction: None,
            },
            horizontal_accuracy_m: 0.1,
            vertical_accuracy_m: 0.2,
            measurement_method: AccuracySource::Rtk,
            timestamp: "2026-12-28T12:00:00Z".to_string(),
        };

        assert!(validate_gcp(&gcp).is_err());
    }

    #[test]
    fn test_identity_transform() {
        let transform = GeoreferencingTransform {
            source_crs: CoordinateReferenceSystem {
                epsg_code: Some(4326),
                name: "WGS 84".to_string(),
                crs_type: CrsType::Geographic,
                wkt: None,
                proj_string: None,
            },
            target_crs: CoordinateReferenceSystem {
                epsg_code: Some(4326),
                name: "WGS 84".to_string(),
                crs_type: CrsType::Geographic,
                wkt: None,
                proj_string: None,
            },
            transform_type: TransformType::Identity,
            parameters: serde_json::json!({}),
            residual_error_m: None,
        };

        let point = [1.0, 2.0, 3.0];
        let result = apply_transform(&transform, point).unwrap();
        assert_eq!(result, point);
    }

    #[test]
    fn test_affine_transform() {
        let transform = GeoreferencingTransform {
            source_crs: CoordinateReferenceSystem {
                epsg_code: Some(32633),
                name: "WGS 84 / UTM zone 33N".to_string(),
                crs_type: CrsType::Projected,
                wkt: None,
                proj_string: None,
            },
            target_crs: CoordinateReferenceSystem {
                epsg_code: Some(4326),
                name: "WGS 84".to_string(),
                crs_type: CrsType::Geographic,
                wkt: None,
                proj_string: None,
            },
            transform_type: TransformType::Affine,
            parameters: serde_json::json!([
                [1.0, 0.0, 0.0, 100.0],
                [0.0, 1.0, 0.0, 200.0],
                [0.0, 0.0, 1.0, 300.0]
            ]),
            residual_error_m: None,
        };

        let point = [10.0, 20.0, 30.0];
        let result = apply_transform(&transform, point).unwrap();
        assert_eq!(result, [110.0, 220.0, 330.0]);
    }

    #[test]
    fn test_helmert_transform_translation_only() {
        let transform = GeoreferencingTransform {
            source_crs: CoordinateReferenceSystem {
                epsg_code: Some(32633),
                name: "WGS 84 / UTM zone 33N".to_string(),
                crs_type: CrsType::Projected,
                wkt: None,
                proj_string: None,
            },
            target_crs: CoordinateReferenceSystem {
                epsg_code: Some(4326),
                name: "WGS 84".to_string(),
                crs_type: CrsType::Geographic,
                wkt: None,
                proj_string: None,
            },
            transform_type: TransformType::Helmert,
            parameters: serde_json::json!([100.0, 200.0, 300.0, 0.0, 0.0, 0.0, 1.0]),
            residual_error_m: None,
        };

        let point = [10.0, 20.0, 30.0];
        let result = apply_transform(&transform, point).unwrap();
        assert_eq!(result, [110.0, 220.0, 330.0]);
    }

    #[test]
    fn test_compute_residuals_identity() {
        let transform = GeoreferencingTransform {
            source_crs: CoordinateReferenceSystem {
                epsg_code: Some(4326),
                name: "WGS 84".to_string(),
                crs_type: CrsType::Geographic,
                wkt: None,
                proj_string: None,
            },
            target_crs: CoordinateReferenceSystem {
                epsg_code: Some(4326),
                name: "WGS 84".to_string(),
                crs_type: CrsType::Geographic,
                wkt: None,
                proj_string: None,
            },
            transform_type: TransformType::Identity,
            parameters: serde_json::json!({}),
            residual_error_m: None,
        };

        let source = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]];
        let target = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]];
        let rms = compute_residuals(&transform, &source, &target).unwrap();
        assert_eq!(rms, 0.0);
    }

    #[test]
    fn test_compute_residuals_with_error() {
        let transform = GeoreferencingTransform {
            source_crs: CoordinateReferenceSystem {
                epsg_code: Some(4326),
                name: "WGS 84".to_string(),
                crs_type: CrsType::Geographic,
                wkt: None,
                proj_string: None,
            },
            target_crs: CoordinateReferenceSystem {
                epsg_code: Some(4326),
                name: "WGS 84".to_string(),
                crs_type: CrsType::Geographic,
                wkt: None,
                proj_string: None,
            },
            transform_type: TransformType::Identity,
            parameters: serde_json::json!({}),
            residual_error_m: None,
        };

        let source = [[0.0, 0.0, 0.0]];
        let target = [[3.0, 4.0, 0.0]];
        let rms = compute_residuals(&transform, &source, &target).unwrap();
        assert_eq!(rms, 5.0); // sqrt(3^2 + 4^2) = 5
    }
}
