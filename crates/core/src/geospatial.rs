//! Coordinate Reference System (CRS) and georeferencing contracts.
//!
//! This module defines the typed boundary for geospatial coordinate systems,
//! transformations and accuracy records.

use crate::reconstruction::DensePointCloud;
use crate::relief::TriangleMesh;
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

/// A ground-control observation pairing a reconstructed source position with a
/// surveyed target position expressed in the transform's target frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GcpObservation {
    /// GCP identifier (matches [`GroundControlPoint::id`] when GCPs are declared separately).
    pub gcp_id: String,
    /// Position in the source frame (reconstruction coordinates).
    pub source_position: [f64; 3],
    /// Position in the target frame (surveyed coordinates).
    pub target_position: [f64; 3],
    /// Positional accuracy in meters (95% confidence), used as a prior weight
    /// (inverse variance) when fitting transforms. RTK/PPK fixes are typically
    /// 0.01-0.05 m; manual GCPs 0.1-1 m. `None` means unweighted.
    #[serde(default)]
    pub accuracy_m: Option<f64>,
}

/// Detailed residual report for georeferencing validation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResidualReport {
    /// Per-point residual distance in coordinate units, input order preserved.
    pub per_point: Vec<f64>,
    /// Root-mean-square residual.
    pub rms: f64,
    /// Mean residual.
    pub mean: f64,
    /// Maximum residual.
    pub max: f64,
    /// Number of points compared.
    pub point_count: usize,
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

/// Validate a flight path and its waypoints.
///
/// Checks: non-empty flight ID and waypoint list, sequential waypoint indices
/// starting at 0, latitude/longitude bounds, finite altitude, overlap
/// percentages in [0, 100], positive GSD, non-empty camera model and
/// waypoint timestamps, optional speed non-negative and heading in [0, 360).
pub fn validate_flight_path(path: &FlightPath) -> Result<(), String> {
    if path.flight_id.is_empty() {
        return Err("Flight ID cannot be empty".to_string());
    }
    if path.camera_model.is_empty() {
        return Err("Camera model cannot be empty".to_string());
    }
    if path.waypoints.is_empty() {
        return Err("Flight path has no waypoints".to_string());
    }
    if !(0.0..=100.0).contains(&path.forward_overlap) {
        return Err(format!(
            "Forward overlap {} is outside [0, 100]",
            path.forward_overlap
        ));
    }
    if !(0.0..=100.0).contains(&path.side_overlap) {
        return Err(format!(
            "Side overlap {} is outside [0, 100]",
            path.side_overlap
        ));
    }
    if !path.gsd_cm.is_finite() || path.gsd_cm <= 0.0 {
        return Err(format!("GSD {} cm/pixel must be positive", path.gsd_cm));
    }

    for (position, waypoint) in path.waypoints.iter().enumerate() {
        let label = format!("waypoint {}", waypoint.index);
        if waypoint.index as usize != position {
            return Err(format!(
                "Waypoint index {} is not sequential (expected {})",
                waypoint.index, position
            ));
        }
        if !(-90.0..=90.0).contains(&waypoint.latitude) {
            return Err(format!(
                "{label}: latitude {} is outside [-90, 90]",
                waypoint.latitude
            ));
        }
        if !(-180.0..=180.0).contains(&waypoint.longitude) {
            return Err(format!(
                "{label}: longitude {} is outside [-180, 180]",
                waypoint.longitude
            ));
        }
        if !waypoint.altitude.is_finite() {
            return Err(format!("{label}: altitude is not finite"));
        }
        if waypoint.timestamp.is_empty() {
            return Err(format!("{label}: timestamp is empty"));
        }
        if let Some(speed) = waypoint
            .speed
            .filter(|speed| !speed.is_finite() || *speed < 0.0)
        {
            return Err(format!("{label}: speed {speed} m/s is negative"));
        }
        if let Some(heading) = waypoint
            .heading
            .filter(|heading| !(0.0..360.0).contains(heading))
        {
            return Err(format!("{label}: heading {} is outside [0, 360)", heading));
        }
    }

    Ok(())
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

/// Parse and validate a 3×4 affine matrix from JSON.
fn affine_matrix(params: &serde_json::Value) -> Result<[[f64; 4]; 3], String> {
    let matrix = params
        .as_array()
        .ok_or("Affine transform requires a 3×4 matrix array")?;
    if matrix.len() != 3 {
        return Err(format!(
            "Affine matrix must have 3 rows, got {}",
            matrix.len()
        ));
    }

    let mut rows = [[0.0f64; 4]; 3];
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
        for j in 0..4 {
            rows[i][j] = row[j]
                .as_f64()
                .ok_or("Affine matrix contains non-numeric value")?;
        }
    }

    Ok(rows)
}

/// Apply an affine transform (3×4 matrix) to a point.
fn apply_affine_transform(params: &serde_json::Value, point: [f64; 3]) -> Result<[f64; 3], String> {
    let matrix = affine_matrix(params)?;
    let mut result = [0.0; 3];
    for i in 0..3 {
        result[i] = matrix[i][0] * point[0]
            + matrix[i][1] * point[1]
            + matrix[i][2] * point[2]
            + matrix[i][3];
    }

    Ok(result)
}

/// Parse Helmert parameters into `[tx, ty, tz, rx_deg, ry_deg, rz_deg, scale]`.
fn helmert_parameters(params: &serde_json::Value) -> Result<[f64; 7], String> {
    let arr = params
        .as_array()
        .ok_or("Helmert transform requires a 7-parameter array")?;
    if arr.len() != 7 {
        return Err(format!(
            "Helmert transform requires 7 parameters, got {}",
            arr.len()
        ));
    }

    Ok([
        arr[0]
            .as_f64()
            .ok_or("Helmert translation X is not numeric")?,
        arr[1]
            .as_f64()
            .ok_or("Helmert translation Y is not numeric")?,
        arr[2]
            .as_f64()
            .ok_or("Helmert translation Z is not numeric")?,
        arr[3].as_f64().ok_or("Helmert rotation X is not numeric")?,
        arr[4].as_f64().ok_or("Helmert rotation Y is not numeric")?,
        arr[5].as_f64().ok_or("Helmert rotation Z is not numeric")?,
        arr[6].as_f64().ok_or("Helmert scale is not numeric")?,
    ])
}

/// Build the 3×3 rotation matrix R = Rz·Ry·Rx from Helmert rotation angles (degrees).
fn helmert_rotation(params: &[f64; 7]) -> [[f64; 3]; 3] {
    let rx = params[3].to_radians();
    let ry = params[4].to_radians();
    let rz = params[5].to_radians();

    let cos_rx = rx.cos();
    let sin_rx = rx.sin();
    let cos_ry = ry.cos();
    let sin_ry = ry.sin();
    let cos_rz = rz.cos();
    let sin_rz = rz.sin();

    [
        [
            cos_rz * cos_ry,
            cos_rz * sin_ry * sin_rx - sin_rz * cos_rx,
            cos_rz * sin_ry * cos_rx + sin_rz * sin_rx,
        ],
        [
            sin_rz * cos_ry,
            sin_rz * sin_ry * sin_rx + cos_rz * cos_rx,
            sin_rz * sin_ry * cos_rx - cos_rz * sin_rx,
        ],
        [-sin_ry, cos_ry * sin_rx, cos_ry * cos_rx],
    ]
}

