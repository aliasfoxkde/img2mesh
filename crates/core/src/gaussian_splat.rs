//! Gaussian splat contract types and validation.
//!
//! This module defines the typed boundary for Gaussian splat representation,
//! import validation and viewer integration.

use serde::{Deserialize, Serialize};

/// Gaussian splat data point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GaussianSplat {
    /// Position (x, y, z).
    pub position: [f32; 3],
    /// Scale (sx, sy, sz).
    pub scale: [f32; 3],
    /// Rotation quaternion (w, x, y, z).
    pub rotation: [f32; 4],
    /// Color (r, g, b) in linear space.
    pub color: [f32; 3],
    /// Opacity (0.0 to 1.0).
    pub opacity: f32,
}

/// Gaussian splat cloud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GaussianSplatCloud {
    /// Splats.
    pub splats: Vec<GaussianSplat>,
    /// Coordinate frame.
    pub coordinate_frame: String,
    /// Bounding box (min_x, min_y, min_z, max_x, max_y, max_z).
    pub bounding_box: [f64; 6],
}

/// Gaussian splat format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GaussianSplatFormat {
    /// PLY format with Gaussian attributes.
    Ply,
    /// SOG (Standard Gaussian) format.
    Sog,
    /// SPZ format.
    Spz,
    /// SPLAT format.
    Splat,
    /// KSPLAT format.
    Ksplat,
}

/// Gaussian splat import settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GaussianSplatImportSettings {
    /// Maximum number of splats to import.
    pub max_splats: Option<usize>,
    /// Minimum opacity threshold (0.0 to 1.0).
    pub min_opacity: f32,
    /// Coordinate frame transformation.
    pub coordinate_transform: Option<serde_json::Value>,
}

impl Default for GaussianSplatImportSettings {
    fn default() -> Self {
        Self {
            max_splats: None,
            min_opacity: 0.0,
            coordinate_transform: None,
        }
    }
}

/// Gaussian splat validation result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GaussianSplatValidationResult {
    /// Whether the import is valid.
    pub valid: bool,
    /// Number of splats.
    pub splat_count: usize,
    /// Validation errors.
    pub errors: Vec<String>,
    /// Validation warnings.
    pub warnings: Vec<String>,
    /// Format detected.
    pub format: GaussianSplatFormat,
}

/// Gaussian splat viewer settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GaussianSplatViewerSettings {
    /// Enable depth sorting.
    pub depth_sorting: bool,
    /// Enable opacity blending.
    pub opacity_blending: bool,
    /// Maximum splats to render.
    pub max_render_splats: usize,
    /// Culling distance.
    pub culling_distance: f32,
}

impl Default for GaussianSplatViewerSettings {
    fn default() -> Self {
        Self {
            depth_sorting: true,
            opacity_blending: true,
            max_render_splats: 100000,
            culling_distance: 1000.0,
        }
    }
}

/// Validate a Gaussian splat cloud.
pub fn validate_splat_cloud(cloud: &GaussianSplatCloud) -> GaussianSplatValidationResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    if cloud.splats.is_empty() {
        errors.push("Splat cloud is empty".to_string());
    }

    if cloud.splats.len() > 1000000 {
        warnings.push(format!(
            "Large splat cloud ({} splats), may impact performance",
            cloud.splats.len()
        ));
    }

    // Validate individual splats
    for (i, splat) in cloud.splats.iter().enumerate() {
        // Check for NaN/Inf values
        if splat.position.iter().any(|v| v.is_nan() || v.is_infinite()) {
            errors.push(format!("Splat {} has invalid position", i));
        }
        if splat
            .scale
            .iter()
            .any(|v| v.is_nan() || v.is_infinite() || *v <= 0.0)
        {
            errors.push(format!("Splat {} has invalid scale", i));
        }
        if splat.rotation.iter().any(|v| v.is_nan() || v.is_infinite()) {
            errors.push(format!("Splat {} has invalid rotation", i));
        }
        if splat.color.iter().any(|v| v.is_nan() || v.is_infinite()) {
            errors.push(format!("Splat {} has invalid color", i));
        }
        if splat.opacity.is_nan()
            || splat.opacity.is_infinite()
            || splat.opacity < 0.0
            || splat.opacity > 1.0
        {
            errors.push(format!("Splat {} has invalid opacity", i));
        }

        // Check rotation quaternion normalization
        let quat_norm = (splat.rotation[0].powi(2)
            + splat.rotation[1].powi(2)
            + splat.rotation[2].powi(2)
            + splat.rotation[3].powi(2))
        .sqrt();
        if (quat_norm - 1.0).abs() > 0.01 {
            warnings.push(format!(
                "Splat {} has non-normalized rotation quaternion",
                i
            ));
        }
    }

    GaussianSplatValidationResult {
        valid: errors.is_empty(),
        splat_count: cloud.splats.len(),
        errors,
        warnings,
        format: GaussianSplatFormat::Ply, // Would be detected from actual format
    }
}

