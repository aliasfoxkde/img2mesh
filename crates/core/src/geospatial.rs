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
}