/// Apply a Helmert transform (7-parameter: 3 translations, 3 rotations, 1 scale) to a point.
fn apply_helmert_transform(
    params: &serde_json::Value,
    point: [f64; 3],
) -> Result<[f64; 3], String> {
    let helmert = helmert_parameters(params)?;
    let rotation = helmert_rotation(&helmert);
    let scale = helmert[6];

    let x = scale
        * (rotation[0][0] * point[0] + rotation[0][1] * point[1] + rotation[0][2] * point[2])
        + helmert[0];
    let y = scale
        * (rotation[1][0] * point[0] + rotation[1][1] * point[1] + rotation[1][2] * point[2])
        + helmert[1];
    let z = scale
        * (rotation[2][0] * point[0] + rotation[2][1] * point[1] + rotation[2][2] * point[2])
        + helmert[2];

    Ok([x, y, z])
}

/// Compute residual errors between transformed points and ground truth.
///
/// Returns the RMS (root mean square) error in coordinate units.
pub fn compute_residuals(
    transform: &GeoreferencingTransform,
    source_points: &[[f64; 3]],
    target_points: &[[f64; 3]],
) -> Result<f64, String> {
    compute_residual_report(transform, source_points, target_points).map(|report| report.rms)
}

/// Compute a detailed residual report between transformed source points and targets.
///
/// Per-point residuals are Euclidean distances in coordinate units; `rms`,
/// `mean` and `max` summarize the distribution.
pub fn compute_residual_report(
    transform: &GeoreferencingTransform,
    source_points: &[[f64; 3]],
    target_points: &[[f64; 3]],
) -> Result<ResidualReport, String> {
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

    let mut per_point = Vec::with_capacity(source_points.len());
    for (src, tgt) in source_points.iter().zip(target_points.iter()) {
        let transformed = apply_transform(transform, *src)?;
        let dx = transformed[0] - tgt[0];
        let dy = transformed[1] - tgt[1];
        let dz = transformed[2] - tgt[2];
        per_point.push((dx * dx + dy * dy + dz * dz).sqrt());
    }

    let count = per_point.len() as f64;
    let sum: f64 = per_point.iter().sum();
    let sum_squared: f64 = per_point.iter().map(|value| value * value).sum();
    let max = per_point
        .iter()
        .fold(f64::NEG_INFINITY, |acc, value| acc.max(*value));

    Ok(ResidualReport {
        per_point,
        rms: (sum_squared / count).sqrt(),
        mean: sum / count,
        max,
        point_count: source_points.len(),
    })
}

/// Compute residuals from ground-control observations.
///
/// Each observation's source position is transformed and compared with its
/// surveyed target position.
pub fn compute_gcp_residuals(
    transform: &GeoreferencingTransform,
    observations: &[GcpObservation],
) -> Result<ResidualReport, String> {
    if observations.is_empty() {
        return Err("Cannot compute residuals for empty GCP observation set".to_string());
    }

    let source: Vec<[f64; 3]> = observations
        .iter()
        .map(|observation| observation.source_position)
        .collect();
    let target: Vec<[f64; 3]> = observations
        .iter()
        .map(|observation| observation.target_position)
        .collect();
    compute_residual_report(transform, &source, &target)
}

/// Apply the linear (rotation/scale) part of a transform to a direction vector.
///
/// Translation is ignored and the result is renormalized. Georeferencing
/// transforms are expected to be rigid or rigid-plus-uniform-scale; shear is
/// approximated by the linear part alone.
pub fn transform_direction(
    transform: &GeoreferencingTransform,
    direction: [f64; 3],
) -> Result<[f64; 3], String> {
    let rotated = match transform.transform_type {
        TransformType::Identity => direction,
        TransformType::Affine => {
            let matrix = affine_matrix(&transform.parameters)?;
            [
                matrix[0][0] * direction[0]
                    + matrix[0][1] * direction[1]
                    + matrix[0][2] * direction[2],
                matrix[1][0] * direction[0]
                    + matrix[1][1] * direction[1]
                    + matrix[1][2] * direction[2],
                matrix[2][0] * direction[0]
                    + matrix[2][1] * direction[1]
                    + matrix[2][2] * direction[2],
            ]
        }
        TransformType::Helmert => {
            let helmert = helmert_parameters(&transform.parameters)?;
            let rotation = helmert_rotation(&helmert);
            [
                rotation[0][0] * direction[0]
                    + rotation[0][1] * direction[1]
                    + rotation[0][2] * direction[2],
                rotation[1][0] * direction[0]
                    + rotation[1][1] * direction[1]
                    + rotation[1][2] * direction[2],
                rotation[2][0] * direction[0]
                    + rotation[2][1] * direction[1]
                    + rotation[2][2] * direction[2],
            ]
        }
        TransformType::Proj => {
            return Err("PROJ pipeline transforms require external CRS library".to_string());
        }
    };

    let norm = (rotated[0] * rotated[0] + rotated[1] * rotated[1] + rotated[2] * rotated[2]).sqrt();
    if !norm.is_finite() {
        return Err("Direction transform produced a non-finite result".to_string());
    }
    if norm == 0.0 {
        // Degenerate input direction: preserve it instead of dividing by zero.
        return Ok([0.0; 3]);
    }

    Ok([rotated[0] / norm, rotated[1] / norm, rotated[2] / norm])
}

/// Apply a georeferencing transform to every point of a dense point cloud.
///
/// Positions use the full transform; normals are rotated by the linear part
/// and renormalized. Colors and confidence are preserved and the coordinate
/// frame is updated to the target CRS name.
pub fn transform_point_cloud(
    transform: &GeoreferencingTransform,
    cloud: &DensePointCloud,
) -> Result<DensePointCloud, String> {
    let mut positions = Vec::with_capacity(cloud.positions.len());
    for point in &cloud.positions {
        positions.push(apply_transform(transform, *point)?);
    }

    let mut normals = Vec::with_capacity(cloud.normals.len());
    for normal in &cloud.normals {
        let direction = [normal[0] as f64, normal[1] as f64, normal[2] as f64];
        let rotated = transform_direction(transform, direction)?;
        normals.push([rotated[0] as f32, rotated[1] as f32, rotated[2] as f32]);
    }

    Ok(DensePointCloud {
        positions,
        colors: cloud.colors.clone(),
        normals,
        confidence: cloud.confidence.clone(),
        coordinate_frame: transform.target_crs.name.clone(),
    })
}

/// Apply a georeferencing transform to every vertex of a triangle mesh.
///
/// Vertex positions use the full transform; triangle indices are preserved.
/// The returned mesh carries the target CRS name in its coordinate frame.
pub fn transform_mesh(
    transform: &GeoreferencingTransform,
    mesh: &TriangleMesh,
) -> Result<TriangleMesh, String> {
    let mut vertices = Vec::with_capacity(mesh.vertices.len());
    for vertex in &mesh.vertices {
        let position = [vertex[0] as f64, vertex[1] as f64, vertex[2] as f64];
        let transformed = apply_transform(transform, position)?;
        vertices.push([
            transformed[0] as f32,
            transformed[1] as f32,
            transformed[2] as f32,
        ]);
    }

    Ok(TriangleMesh {
        vertices,
        triangles: mesh.triangles.clone(),
    })
}