/// Parse PLY format Gaussian splats.
///
/// The parser is header-driven: vertex properties are resolved by name, so
/// column order does not matter. Recognized properties:
/// - `x`, `y`, `z` (required position)
/// - `f_dc_0..2` or `red`/`green`/`blue` (linear RGB color; defaults to gray)
/// - `opacity` (pre-sigmoid logit, activated with a sigmoid; defaults to 1.0)
/// - `rot_0..3` (quaternion w, x, y, z; defaults to identity)
/// - `scale_0..2` (defaults to 1.0)
///
/// ASCII PLY is supported. Binary PLY returns an explicit unsupported error.
pub fn parse_ply_splats(data: &[u8]) -> Result<GaussianSplatCloud, String> {
    // Locate the end of the header.
    let header_end = data
        .windows(11)
        .position(|w| w == b"end_header\n")
        .map(|p| p + 11)
        .ok_or_else(|| "PLY header not terminated".to_string())?;
    let header = std::str::from_utf8(&data[..header_end]).map_err(|_| "PLY header is not UTF-8")?;

    let mut format = String::new();
    let mut vertex_count: Option<usize> = None;
    let mut properties: Vec<String> = Vec::new();
    let mut in_vertex = false;

    for line in header.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("format ") {
            format = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("element ") {
            let mut parts = rest.split_whitespace();
            let name = parts.next().unwrap_or("");
            in_vertex = name == "vertex";
            if in_vertex {
                vertex_count = Some(
                    parts
                        .next()
                        .and_then(|v| v.parse::<usize>().ok())
                        .ok_or_else(|| "PLY vertex count missing".to_string())?,
                );
            }
        } else if let Some(rest) = line.strip_prefix("property ") {
            if !in_vertex {
                continue;
            }
            let parts: Vec<&str> = rest.split_whitespace().collect();
            // Skip list properties (not valid for splat vertices).
            if parts.len() >= 4 && parts[1] == "list" {
                continue;
            }
            // Scalar property: "property <type> <name>" -> 3 tokens, or
            // "property <name>" -> 2 tokens (lenient).
            if parts.len() == 3 {
                properties.push(parts[2].to_string());
            } else if parts.len() == 2 {
                properties.push(parts[1].to_string());
            }
        }
    }

    let vertex_count = vertex_count.ok_or_else(|| "PLY has no vertex element".to_string())?;
    if vertex_count == 0 {
        return Err("PLY contains no vertices".to_string());
    }
    if !format.starts_with("ascii") {
        return Err(format!(
            "Unsupported PLY splat format '{format}'; only ascii is supported"
        ));
    }

    let body = std::str::from_utf8(&data[header_end..]).map_err(|_| "PLY body is not UTF-8")?;
    // Property indices are relative to the vertex element's own properties.
    let field = |name: &str| properties.iter().position(|p| p == name);

    let mut splats = Vec::with_capacity(vertex_count);
    let mut rows = 0usize;
    for (line_no, line) in body.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let get = |name: &str| -> Option<f32> {
            let idx = field(name)?;
            parts.get(idx).and_then(|v| v.parse::<f32>().ok())
        };
        let require = |name: &str| -> Result<f32, String> {
            get(name).ok_or_else(|| format!("line {}: missing or invalid '{name}'", line_no + 1))
        };

        let x = require("x")?;
        let y = require("y")?;
        let z = require("z")?;

        // Color: SH DC components or direct RGB.
        let color = match (get("f_dc_0"), get("f_dc_1"), get("f_dc_2")) {
            (Some(r), Some(g), Some(b)) => [r, g, b],
            _ => match (get("red"), get("green"), get("blue")) {
                (Some(r), Some(g), Some(b)) => [r, g, b],
                _ => [0.8, 0.8, 0.8],
            },
        };

        let opacity = get("opacity").map(sigmoid).unwrap_or(1.0);

        let rotation = match (get("rot_0"), get("rot_1"), get("rot_2"), get("rot_3")) {
            (Some(w), Some(a), Some(b), Some(c)) => [w, a, b, c],
            _ => [1.0, 0.0, 0.0, 0.0],
        };

        let scale = match (get("scale_0"), get("scale_1"), get("scale_2")) {
            (Some(a), Some(b), Some(c)) => [a, b, c],
            _ => [1.0, 1.0, 1.0],
        };

        splats.push(GaussianSplat {
            position: [x, y, z],
            scale,
            rotation,
            color,
            opacity,
        });
        rows += 1;
    }

    if rows != vertex_count {
        return Err(format!(
            "PLY header declares {vertex_count} vertices but body has {rows}"
        ));
    }
    if splats.is_empty() {
        return Err("No splats found in PLY file".to_string());
    }

    // Compute bounding box
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut min_z = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    let mut max_z = f32::MIN;

    for splat in &splats {
        min_x = min_x.min(splat.position[0]);
        min_y = min_y.min(splat.position[1]);
        min_z = min_z.min(splat.position[2]);
        max_x = max_x.max(splat.position[0]);
        max_y = max_y.max(splat.position[1]);
        max_z = max_z.max(splat.position[2]);
    }

    Ok(GaussianSplatCloud {
        splats,
        coordinate_frame: "world".to_string(),
        bounding_box: [
            min_x as f64,
            min_y as f64,
            min_z as f64,
            max_x as f64,
            max_y as f64,
            max_z as f64,
        ],
    })
}

