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
pub fn parse_ply_splats(data: &[u8]) -> Result<GaussianSplatCloud, String> {
    // Simplified PLY parser for Gaussian splats
    // In production, this would use a proper PLY parser library

    let text = String::from_utf8_lossy(data);
    let mut splats = Vec::new();
    let mut in_header = true;
    let mut current_element = String::new();

    for line in text.lines() {
        let line = line.trim();

        if in_header {
            if line.starts_with("element ") {
                current_element = line.split_whitespace().nth(1).unwrap_or("").to_string();
            } else if line.starts_with("end_header") {
                in_header = false;
            }
            continue;
        }

        if current_element == "vertex" {
            // Parse vertex data
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 14 {
                // Expected: x y z nx ny nz f_dc_0 f_dc_1 f_dc_2 opacity rot_0 rot_1 rot_2 rot_3 scale_0 scale_1 scale_2
                let x: f32 = parts[0]
                    .parse()
                    .map_err(|e| format!("Failed to parse x: {}", e))?;
                let y: f32 = parts[1]
                    .parse()
                    .map_err(|e| format!("Failed to parse y: {}", e))?;
                let z: f32 = parts[2]
                    .parse()
                    .map_err(|e| format!("Failed to parse z: {}", e))?;

                // Simplified: use DC components as color
                let r: f32 = parts[6]
                    .parse()
                    .map_err(|e| format!("Failed to parse color r: {}", e))?;
                let g: f32 = parts[7]
                    .parse()
                    .map_err(|e| format!("Failed to parse color g: {}", e))?;
                let b: f32 = parts[8]
                    .parse()
                    .map_err(|e| format!("Failed to parse color b: {}", e))?;

                let opacity: f32 = parts[9]
                    .parse()
                    .map_err(|e| format!("Failed to parse opacity: {}", e))?;

                let rot_w: f32 = parts[10]
                    .parse()
                    .map_err(|e| format!("Failed to parse rotation w: {}", e))?;
                let rot_x: f32 = parts[11]
                    .parse()
                    .map_err(|e| format!("Failed to parse rotation x: {}", e))?;
                let rot_y: f32 = parts[12]
                    .parse()
                    .map_err(|e| format!("Failed to parse rotation y: {}", e))?;
                let rot_z: f32 = parts[13]
                    .parse()
                    .map_err(|e| format!("Failed to parse rotation z: {}", e))?;

                // Simplified: use default scale
                let scale = [1.0, 1.0, 1.0];

                splats.push(GaussianSplat {
                    position: [x, y, z],
                    scale,
                    rotation: [rot_w, rot_x, rot_y, rot_z],
                    color: [r, g, b],
                    opacity: sigmoid(opacity),
                });
            }
        }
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