/// Solve a square linear system with Gaussian elimination and partial pivoting.
pub(crate) fn solve_linear_system(
    mut matrix: Vec<Vec<f64>>,
    mut rhs: Vec<f64>,
) -> Result<Vec<f64>, String> {
    let size = rhs.len();
    if matrix.len() != size {
        return Err(format!(
            "Linear system size mismatch: {} rows vs {} right-hand side",
            matrix.len(),
            size
        ));
    }

    for col in 0..size {
        let mut pivot = col;
        for row in col + 1..size {
            if matrix[row][col].abs() > matrix[pivot][col].abs() {
                pivot = row;
            }
        }
        if matrix[pivot][col].abs() < 1e-12 {
            return Err("Linear system is singular or ill-conditioned".to_string());
        }
        matrix.swap(col, pivot);
        rhs.swap(col, pivot);

        for row in col + 1..size {
            let factor = matrix[row][col] / matrix[col][col];
            for j in col..size {
                matrix[row][j] -= factor * matrix[col][j];
            }
            rhs[row] -= factor * rhs[col];
        }
    }

    let mut solution = vec![0.0; size];
    for row in (0..size).rev() {
        let mut sum = rhs[row];
        for j in row + 1..size {
            sum -= matrix[row][j] * solution[j];
        }
        solution[row] = sum / matrix[row][row];
    }
    Ok(solution)
}

/// Validate point pairs for transform fitting.
fn validate_point_pairs(
    source: &[[f64; 3]],
    target: &[[f64; 3]],
    minimum: usize,
) -> Result<(), String> {
    if source.len() != target.len() {
        return Err(format!(
            "Point count mismatch: {} source vs {} target",
            source.len(),
            target.len()
        ));
    }
    if source.len() < minimum {
        return Err(format!(
            "Transform fitting requires at least {} point pairs, got {}",
            minimum,
            source.len()
        ));
    }
    for (index, (src, tgt)) in source.iter().zip(target.iter()).enumerate() {
        if !src.iter().chain(tgt.iter()).all(|value| value.is_finite()) {
            return Err(format!("Point pair {} contains non-finite values", index));
        }
    }
    Ok(())
}

/// Derive the least-squares weight (inverse variance) for an observation.
///
/// RTK/PPK fixes (centimetre accuracy) receive much higher weight than manual
/// GCPs (metre accuracy). `None` accuracy means unweighted (w = 1).
pub fn observation_weight(accuracy_m: Option<f64>) -> Result<f64, String> {
    match accuracy_m {
        None => Ok(1.0),
        Some(accuracy) if accuracy.is_finite() && accuracy > 0.0 => Ok(1.0 / (accuracy * accuracy)),
        Some(accuracy) => Err(format!(
            "Observation accuracy {accuracy} m must be positive"
        )),
    }
}

/// Fit an affine 3×4 transform with per-observation weights by least squares.
///
/// Each output coordinate is solved independently from the weighted normal
/// equations of the design matrix `[x, y, z, 1]`. Requires at least 4 point
/// pairs and one positive finite weight per pair.
pub fn fit_affine_transform_weighted(
    source: &[[f64; 3]],
    target: &[[f64; 3]],
    weights: &[f64],
) -> Result<[[f64; 4]; 3], String> {
    validate_point_pairs(source, target, 4)?;
    if weights.len() != source.len() {
        return Err(format!(
            "Weight count mismatch: {} weights vs {} point pairs",
            weights.len(),
            source.len()
        ));
    }
    for (index, weight) in weights.iter().enumerate() {
        if !weight.is_finite() || *weight <= 0.0 {
            return Err(format!(
                "Weight {weight} at index {index} must be positive and finite"
            ));
        }
    }

    let mut matrix = [[0.0f64; 4]; 3];
    for coordinate in 0..3 {
        let mut normal = vec![vec![0.0f64; 4]; 4];
        let mut rhs = vec![0.0f64; 4];
        for ((src, tgt), &weight) in source.iter().zip(target.iter()).zip(weights.iter()) {
            let row = [src[0], src[1], src[2], 1.0];
            for r in 0..4 {
                rhs[r] += weight * row[r] * tgt[coordinate];
                for c in 0..4 {
                    normal[r][c] += weight * row[r] * row[c];
                }
            }
        }
        let solution = solve_linear_system(normal, rhs)?;
        matrix[coordinate] = [solution[0], solution[1], solution[2], solution[3]];
    }
    Ok(matrix)
}

/// Fit an affine 3×4 transform mapping source points to target points by least squares.
///
/// Each output coordinate is solved independently from the normal equations of
/// the design matrix `[x, y, z, 1]`. Requires at least 4 point pairs.
pub fn fit_affine_transform(
    source: &[[f64; 3]],
    target: &[[f64; 3]],
) -> Result<[[f64; 4]; 3], String> {
    let weights = vec![1.0; source.len()];
    fit_affine_transform_weighted(source, target, &weights)
}

/// Apply Helmert parameters `[tx, ty, tz, rx_deg, ry_deg, rz_deg, scale]` to a point.
fn apply_helmert_values(params: &[f64; 7], point: [f64; 3]) -> [f64; 3] {
    let rotation = helmert_rotation(params);
    let scale = params[6];
    [
        scale * (rotation[0][0] * point[0] + rotation[0][1] * point[1] + rotation[0][2] * point[2])
            + params[0],
        scale * (rotation[1][0] * point[0] + rotation[1][1] * point[1] + rotation[1][2] * point[2])
            + params[1],
        scale * (rotation[2][0] * point[0] + rotation[2][1] * point[1] + rotation[2][2] * point[2])
            + params[2],
    ]
}