/// Sigmoid function for opacity.
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gaussian_splat_validation() {
        let cloud = GaussianSplatCloud {
            splats: vec![GaussianSplat {
                position: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                rotation: [1.0, 0.0, 0.0, 0.0],
                color: [1.0, 1.0, 1.0],
                opacity: 1.0,
            }],
            coordinate_frame: "world".to_string(),
            bounding_box: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        };

        let result = validate_splat_cloud(&cloud);
        assert!(result.valid);
        assert_eq!(result.splat_count, 1);
    }

    #[test]
    fn test_gaussian_splat_validation_empty() {
        let cloud = GaussianSplatCloud {
            splats: vec![],
            coordinate_frame: "world".to_string(),
            bounding_box: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        };

        let result = validate_splat_cloud(&cloud);
        assert!(!result.valid);
        assert!(!result.errors.is_empty());
    }

    #[test]
    fn test_sigmoid() {
        assert!((sigmoid(0.0) - 0.5).abs() < 0.01);
        assert!(sigmoid(10.0) > 0.99);
        assert!(sigmoid(-10.0) < 0.01);
    }

    #[test]
    fn test_parse_ply_splats_reads_vertex_data_after_header() {
        let ply = concat!(
            "ply\n",
            "format ascii 1.0\n",
            "element vertex 2\n",
            "property float x\n",
            "property float y\n",
            "property float z\n",
            "property float nx\n",
            "property float ny\n",
            "property float nz\n",
            "property float f_dc_0\n",
            "property float f_dc_1\n",
            "property float f_dc_2\n",
            "property float opacity\n",
            "property float rot_0\n",
            "property float rot_1\n",
            "property float rot_2\n",
            "property float rot_3\n",
            "end_header\n",
            "0 0 0 0 0 1 0.5 0.5 0.5 2.0 1 0 0 0\n",
            "1 1 1 0 1 0 0.2 0.3 0.4 1.0 0.7071 0 0 0.7071\n",
        );
        let cloud = parse_ply_splats(ply.as_bytes()).expect("PLY should parse");
        assert_eq!(cloud.splats.len(), 2);
        assert_eq!(cloud.splats[0].position, [0.0, 0.0, 0.0]);
        assert_eq!(cloud.splats[1].position, [1.0, 1.0, 1.0]);
        // Opacity is stored pre-sigmoid and activated on parse.
        assert!(cloud.splats[0].opacity > 0.8);
        assert!(cloud.splats[1].opacity > 0.5 && cloud.splats[1].opacity < 0.9);
        // Bounding box spans both splats.
        assert_eq!(cloud.bounding_box[3], 1.0);
        assert_eq!(cloud.bounding_box[4], 1.0);
        assert_eq!(cloud.bounding_box[5], 1.0);
    }

    #[test]
    fn test_parse_ply_splats_rejects_empty_body() {
        let ply = concat!(
            "ply\n",
            "format ascii 1.0\n",
            "element vertex 0\n",
            "property float x\n",
            "end_header\n",
        );
        assert!(parse_ply_splats(ply.as_bytes()).is_err());
    }
}