/// Fit a Helmert 7-parameter transform `[tx, ty, tz, rx_deg, ry_deg, rz_deg, scale]`
/// with per-observation weights from source/target point pairs using
/// Gauss-Newton iteration with a numerical Jacobian.
///
/// Residuals and Jacobian rows are scaled by the square root of each
/// observation's weight, so high-accuracy observations (RTK/PPK) dominate the
/// fit. The initial estimate aligns centroids and matches RMS radii for scale.
/// Requires at least 3 point pairs and one positive finite weight per pair.
pub fn fit_helmert_transform_weighted(
    source: &[[f64; 3]],
    target: &[[f64; 3]],
    weights: &[f64],
) -> Result<[f64; 7], String> {
    validate_point_pairs(source, target, 3)?;
    if weights.len() != source.len() {
        return Err(format!(
            "Weight count mismatch: {} weights vs {} point pairs",
            weights.len(),
            source.len()
        ));
    }
    for (index, weight) in weights.iter().enumerate() {
        if !weight.is_finite() || *weight <= 0.0 {
            return Err(format!(
                "Weight {weight} at index {index} must be positive and finite"
            ));
        }
    }

    let count = source.len() as f64;
    let source_centroid: [f64; 3] = [
        source.iter().map(|point| point[0]).sum::<f64>() / count,
        source.iter().map(|point| point[1]).sum::<f64>() / count,
        source.iter().map(|point| point[2]).sum::<f64>() / count,
    ];
    let target_centroid: [f64; 3] = [
        target.iter().map(|point| point[0]).sum::<f64>() / count,
        target.iter().map(|point| point[1]).sum::<f64>() / count,
        target.iter().map(|point| point[2]).sum::<f64>() / count,
    ];
    let source_radius: f64 = source
        .iter()
        .map(|point| {
            let dx = point[0] - source_centroid[0];
            let dy = point[1] - source_centroid[1];
            let dz = point[2] - source_centroid[2];
            dx * dx + dy * dy + dz * dz
        })
        .sum::<f64>()
        .sqrt()
        / count.sqrt();
    let target_radius: f64 = target
        .iter()
        .map(|point| {
            let dx = point[0] - target_centroid[0];
            let dy = point[1] - target_centroid[1];
            let dz = point[2] - target_centroid[2];
            dx * dx + dy * dy + dz * dz
        })
        .sum::<f64>()
        .sqrt()
        / count.sqrt();
    let initial_scale = if source_radius > 1e-12 {
        target_radius / source_radius
    } else {
        1.0
    };

    let mut params = [
        target_centroid[0] - source_centroid[0],
        target_centroid[1] - source_centroid[1],
        target_centroid[2] - source_centroid[2],
        0.0,
        0.0,
        0.0,
        initial_scale,
    ];

    let residual_norm = |params: &[f64; 7]| -> f64 {
        source
            .iter()
            .zip(target.iter())
            .zip(weights.iter())
            .map(|((src, tgt), &weight)| {
                let transformed = apply_helmert_values(params, *src);
                let dx = transformed[0] - tgt[0];
                let dy = transformed[1] - tgt[1];
                let dz = transformed[2] - tgt[2];
                weight * (dx * dx + dy * dy + dz * dz)
            })
            .sum::<f64>()
    };

    let mut previous_norm = residual_norm(&params);
    for _ in 0..200 {
        // Numerical Jacobian (central differences) of the residual vector.
        let mut jacobian = vec![vec![0.0f64; 7]; source.len() * 3];
        for parameter in 0..7 {
            let step = 1e-6;
            let mut plus = params;
            let mut minus = params;
            plus[parameter] += step;
            minus[parameter] -= step;
            for (index, ((src, _), &weight)) in source
                .iter()
                .zip(target.iter())
                .zip(weights.iter())
                .enumerate()
            {
                let scale = weight.sqrt();
                let transformed_plus = apply_helmert_values(&plus, *src);
                let transformed_minus = apply_helmert_values(&minus, *src);
                for coordinate in 0..3 {
                    jacobian[index * 3 + coordinate][parameter] = scale
                        * (transformed_plus[coordinate] - transformed_minus[coordinate])
                        / (2.0 * step);
                }
            }
        }

        // Residual vector: transformed minus target.
        let residual: Vec<f64> = source
            .iter()
            .zip(target.iter())
            .zip(weights.iter())
            .flat_map(|((src, tgt), &weight)| {
                let transformed = apply_helmert_values(&params, *src);
                let scale = weight.sqrt();
                [
                    scale * (transformed[0] - tgt[0]),
                    scale * (transformed[1] - tgt[1]),
                    scale * (transformed[2] - tgt[2]),
                ]
            })
            .collect();

        // Normal equations: (JᵀJ) δ = -Jᵀr.
        let mut normal = vec![vec![0.0f64; 7]; 7];
        let mut rhs = vec![0.0f64; 7];
        for r in 0..7 {
            for (index, row) in jacobian.iter().enumerate() {
                rhs[r] -= row[r] * residual[index];
            }
            for c in 0..7 {
                normal[r][c] = jacobian.iter().map(|row| row[r] * row[c]).sum::<f64>();
            }
        }

        let delta = solve_linear_system(normal, rhs)?;
        for parameter in 0..7 {
            params[parameter] += delta[parameter];
        }

        let current_norm = residual_norm(&params);
        let step_norm = delta.iter().map(|value| value * value).sum::<f64>().sqrt();
        if step_norm < 1e-12 || (previous_norm - current_norm).abs() < 1e-14 {
            break;
        }
        previous_norm = current_norm;
    }

    Ok(params)
}

/// Fit a Helmert 7-parameter transform `[tx, ty, tz, rx_deg, ry_deg, rz_deg, scale]`
/// from source/target point pairs using Gauss-Newton iteration with a numerical
/// Jacobian.
///
/// The initial estimate aligns centroids and matches RMS radii for scale.
/// Requires at least 3 point pairs.
pub fn fit_helmert_transform(source: &[[f64; 3]], target: &[[f64; 3]]) -> Result<[f64; 7], String> {
    let weights = vec![1.0; source.len()];
    fit_helmert_transform_weighted(source, target, &weights)
}

/// Fit transform parameters from ground-control observations.
///
/// Returns the JSON parameters for the requested transform type: a 3×4 matrix
/// for affine, a 7-element array for Helmert. Identity and PROJ transforms
/// cannot be fitted and are rejected.
pub fn fit_transform_parameters(
    observations: &[GcpObservation],
    transform_type: TransformType,
) -> Result<serde_json::Value, String> {
    if observations.is_empty() {
        return Err("Cannot fit transform from empty GCP observation set".to_string());
    }
    let source: Vec<[f64; 3]> = observations
        .iter()
        .map(|observation| observation.source_position)
        .collect();
    let target: Vec<[f64; 3]> = observations
        .iter()
        .map(|observation| observation.target_position)
        .collect();
    let weights = vec![1.0; observations.len()];
    fit_transform_from_points(&source, &target, &weights, transform_type)
}

/// Fit transform parameters from ground-control observations, weighting each
/// observation by its declared accuracy (inverse variance).
///
/// This is the RTK/PPK prior path: centimetre-accurate RTK/PPK fixes dominate
/// the fit over metre-accurate manual GCPs. Observations without `accuracy_m`
/// contribute unit weight.
pub fn fit_transform_parameters_weighted(
    observations: &[GcpObservation],
    transform_type: TransformType,
) -> Result<serde_json::Value, String> {
    if observations.is_empty() {
        return Err("Cannot fit transform from empty GCP observation set".to_string());
    }
    let source: Vec<[f64; 3]> = observations
        .iter()
        .map(|observation| observation.source_position)
        .collect();
    let target: Vec<[f64; 3]> = observations
        .iter()
        .map(|observation| observation.target_position)
        .collect();
    let weights: Vec<f64> = observations
        .iter()
        .map(|observation| observation_weight(observation.accuracy_m))
        .collect::<Result<Vec<f64>, String>>()?;
    fit_transform_from_points(&source, &target, &weights, transform_type)
}

/// Dispatch a weighted fit to the affine or Helmert solver.
fn fit_transform_from_points(
    source: &[[f64; 3]],
    target: &[[f64; 3]],
    weights: &[f64],
    transform_type: TransformType,
) -> Result<serde_json::Value, String> {
    match transform_type {
        TransformType::Affine => {
            let matrix = fit_affine_transform_weighted(source, target, weights)?;
            Ok(serde_json::json!(matrix))
        }
        TransformType::Helmert => {
            let params = fit_helmert_transform_weighted(source, target, weights)?;
            Ok(serde_json::json!(params))
        }
        TransformType::Identity => {
            Err("Identity transform cannot be fitted; provide parameters explicitly".to_string())
        }
        TransformType::Proj => Err("PROJ pipeline transforms cannot be fitted".to_string()),
    }
}

/// Convert a point between WGS84 geographic (EPSG:4326) and Web Mercator
/// projected (EPSG:3857) coordinate reference systems.
///
/// Supports:
/// - WGS84 (lat/lon in degrees) → Web Mercator (x/y in meters)
/// - Web Mercator (x/y in meters) → WGS84 (lat/lon in degrees)
/// - Identity (same CRS)
///
/// The conversion uses the standard Mercator projection formulas with the
/// WGS84 semi-major axis (6378137.0 m). Latitudes beyond ±85.06 degrees are
/// rejected for Web Mercator (the projection diverges at the poles).
pub fn convert_crs_point(
    point: [f64; 3],
    source_crs: &CoordinateReferenceSystem,
    target_crs: &CoordinateReferenceSystem,
) -> Result<[f64; 3], String> {
    validate_crs(source_crs)?;
    validate_crs(target_crs)?;

    let source_is_wgs84 = source_crs.epsg_code == Some(4326);
    let source_is_web_mercator = source_crs.epsg_code == Some(3857);
    let target_is_wgs84 = target_crs.epsg_code == Some(4326);
    let target_is_web_mercator = target_crs.epsg_code == Some(3857);

    if source_is_wgs84 && target_is_web_mercator {
        let (lat, lon, alt) = (point[0], point[1], point[2]);
        let (x, y) = wgs84_to_web_mercator(lat, lon)?;
        Ok([x, y, alt])
    } else if source_is_web_mercator && target_is_wgs84 {
        let (x, y, alt) = (point[0], point[1], point[2]);
        let (lat, lon) = web_mercator_to_wgs84(x, y)?;
        Ok([lat, lon, alt])
    } else if source_crs.epsg_code == target_crs.epsg_code {
        Ok(point)
    } else {
        Err(format!(
            "CRS conversion from EPSG:{} to EPSG:{} is not supported; only WGS84 (4326) ↔ Web Mercator (3857) is implemented",
            source_crs.epsg_code.unwrap_or(0),
            target_crs.epsg_code.unwrap_or(0)
        ))
    }
}

/// Convert WGS84 geographic coordinates (lat/lon in degrees) to Web Mercator
/// projected coordinates (x/y in meters).
///
/// Uses the standard Mercator projection formulas with the WGS84 ellipsoid.
/// Latitudes beyond ±85.06 degrees are rejected (the projection diverges).
fn wgs84_to_web_mercator(lat: f64, lon: f64) -> Result<(f64, f64), String> {
    let max_lat = 85.06;
    if lat.abs() > max_lat {
        return Err(format!(
            "Latitude {} exceeds Web Mercator limit of ±{} degrees",
            lat, max_lat
        ));
    }

    let a = 6378137.0;
    let lat_rad = lat.to_radians();
    let lon_rad = lon.to_radians();

    let x = a * lon_rad;
    let y = a * (std::f64::consts::PI / 4.0 + lat_rad / 2.0).tan().ln();

    Ok((x, y))
}

/// Convert Web Mercator projected coordinates (x/y in meters) to WGS84
/// geographic coordinates (lat/lon in degrees).
///
/// Uses the inverse Mercator projection formulas with the WGS84 ellipsoid.
fn web_mercator_to_wgs84(x: f64, y: f64) -> Result<(f64, f64), String> {
    let a = 6378137.0;
    let lon_rad = x / a;
    let lat_rad = 2.0 * (y / a).exp().atan() - std::f64::consts::PI / 2.0;

    let lat = lat_rad.to_degrees();
    let lon = lon_rad.to_degrees();

    Ok((lat, lon))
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

    fn test_transform(
        transform_type: TransformType,
        parameters: serde_json::Value,
    ) -> GeoreferencingTransform {
        GeoreferencingTransform {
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
            transform_type,
            parameters,
            residual_error_m: None,
        }
    }

    fn test_cloud() -> DensePointCloud {
        DensePointCloud {
            positions: vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            colors: vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[1.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            confidence: vec![0.9, 0.8],
            coordinate_frame: "local".to_string(),
        }
    }

    #[test]
    fn test_transform_point_cloud_identity() {
        let transform = test_transform(TransformType::Identity, serde_json::json!({}));
        let cloud = test_cloud();
        let result = transform_point_cloud(&transform, &cloud).unwrap();
        assert_eq!(result.positions, cloud.positions);
        assert_eq!(result.normals, cloud.normals);
        assert_eq!(result.colors, cloud.colors);
        assert_eq!(result.confidence, cloud.confidence);
        assert_eq!(result.coordinate_frame, "WGS 84");
    }

    #[test]
    fn test_transform_point_cloud_affine_rotates_normals() {
        // 90° rotation about Z plus translation.
        let transform = test_transform(
            TransformType::Affine,
            serde_json::json!([
                [0.0, -1.0, 0.0, 100.0],
                [1.0, 0.0, 0.0, 200.0],
                [0.0, 0.0, 1.0, 300.0]
            ]),
        );
        let cloud = test_cloud();
        let result = transform_point_cloud(&transform, &cloud).unwrap();
        assert_eq!(result.positions[0], [100.0, 201.0, 300.0]);
        assert_eq!(result.positions[1], [99.0, 200.0, 300.0]);
        // Normal [1,0,0] rotates to [0,1,0] under the linear part.
        assert_eq!(result.normals[0], [0.0, 1.0, 0.0]);
        assert_eq!(result.coordinate_frame, "WGS 84");
    }

    #[test]
    fn test_transform_direction_helmert_rotation() {
        // 90° rotation about Z maps the x-axis onto the y-axis.
        let transform = test_transform(
            TransformType::Helmert,
            serde_json::json!([0.0, 0.0, 0.0, 0.0, 0.0, 90.0, 1.0]),
        );
        let result = transform_direction(&transform, [1.0, 0.0, 0.0]).unwrap();
        assert!(result[0].abs() < 1e-12);
        assert!((result[1] - 1.0).abs() < 1e-12);
        assert!(result[2].abs() < 1e-12);
    }

    #[test]
    fn test_transform_direction_zero_preserved() {
        let transform = test_transform(TransformType::Identity, serde_json::json!({}));
        assert_eq!(
            transform_direction(&transform, [0.0, 0.0, 0.0]).unwrap(),
            [0.0; 3]
        );
    }

    #[test]
    fn test_compute_residual_report() {
        let transform = test_transform(TransformType::Identity, serde_json::json!({}));
        let source = [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]];
        let target = [[3.0, 4.0, 0.0], [0.0, 0.0, 12.0]];
        let report = compute_residual_report(&transform, &source, &target).unwrap();
        assert_eq!(report.per_point, vec![5.0, 12.0]);
        assert_eq!(report.point_count, 2);
        assert!((report.rms - 84.5f64.sqrt()).abs() < 1e-12);
        assert!((report.mean - 8.5).abs() < 1e-12);
        assert_eq!(report.max, 12.0);
    }

    #[test]
    fn test_compute_gcp_residuals() {
        let transform = test_transform(
            TransformType::Affine,
            serde_json::json!([
                [1.0, 0.0, 0.0, 10.0],
                [0.0, 1.0, 0.0, 20.0],
                [0.0, 0.0, 1.0, 30.0]
            ]),
        );
        let observations = vec![
            GcpObservation {
                gcp_id: "gcp-1".to_string(),
                source_position: [0.0, 0.0, 0.0],
                target_position: [10.0, 20.0, 30.0],
                accuracy_m: None,
            },
            GcpObservation {
                gcp_id: "gcp-2".to_string(),
                source_position: [1.0, 2.0, 3.0],
                target_position: [11.0, 23.0, 33.0],
                accuracy_m: None,
            },
        ];
        let report = compute_gcp_residuals(&transform, &observations).unwrap();
        assert_eq!(report.per_point, vec![0.0, 1.0]);
        assert_eq!(report.point_count, 2);

        assert!(compute_gcp_residuals(&transform, &[]).is_err());
    }

    #[test]
    fn test_fit_affine_transform_recovers_known_matrix() {
        // Known affine: rotation 90° about Z plus translation [10, 20, 30].
        let source = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 1.0],
            [2.0, -1.0, 0.5],
        ];
        let target: Vec<[f64; 3]> = source
            .iter()
            .map(|point| [-point[1] + 10.0, point[0] + 20.0, point[2] + 30.0])
            .collect();

        let matrix = fit_affine_transform(&source, &target).unwrap();
        let expected = [
            [0.0, -1.0, 0.0, 10.0],
            [1.0, 0.0, 0.0, 20.0],
            [0.0, 0.0, 1.0, 30.0],
        ];
        for i in 0..3 {
            for j in 0..4 {
                assert!(
                    (matrix[i][j] - expected[i][j]).abs() < 1e-9,
                    "matrix[{i}][{}] = {} != {}",
                    j,
                    matrix[i][j],
                    expected[i][j]
                );
            }
        }
    }

    #[test]
    fn test_fit_affine_transform_requires_four_pairs() {
        let source = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let target = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        assert!(fit_affine_transform(&source, &target).is_err());
    }

    #[test]
    fn test_fit_affine_transform_rejects_mismatched_counts() {
        let source = [[0.0, 0.0, 0.0]; 4];
        let target = [[1.0, 0.0, 0.0]; 3];
        assert!(fit_affine_transform(&source, &target).is_err());
    }

    #[test]
    fn test_fit_helmert_transform_recovers_known_parameters() {
        // Known Helmert: translation [5, -3, 7], rotation (10°, 20°, 30°), scale 2.
        let params = [5.0, -3.0, 7.0, 10.0, 20.0, 30.0, 2.0];
        let source = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
        ];
        let target: Vec<[f64; 3]> = source
            .iter()
            .map(|point| apply_helmert_values(&params, *point))
            .collect();

        let fitted = fit_helmert_transform(&source, &target).unwrap();
        for i in 0..7 {
            assert!(
                (fitted[i] - params[i]).abs() < 1e-6,
                "parameter {} = {} != {}",
                i,
                fitted[i],
                params[i]
            );
        }
    }

    #[test]
    fn test_fit_helmert_transform_requires_three_pairs() {
        let source = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let target = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        assert!(fit_helmert_transform(&source, &target).is_err());
    }

    #[test]
    fn test_fit_transform_parameters_dispatch() {
        let observations = vec![
            GcpObservation {
                gcp_id: "a".to_string(),
                source_position: [0.0, 0.0, 0.0],
                target_position: [10.0, 20.0, 30.0],
                accuracy_m: None,
            },
            GcpObservation {
                gcp_id: "b".to_string(),
                source_position: [1.0, 0.0, 0.0],
                target_position: [10.0, 30.0, 30.0],
                accuracy_m: None,
            },
            GcpObservation {
                gcp_id: "c".to_string(),
                source_position: [0.0, 1.0, 0.0],
                target_position: [9.0, 20.0, 30.0],
                accuracy_m: None,
            },
            GcpObservation {
                gcp_id: "d".to_string(),
                source_position: [0.0, 0.0, 1.0],
                target_position: [10.0, 20.0, 40.0],
                accuracy_m: None,
            },
        ];

        let affine = fit_transform_parameters(&observations, TransformType::Affine).unwrap();
        assert!(affine.is_array());
        assert_eq!(affine.as_array().unwrap().len(), 3);

        let helmert = fit_transform_parameters(&observations, TransformType::Helmert).unwrap();
        assert_eq!(helmert.as_array().unwrap().len(), 7);

        assert!(fit_transform_parameters(&observations, TransformType::Identity).is_err());
        assert!(fit_transform_parameters(&observations, TransformType::Proj).is_err());
        assert!(fit_transform_parameters(&[], TransformType::Affine).is_err());
    }

    #[test]
    fn test_fit_transform_round_trips_through_apply() {
        // Fit an affine from noisy observations, then verify the fitted
        // transform reproduces the targets within tolerance.
        let source = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 1.0, 0.0],
        ];
        let target: Vec<[f64; 3]> = source
            .iter()
            .map(|point| [point[0] * 2.0 + 1.0, point[1] * 0.5 - 2.0, point[2] + 3.0])
            .collect();
        let observations: Vec<GcpObservation> = source
            .iter()
            .zip(target.iter())
            .enumerate()
            .map(|(index, (src, tgt))| GcpObservation {
                gcp_id: format!("gcp-{index}"),
                source_position: *src,
                target_position: *tgt,
                accuracy_m: None,
            })
            .collect();

        let parameters = fit_transform_parameters(&observations, TransformType::Affine).unwrap();
        let transform = test_transform(TransformType::Affine, parameters);
        let report = compute_gcp_residuals(&transform, &observations).unwrap();
        assert!(report.max < 1e-9, "max residual {}", report.max);
    }

    fn wgs84_crs() -> CoordinateReferenceSystem {
        CoordinateReferenceSystem {
            epsg_code: Some(4326),
            name: "WGS 84".to_string(),
            crs_type: CrsType::Geographic,
            wkt: None,
            proj_string: None,
        }
    }

    fn web_mercator_crs() -> CoordinateReferenceSystem {
        CoordinateReferenceSystem {
            epsg_code: Some(3857),
            name: "WGS 84 / Pseudo-Mercator".to_string(),
            crs_type: CrsType::Projected,
            wkt: None,
            proj_string: Some("+proj=merc +a=6378137 +b=6378137 +lat_ts=0 +lon_0=0 +x_0=0 +y_0=0 +k=1 +units=m +nadgrids=@null +wktext +no_defs".to_string()),
        }
    }

    #[test]
    fn test_convert_crs_wgs84_to_web_mercator() {
        // Known reference: lat 45°, lon 90° → x ≈ 10018754.17 m, y ≈ 5621521.49 m
        let point = [45.0, 90.0, 100.0];
        let result = convert_crs_point(point, &wgs84_crs(), &web_mercator_crs()).unwrap();
        assert!((result[0] - 10018754.17).abs() < 0.1, "x = {}", result[0]);
        assert!((result[1] - 5621521.49).abs() < 0.1, "y = {}", result[1]);
        assert_eq!(result[2], 100.0, "altitude preserved");
    }

    #[test]
    fn test_convert_crs_web_mercator_to_wgs84() {
        // Known reference: x ≈ 10018754.17 m, y ≈ 5621521.49 m → lat 45°, lon 90°
        let point = [10018754.17, 5621521.49, 100.0];
        let result = convert_crs_point(point, &web_mercator_crs(), &wgs84_crs()).unwrap();
        assert!((result[0] - 45.0).abs() < 1e-6, "lat = {}", result[0]);
        assert!((result[1] - 90.0).abs() < 1e-6, "lon = {}", result[1]);
        assert_eq!(result[2], 100.0, "altitude preserved");
    }

    #[test]
    fn test_convert_crs_round_trip() {
        let original = [37.7749, -122.4194, 50.0];
        let forward = convert_crs_point(original, &wgs84_crs(), &web_mercator_crs()).unwrap();
        let backward = convert_crs_point(forward, &web_mercator_crs(), &wgs84_crs()).unwrap();
        assert!((backward[0] - original[0]).abs() < 1e-9);
        assert!((backward[1] - original[1]).abs() < 1e-9);
        assert_eq!(backward[2], original[2]);
    }

    #[test]
    fn test_convert_crs_rejects_polar_latitude() {
        let point = [89.0, 0.0, 0.0];
        let err = convert_crs_point(point, &wgs84_crs(), &web_mercator_crs())
            .expect_err("polar latitude should fail");
        assert!(err.contains("85.06"), "unexpected error: {err}");
    }

    #[test]
    fn test_convert_crs_rejects_unsupported_pair() {
        let utm_crs = CoordinateReferenceSystem {
            epsg_code: Some(32633),
            name: "WGS 84 / UTM zone 33N".to_string(),
            crs_type: CrsType::Projected,
            wkt: None,
            proj_string: Some("+proj=utm +zone=33 +datum=WGS84".to_string()),
        };
        let err = convert_crs_point([0.0, 0.0, 0.0], &wgs84_crs(), &utm_crs)
            .expect_err("UTM conversion should fail");
        assert!(err.contains("not supported"), "unexpected error: {err}");
    }

    #[test]
    fn test_convert_crs_identity() {
        let point = [1.0, 2.0, 3.0];
        let result = convert_crs_point(point, &wgs84_crs(), &wgs84_crs()).unwrap();
        assert_eq!(result, point);
    }

    fn test_flight_path() -> FlightPath {
        FlightPath {
            flight_id: "flight-1".to_string(),
            camera_model: "Sony A7R IV".to_string(),
            forward_overlap: 80.0,
            side_overlap: 70.0,
            gsd_cm: 2.5,
            waypoints: vec![
                FlightWaypoint {
                    index: 0,
                    latitude: 37.7749,
                    longitude: -122.4194,
                    altitude: 120.0,
                    altitude_reference: AltitudeReference::Agl,
                    speed: Some(5.0),
                    heading: Some(90.0),
                    timestamp: "2026-01-01T12:00:00Z".to_string(),
                },
                FlightWaypoint {
                    index: 1,
                    latitude: 37.7759,
                    longitude: -122.4194,
                    altitude: 120.0,
                    altitude_reference: AltitudeReference::Agl,
                    speed: Some(5.0),
                    heading: Some(90.0),
                    timestamp: "2026-01-01T12:00:10Z".to_string(),
                },
            ],
        }
    }

    #[test]
    fn test_validate_flight_path_accepts_valid() {
        assert!(validate_flight_path(&test_flight_path()).is_ok());
    }

    #[test]
    fn test_validate_flight_path_rejects_empty_id() {
        let mut path = test_flight_path();
        path.flight_id = String::new();
        let err = validate_flight_path(&path).expect_err("empty flight ID should fail");
        assert!(err.contains("Flight ID"), "unexpected error: {err}");
    }

    #[test]
    fn test_validate_flight_path_rejects_empty_waypoints() {
        let mut path = test_flight_path();
        path.waypoints.clear();
        let err = validate_flight_path(&path).expect_err("no waypoints should fail");
        assert!(err.contains("no waypoints"), "unexpected error: {err}");
    }

    #[test]
    fn test_validate_flight_path_rejects_non_sequential_index() {
        let mut path = test_flight_path();
        path.waypoints[1].index = 5;
        let err = validate_flight_path(&path).expect_err("non-sequential index should fail");
        assert!(err.contains("sequential"), "unexpected error: {err}");
    }

    #[test]
    fn test_validate_flight_path_rejects_bad_latitude() {
        let mut path = test_flight_path();
        path.waypoints[0].latitude = 91.0;
        let err = validate_flight_path(&path).expect_err("latitude 91 should fail");
        assert!(err.contains("latitude"), "unexpected error: {err}");
    }

    #[test]
    fn test_validate_flight_path_rejects_bad_longitude() {
        let mut path = test_flight_path();
        path.waypoints[0].longitude = 181.0;
        let err = validate_flight_path(&path).expect_err("longitude 181 should fail");
        assert!(err.contains("longitude"), "unexpected error: {err}");
    }

    #[test]
    fn test_validate_flight_path_rejects_bad_overlap() {
        let mut path = test_flight_path();
        path.forward_overlap = 101.0;
        let err = validate_flight_path(&path).expect_err("overlap 101 should fail");
        assert!(err.contains("overlap"), "unexpected error: {err}");
    }

    #[test]
    fn test_validate_flight_path_rejects_bad_gsd() {
        let mut path = test_flight_path();
        path.gsd_cm = 0.0;
        let err = validate_flight_path(&path).expect_err("GSD 0 should fail");
        assert!(err.contains("GSD"), "unexpected error: {err}");
    }

    #[test]
    fn test_validate_flight_path_rejects_bad_heading() {
        let mut path = test_flight_path();
        path.waypoints[0].heading = Some(360.0);
        let err = validate_flight_path(&path).expect_err("heading 360 should fail");
        assert!(err.contains("heading"), "unexpected error: {err}");
    }

    #[test]
    fn test_validate_flight_path_rejects_negative_speed() {
        let mut path = test_flight_path();
        path.waypoints[0].speed = Some(-1.0);
        let err = validate_flight_path(&path).expect_err("negative speed should fail");
        assert!(err.contains("speed"), "unexpected error: {err}");
    }

    #[test]
    fn test_validate_flight_path_rejects_empty_timestamp() {
        let mut path = test_flight_path();
        path.waypoints[0].timestamp = String::new();
        let err = validate_flight_path(&path).expect_err("empty timestamp should fail");
        assert!(err.contains("timestamp"), "unexpected error: {err}");
    }

    #[test]
    fn test_observation_weight_derivation() {
        assert_eq!(observation_weight(None).unwrap(), 1.0);
        // RTK fix at 2 cm → w = 1/0.02² = 2500
        assert!((observation_weight(Some(0.02)).unwrap() - 2500.0).abs() < 1e-6);
        // Manual GCP at 1 m → w = 1
        assert!((observation_weight(Some(1.0)).unwrap() - 1.0).abs() < 1e-12);
        assert!(observation_weight(Some(0.0)).is_err());
        assert!(observation_weight(Some(-1.0)).is_err());
        assert!(observation_weight(Some(f64::NAN)).is_err());
    }

    #[test]
    fn test_fit_affine_transform_weighted_unit_weights_match_unweighted() {
        let source = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 1.0, 0.0],
        ];
        let target: Vec<[f64; 3]> = source
            .iter()
            .map(|point| [point[0] * 2.0 + 1.0, point[1] * 0.5 - 2.0, point[2] + 3.0])
            .collect();
        let unweighted = fit_affine_transform(&source, &target).unwrap();
        let weights = vec![1.0; source.len()];
        let weighted = fit_affine_transform_weighted(&source, &target, &weights).unwrap();
        for row in 0..3 {
            for col in 0..4 {
                assert!((unweighted[row][col] - weighted[row][col]).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn test_fit_affine_transform_weighted_rejects_bad_weights() {
        let source = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let target = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let err = fit_affine_transform_weighted(&source, &target, &[1.0, 1.0])
            .expect_err("weight count mismatch should fail");
        assert!(
            err.contains("Weight count mismatch"),
            "unexpected error: {err}"
        );
        let err = fit_affine_transform_weighted(&source, &target, &[1.0, 1.0, 1.0, 0.0])
            .expect_err("zero weight should fail");
        assert!(err.contains("must be positive"), "unexpected error: {err}");
    }

    #[test]
    fn test_weighted_affine_fit_prefers_accurate_observations() {
        // True transform: scale 2 + translation. Four clean points determine
        // the 12 affine parameters exactly; a fifth point carries 5 m of noise.
        let true_matrix = [
            [2.0, 0.0, 0.0, 10.0],
            [0.0, 2.0, 0.0, 20.0],
            [0.0, 0.0, 2.0, 30.0],
        ];
        let source = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
        ];
        let target: Vec<[f64; 3]> = source
            .iter()
            .map(|point| {
                [
                    true_matrix[0][0] * point[0] + true_matrix[0][3],
                    true_matrix[1][1] * point[1] + true_matrix[1][3],
                    true_matrix[2][2] * point[2] + true_matrix[2][3],
                ]
            })
            .collect();
        // Noise on the last point only.
        let mut noisy_target = target.clone();
        noisy_target[4][2] += 5.0;

        // RTK-grade accuracy (2 cm) on clean points, manual-grade (100 m) on the noisy one.
        let weights = [2500.0, 2500.0, 2500.0, 2500.0, 1.0 / 10000.0];
        let weighted = fit_affine_transform_weighted(&source, &noisy_target, &weights).unwrap();
        for row in 0..3 {
            for col in 0..4 {
                assert!(
                    (weighted[row][col] - true_matrix[row][col]).abs() < 1e-6,
                    "weighted matrix[{row}][{col}] = {}",
                    weighted[row][col]
                );
            }
        }

        // Unweighted fit is pulled by the noisy point.
        let unweighted = fit_affine_transform(&source, &noisy_target).unwrap();
        let unweighted_error: f64 = unweighted
            .iter()
            .zip(true_matrix.iter())
            .flat_map(|(a, b)| a.iter().zip(b.iter()))
            .map(|(a, b)| (a - b).abs())
            .sum();
        assert!(
            unweighted_error > 1e-3,
            "unweighted error {unweighted_error}"
        );
    }

    #[test]
    fn test_weighted_helmert_fit_prefers_accurate_observations() {
        // True Helmert: translation + uniform scale 2.
        let true_params = [10.0, 20.0, 30.0, 0.0, 0.0, 0.0, 2.0];
        let source = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
        ];
        let target: Vec<[f64; 3]> = source
            .iter()
            .map(|point| apply_helmert_values(&true_params, *point))
            .collect();
        let mut noisy_target = target.clone();
        noisy_target[4][2] += 5.0;

        let weights = [2500.0, 2500.0, 2500.0, 2500.0, 1.0 / 10000.0];
        let weighted = fit_helmert_transform_weighted(&source, &noisy_target, &weights).unwrap();
        let unweighted = fit_helmert_transform(&source, &noisy_target).unwrap();

        // Prediction error at the four clean points: weighted must beat unweighted.
        let clean_error = |params: &[f64; 7]| -> f64 {
            source[..4]
                .iter()
                .zip(target.iter())
                .map(|(src, tgt)| {
                    let transformed = apply_helmert_values(params, *src);
                    let dx = transformed[0] - tgt[0];
                    let dy = transformed[1] - tgt[1];
                    let dz = transformed[2] - tgt[2];
                    (dx * dx + dy * dy + dz * dz).sqrt()
                })
                .sum::<f64>()
        };
        assert!(
            clean_error(&weighted) < clean_error(&unweighted),
            "weighted {} vs unweighted {}",
            clean_error(&weighted),
            clean_error(&unweighted)
        );
        assert!(
            clean_error(&weighted) < 1e-3,
            "weighted clean error {}",
            clean_error(&weighted)
        );
    }

    #[test]
    fn test_fit_transform_parameters_weighted_dispatch() {
        let observations = vec![
            GcpObservation {
                gcp_id: "rtk-1".to_string(),
                source_position: [0.0, 0.0, 0.0],
                target_position: [10.0, 20.0, 30.0],
                accuracy_m: Some(0.02),
            },
            GcpObservation {
                gcp_id: "rtk-2".to_string(),
                source_position: [1.0, 0.0, 0.0],
                target_position: [12.0, 20.0, 30.0],
                accuracy_m: Some(0.02),
            },
            GcpObservation {
                gcp_id: "manual-1".to_string(),
                source_position: [0.0, 1.0, 0.0],
                target_position: [10.0, 22.0, 30.0],
                accuracy_m: Some(1.0),
            },
            GcpObservation {
                gcp_id: "manual-2".to_string(),
                source_position: [0.0, 0.0, 1.0],
                target_position: [10.0, 20.0, 32.0],
                accuracy_m: Some(1.0),
            },
        ];

        let affine =
            fit_transform_parameters_weighted(&observations, TransformType::Affine).unwrap();
        assert!(affine.is_array());
        assert_eq!(affine.as_array().unwrap().len(), 3);

        let helmert =
            fit_transform_parameters_weighted(&observations, TransformType::Helmert).unwrap();
        assert_eq!(helmert.as_array().unwrap().len(), 7);

        assert!(fit_transform_parameters_weighted(&observations, TransformType::Identity).is_err());
        assert!(fit_transform_parameters_weighted(&observations, TransformType::Proj).is_err());
        assert!(fit_transform_parameters_weighted(&[], TransformType::Affine).is_err());

        // Invalid accuracy is rejected.
        let bad = vec![GcpObservation {
            gcp_id: "bad".to_string(),
            source_position: [0.0, 0.0, 0.0],
            target_position: [0.0, 0.0, 0.0],
            accuracy_m: Some(0.0),
        }];
        let err = fit_transform_parameters_weighted(&bad, TransformType::Affine)
            .expect_err("zero accuracy should fail");
        assert!(err.contains("must be positive"), "unexpected error: {err}");
    }

    #[test]
    fn test_transform_mesh_identity() {
        let mesh = TriangleMesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
        };
        let transform = test_transform(TransformType::Identity, serde_json::json!([]));
        let result = transform_mesh(&transform, &mesh).unwrap();
        assert_eq!(result.vertices, mesh.vertices);
        assert_eq!(result.triangles, mesh.triangles);
    }

    #[test]
    fn test_transform_mesh_affine_translates_and_scales() {
        let mesh = TriangleMesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 2.0, 3.0]],
            triangles: vec![[0, 1, 0]],
        };
        // Affine: scale 2, translate +10/+20/+30.
        let parameters = serde_json::json!([
            [2.0, 0.0, 0.0, 10.0],
            [0.0, 2.0, 0.0, 20.0],
            [0.0, 0.0, 2.0, 30.0]
        ]);
        let transform = test_transform(TransformType::Affine, parameters);
        let result = transform_mesh(&transform, &mesh).unwrap();
        assert_eq!(result.vertices[0], [10.0, 20.0, 30.0]);
        assert_eq!(result.vertices[1], [12.0, 24.0, 36.0]);
        assert_eq!(result.triangles, mesh.triangles);
    }

    #[test]
    fn test_transform_mesh_rejects_proj_transform() {
        let mesh = TriangleMesh {
            vertices: vec![[0.0, 0.0, 0.0]],
            triangles: vec![],
        };
        let transform = GeoreferencingTransform {
            source_crs: wgs84_crs(),
            target_crs: web_mercator_crs(),
            transform_type: TransformType::Proj,
            parameters: serde_json::json!(null),
            residual_error_m: None,
        };
        let err = transform_mesh(&transform, &mesh).expect_err("PROJ should fail");
        assert!(err.contains("PROJ"), "unexpected error: {err}");
    }

    #[test]
    fn test_gcp_observation_accuracy_serde_default() {
        // Old records without accuracy_m must deserialize as unweighted.
        let json =
            r#"{"gcp_id":"old","source_position":[0.0,0.0,0.0],"target_position":[1.0,2.0,3.0]}"#;
        let observation: GcpObservation = serde_json::from_str(json).unwrap();
        assert_eq!(observation.accuracy_m, None);

        let with_accuracy = r#"{"gcp_id":"new","source_position":[0.0,0.0,0.0],"target_position":[1.0,2.0,3.0],"accuracy_m":0.02}"#;
        let observation: GcpObservation = serde_json::from_str(with_accuracy).unwrap();
        assert_eq!(observation.accuracy_m, Some(0.02));
    }
}
