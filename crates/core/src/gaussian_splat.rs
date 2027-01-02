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
/// - `scale_0..2` (log-scale, activated with exp; defaults to 1.0)
///
/// ASCII, binary little-endian and binary big-endian PLY are supported.
///
/// Binary vertex records are read by the declared property types (float32,
/// float64, int8..uint32); list properties are rejected for splat vertices.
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
    let mut properties: Vec<(String, String)> = Vec::new();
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
            // List properties are not valid for splat vertices.
            if parts.len() >= 4 && parts[0] == "list" {
                return Err("PLY vertex list properties are not supported".to_string());
            }
            // Scalar property: "property <type> <name>" -> 3 tokens, or
            // "property <name>" -> 2 tokens (lenient, ASCII-only).
            if parts.len() == 3 {
                properties.push((parts[2].to_string(), parts[1].to_string()));
            } else if parts.len() == 2 {
                properties.push((parts[1].to_string(), "float".to_string()));
            }
        }
    }

    let vertex_count = vertex_count.ok_or_else(|| "PLY has no vertex element".to_string())?;
    if vertex_count == 0 {
        return Err("PLY contains no vertices".to_string());
    }

    let big_endian = format.starts_with("binary_big_endian");
    if !format.starts_with("ascii") && !format.starts_with("binary") {
        return Err(format!(
            "Unsupported PLY splat format '{format}'; ascii, binary_little_endian and binary_big_endian are supported"
        ));
    }

    // Property indices are relative to the vertex element's own properties.
    let field = |name: &str| properties.iter().position(|(p, _)| p == name);

    let splats = if format.starts_with("ascii") {
        let body = std::str::from_utf8(&data[header_end..]).map_err(|_| "PLY body is not UTF-8")?;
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
                get(name)
                    .ok_or_else(|| format!("line {}: missing or invalid '{name}'", line_no + 1))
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

            // 3DGS PLY files store log-scale (scale_0/1/2); activate like opacity.
            // The .splat binary format stores linear scale and is not exponentiated.
            let scale = match (get("scale_0"), get("scale_1"), get("scale_2")) {
                (Some(a), Some(b), Some(c)) => [a.exp(), b.exp(), c.exp()],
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
        splats
    } else {
        let mut record_size: usize = 0;
        for (_, ty) in &properties {
            record_size +=
                ply_type_size(ty).ok_or_else(|| format!("Unsupported PLY property type '{ty}'"))?;
        }
        let body = &data[header_end..];
        let expected = record_size * vertex_count;
        if body.len() < expected {
            return Err(format!(
                "PLY binary body has {} bytes but header requires {expected}",
                body.len()
            ));
        }
        let mut splats = Vec::with_capacity(vertex_count);
        for row in 0..vertex_count {
            let base = row * record_size;
            let mut cursor = base;
            let mut values: Vec<f32> = Vec::with_capacity(properties.len());
            for (name, ty) in &properties {
                let size = ply_type_size(ty)
                    .ok_or_else(|| format!("Unsupported PLY property type '{ty}'"))?;
                let value = read_ply_scalar(&body[cursor..cursor + size], ty, big_endian)
                    .ok_or_else(|| format!("row {row}: invalid value for property '{name}'"))?;
                values.push(value);
                cursor += size;
            }
            let get = |name: &str| -> Option<f32> {
                let idx = field(name)?;
                values.get(idx).copied()
            };
            let require = |name: &str| -> Result<f32, String> {
                get(name).ok_or_else(|| format!("row {row}: missing or invalid '{name}'"))
            };

            let x = require("x")?;
            let y = require("y")?;
            let z = require("z")?;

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
                (Some(a), Some(b), Some(c)) => [a.exp(), b.exp(), c.exp()],
                _ => [1.0, 1.0, 1.0],
            };

            splats.push(GaussianSplat {
                position: [x, y, z],
                scale,
                rotation,
                color,
                opacity,
            });
        }
        splats
    };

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

/// Byte size of a PLY scalar property type, or `None` if unsupported.
fn ply_type_size(ty: &str) -> Option<usize> {
    match ty {
        "char" | "int8" | "uchar" | "uint8" => Some(1),
        "short" | "int16" | "ushort" | "uint16" => Some(2),
        "int" | "int32" | "uint" | "uint32" => Some(4),
        "float" | "float32" => Some(4),
        "double" | "float64" => Some(8),
        _ => None,
    }
}

/// Read one PLY scalar value as f32, honoring endianness.
fn read_ply_scalar(bytes: &[u8], ty: &str, big_endian: bool) -> Option<f32> {
    let le = !big_endian;
    match ty {
        "char" | "int8" => Some(bytes[0] as i8 as f32),
        "uchar" | "uint8" => Some(bytes[0] as f32),
        "short" | "int16" => {
            let v = if le {
                i16::from_le_bytes([bytes[0], bytes[1]])
            } else {
                i16::from_be_bytes([bytes[0], bytes[1]])
            };
            Some(v as f32)
        }
        "ushort" | "uint16" => {
            let v = if le {
                u16::from_le_bytes([bytes[0], bytes[1]])
            } else {
                u16::from_be_bytes([bytes[0], bytes[1]])
            };
            Some(v as f32)
        }
        "int" | "int32" => {
            let v = if le {
                i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
            } else {
                i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
            };
            Some(v as f32)
        }
        "uint" | "uint32" => {
            let v = if le {
                u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
            } else {
                u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
            };
            Some(v as f32)
        }
        "float" | "float32" => {
            let v = if le {
                f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
            } else {
                f32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
            };
            Some(v)
        }
        "double" | "float64" => {
            let v = if le {
                f64::from_le_bytes([
                    bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
                ])
            } else {
                f64::from_be_bytes([
                    bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
                ])
            };
            Some(v as f32)
        }
        _ => None,
    }
}

/// Parse `.splat` format Gaussian splats (32-byte little-endian records).
///
/// Record layout (antimatter15/splat reference, commit ba182b51b7c2):
/// - Offset 0: f32×3 position
/// - Offset 12: f32×3 linear scale
/// - Offset 24: u8×3 color (sRGB-encoded)
/// - Offset 27: u8 alpha
/// - Offset 28: u8×4 rotation quaternion (w, x, y, z), decoded as `(b − 128) / 128`
///   and normalized
///
/// Color bytes are sRGB-encoded and converted to linear space to match the
/// [`GaussianSplat::color`] contract. Alpha maps directly to opacity.
pub fn parse_splat_bytes(data: &[u8]) -> Result<GaussianSplatCloud, String> {
    const RECORD_SIZE: usize = 32;
    if data.is_empty() {
        return Err("Empty .splat file".to_string());
    }
    if !data.len().is_multiple_of(RECORD_SIZE) {
        return Err(format!(
            ".splat file size {} is not a multiple of {RECORD_SIZE} bytes",
            data.len()
        ));
    }
    let count = data.len() / RECORD_SIZE;
    let mut splats = Vec::with_capacity(count);
    for i in 0..count {
        let rec = &data[i * RECORD_SIZE..(i + 1) * RECORD_SIZE];
        let position = [
            f32::from_le_bytes(rec[0..4].try_into().unwrap()),
            f32::from_le_bytes(rec[4..8].try_into().unwrap()),
            f32::from_le_bytes(rec[8..12].try_into().unwrap()),
        ];
        let scale = [
            f32::from_le_bytes(rec[12..16].try_into().unwrap()),
            f32::from_le_bytes(rec[16..20].try_into().unwrap()),
            f32::from_le_bytes(rec[20..24].try_into().unwrap()),
        ];
        let color = [
            srgb_to_linear(rec[24] as f32 / 255.0),
            srgb_to_linear(rec[25] as f32 / 255.0),
            srgb_to_linear(rec[26] as f32 / 255.0),
        ];
        let opacity = rec[27] as f32 / 255.0;
        let rotation = [
            (rec[28] as f32 - 128.0) / 128.0,
            (rec[29] as f32 - 128.0) / 128.0,
            (rec[30] as f32 - 128.0) / 128.0,
            (rec[31] as f32 - 128.0) / 128.0,
        ];
        // Normalize quaternion; zero rotation becomes identity.
        let norm = rotation.iter().map(|v| v * v).sum::<f32>().sqrt();
        let rotation = if norm > 1e-6 {
            [
                rotation[0] / norm,
                rotation[1] / norm,
                rotation[2] / norm,
                rotation[3] / norm,
            ]
        } else {
            [1.0, 0.0, 0.0, 0.0]
        };
        splats.push(GaussianSplat {
            position,
            scale,
            rotation,
            color,
            opacity,
        });
    }
    // Compute bounding box.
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

/// Convert sRGB to linear space.
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Convert linear color to sRGB space.
fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Export a splat cloud as ASCII PLY in the 3DGS convention.
///
/// Opacity is stored as the inverse sigmoid (logit) and scale as its natural
/// logarithm, matching what [`parse_ply_splats`] expects on re-import. Colors
/// are written as `f_dc_*` spherical-harmonic DC components.
pub fn export_splat_ply(cloud: &GaussianSplatCloud) -> Vec<u8> {
    let mut out = String::new();
    out.push_str("ply\nformat ascii 1.0\n");
    out.push_str(&format!("element vertex {}\n", cloud.splats.len()));
    out.push_str("property float x\nproperty float y\nproperty float z\n");
    out.push_str("property float f_dc_0\nproperty float f_dc_1\nproperty float f_dc_2\n");
    out.push_str("property float opacity\n");
    out.push_str(
        "property float rot_0\nproperty float rot_1\nproperty float rot_2\nproperty float rot_3\n",
    );
    out.push_str("property float scale_0\nproperty float scale_1\nproperty float scale_2\n");
    out.push_str("end_header\n");
    for splat in &cloud.splats {
        out.push_str(&format!(
            "{} {} {} {} {} {} {} {} {} {} {} {} {} {}\n",
            splat.position[0],
            splat.position[1],
            splat.position[2],
            splat.color[0],
            splat.color[1],
            splat.color[2],
            sigmoid_inv(splat.opacity),
            splat.rotation[0],
            splat.rotation[1],
            splat.rotation[2],
            splat.rotation[3],
            splat.scale[0].ln(),
            splat.scale[1].ln(),
            splat.scale[2].ln(),
        ));
    }
    out.into_bytes()
}

/// Export a splat cloud as `.splat` binary (32-byte little-endian records).
///
/// Record layout: position (3×f32), linear scale (3×f32), sRGB color
/// (3×u8), opacity (u8), rotation quaternion (4×i8, `(v*128)+128`).
pub fn export_splat_bytes(cloud: &GaussianSplatCloud) -> Vec<u8> {
    let mut out = Vec::with_capacity(cloud.splats.len() * 32);
    for splat in &cloud.splats {
        for v in splat.position {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in splat.scale {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for c in splat.color {
            let s = linear_to_srgb(c).clamp(0.0, 1.0);
            out.push((s * 255.0).round() as u8);
        }
        out.push((splat.opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
        for v in splat.rotation {
            let q = (v * 128.0).round().clamp(-128.0, 127.0) as i8;
            out.push(q as u8);
        }
    }
    out
}

/// Inverse sigmoid (logit): maps opacity (0, 1) to the raw PLY value.
fn sigmoid_inv(p: f32) -> f32 {
    let p = p.clamp(1e-6, 1.0 - 1e-6);
    (p / (1.0 - p)).ln()
}

/// Detect the Gaussian splat format from raw bytes.
///
/// Returns `Some(GaussianSplatFormat::Ply)` if the data starts with a PLY header,
/// `Some(GaussianSplatFormat::Splat)` if the length is a multiple of 32 bytes,
/// or `None` if the format cannot be determined.
pub fn detect_splat_format(data: &[u8]) -> Option<GaussianSplatFormat> {
    if data.starts_with(b"ply\n") || data.starts_with(b"ply\r\n") {
        return Some(GaussianSplatFormat::Ply);
    }
    if !data.is_empty() && data.len().is_multiple_of(32) {
        return Some(GaussianSplatFormat::Splat);
    }
    None
}

/// Parse Gaussian splats from raw bytes, detecting the format automatically.
///
/// Supports PLY (ASCII) and `.splat` (32-byte LE records) formats.
pub fn parse_splat_data(data: &[u8]) -> Result<GaussianSplatCloud, String> {
    match detect_splat_format(data) {
        Some(GaussianSplatFormat::Ply) => parse_ply_splats(data),
        Some(GaussianSplatFormat::Splat) => parse_splat_bytes(data),
        _ => Err(
            "Unrecognized splat format: expected PLY header or 32-byte-aligned .splat records"
                .to_string(),
        ),
    }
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

    #[test]
    fn test_parse_splat_bytes_reads_32byte_records() {
        // Build a minimal .splat file with 2 records.
        let mut data = Vec::new();
        // Record 1: position (1, 2, 3), scale (0.1, 0.2, 0.3), color (255, 128, 0), alpha 200, rotation identity.
        data.extend_from_slice(&1.0f32.to_le_bytes());
        data.extend_from_slice(&2.0f32.to_le_bytes());
        data.extend_from_slice(&3.0f32.to_le_bytes());
        data.extend_from_slice(&0.1f32.to_le_bytes());
        data.extend_from_slice(&0.2f32.to_le_bytes());
        data.extend_from_slice(&0.3f32.to_le_bytes());
        data.push(255);
        data.push(128);
        data.push(0);
        data.push(200);
        data.push(255); // w = 1.0 encoded
        data.push(128); // x = 0.0
        data.push(128); // y = 0.0
        data.push(128); // z = 0.0
        // Record 2: position (4, 5, 6), scale (0.4, 0.5, 0.6), color (0, 0, 255), alpha 100, rotation identity.
        data.extend_from_slice(&4.0f32.to_le_bytes());
        data.extend_from_slice(&5.0f32.to_le_bytes());
        data.extend_from_slice(&6.0f32.to_le_bytes());
        data.extend_from_slice(&0.4f32.to_le_bytes());
        data.extend_from_slice(&0.5f32.to_le_bytes());
        data.extend_from_slice(&0.6f32.to_le_bytes());
        data.push(0);
        data.push(0);
        data.push(255);
        data.push(100);
        data.push(255);
        data.push(128);
        data.push(128);
        data.push(128);

        let cloud = parse_splat_bytes(&data).expect(".splat should parse");
        assert_eq!(cloud.splats.len(), 2);
        assert_eq!(cloud.splats[0].position, [1.0, 2.0, 3.0]);
        assert_eq!(cloud.splats[1].position, [4.0, 5.0, 6.0]);
        assert!((cloud.splats[0].opacity - 200.0 / 255.0).abs() < 0.01);
        assert!((cloud.splats[1].opacity - 100.0 / 255.0).abs() < 0.01);
        // Bounding box spans both splats.
        assert_eq!(cloud.bounding_box[3], 4.0);
        assert_eq!(cloud.bounding_box[4], 5.0);
        assert_eq!(cloud.bounding_box[5], 6.0);
    }

    #[test]
    fn test_parse_splat_bytes_rejects_non_multiple_of_32() {
        let data = vec![0u8; 31];
        assert!(parse_splat_bytes(&data).is_err());
    }

    #[test]
    fn test_detect_splat_format() {
        let ply = b"ply\nformat ascii 1.0\n";
        assert_eq!(detect_splat_format(ply), Some(GaussianSplatFormat::Ply));

        let splat = vec![0u8; 64]; // 2 records
        assert_eq!(
            detect_splat_format(&splat),
            Some(GaussianSplatFormat::Splat)
        );

        let unknown = vec![0u8; 33]; // not a multiple of 32
        assert_eq!(detect_splat_format(&unknown), None);
    }

    #[test]
    fn test_parse_ply_splats_binary_little_endian() {
        // Build a binary_little_endian PLY with 2 vertices.
        let mut data = Vec::new();
        data.extend_from_slice(b"ply\n");
        data.extend_from_slice(b"format binary_little_endian 1.0\n");
        data.extend_from_slice(b"element vertex 2\n");
        data.extend_from_slice(b"property float x\n");
        data.extend_from_slice(b"property float y\n");
        data.extend_from_slice(b"property float z\n");
        data.extend_from_slice(b"property float f_dc_0\n");
        data.extend_from_slice(b"property float f_dc_1\n");
        data.extend_from_slice(b"property float f_dc_2\n");
        data.extend_from_slice(b"property float opacity\n");
        data.extend_from_slice(b"end_header\n");
        // Vertex 1: (1, 2, 3), color (0.5, 0.5, 0.5), opacity 2.0
        data.extend_from_slice(&1.0f32.to_le_bytes());
        data.extend_from_slice(&2.0f32.to_le_bytes());
        data.extend_from_slice(&3.0f32.to_le_bytes());
        data.extend_from_slice(&0.5f32.to_le_bytes());
        data.extend_from_slice(&0.5f32.to_le_bytes());
        data.extend_from_slice(&0.5f32.to_le_bytes());
        data.extend_from_slice(&2.0f32.to_le_bytes());
        // Vertex 2: (4, 5, 6), color (0.2, 0.3, 0.4), opacity 1.0
        data.extend_from_slice(&4.0f32.to_le_bytes());
        data.extend_from_slice(&5.0f32.to_le_bytes());
        data.extend_from_slice(&6.0f32.to_le_bytes());
        data.extend_from_slice(&0.2f32.to_le_bytes());
        data.extend_from_slice(&0.3f32.to_le_bytes());
        data.extend_from_slice(&0.4f32.to_le_bytes());
        data.extend_from_slice(&1.0f32.to_le_bytes());

        let cloud = parse_ply_splats(&data).expect("binary LE PLY should parse");
        assert_eq!(cloud.splats.len(), 2);
        assert_eq!(cloud.splats[0].position, [1.0, 2.0, 3.0]);
        assert_eq!(cloud.splats[1].position, [4.0, 5.0, 6.0]);
        assert_eq!(cloud.splats[0].color, [0.5, 0.5, 0.5]);
        assert!(cloud.splats[0].opacity > 0.8); // sigmoid(2.0) ≈ 0.88
        assert_eq!(cloud.bounding_box[3], 4.0);
        assert_eq!(cloud.bounding_box[4], 5.0);
        assert_eq!(cloud.bounding_box[5], 6.0);
    }

    #[test]
    fn test_parse_ply_splats_binary_big_endian() {
        // Build a binary_big_endian PLY with 1 vertex.
        let mut data = Vec::new();
        data.extend_from_slice(b"ply\n");
        data.extend_from_slice(b"format binary_big_endian 1.0\n");
        data.extend_from_slice(b"element vertex 1\n");
        data.extend_from_slice(b"property float x\n");
        data.extend_from_slice(b"property float y\n");
        data.extend_from_slice(b"property float z\n");
        data.extend_from_slice(b"end_header\n");
        // Vertex: (7, 8, 9) in big-endian
        data.extend_from_slice(&7.0f32.to_be_bytes());
        data.extend_from_slice(&8.0f32.to_be_bytes());
        data.extend_from_slice(&9.0f32.to_be_bytes());

        let cloud = parse_ply_splats(&data).expect("binary BE PLY should parse");
        assert_eq!(cloud.splats.len(), 1);
        assert_eq!(cloud.splats[0].position, [7.0, 8.0, 9.0]);
    }

    #[test]
    fn test_parse_ply_splats_binary_truncated_body() {
        // Header declares 2 vertices but body has only 1 record.
        let mut data = Vec::new();
        data.extend_from_slice(b"ply\n");
        data.extend_from_slice(b"format binary_little_endian 1.0\n");
        data.extend_from_slice(b"element vertex 2\n");
        data.extend_from_slice(b"property float x\n");
        data.extend_from_slice(b"property float y\n");
        data.extend_from_slice(b"property float z\n");
        data.extend_from_slice(b"end_header\n");
        data.extend([0.0f32; 3].iter().flat_map(|v| v.to_le_bytes()));

        let err = parse_ply_splats(&data).expect_err("truncated body should fail");
        assert!(err.contains("header requires"), "unexpected error: {err}");
    }

    #[test]
    fn test_parse_ply_splats_rejects_list_property() {
        let ply = concat!(
            "ply\n",
            "format ascii 1.0\n",
            "element vertex 1\n",
            "property list uchar int neighbors\n",
            "end_header\n",
        );
        let err = parse_ply_splats(ply.as_bytes()).expect_err("list property should fail");
        assert!(err.contains("list"), "unexpected error: {err}");
    }

    #[test]
    fn test_parse_splat_data_detects_format() {
        let ply = concat!(
            "ply\n",
            "format ascii 1.0\n",
            "element vertex 1\n",
            "property float x\n",
            "property float y\n",
            "property float z\n",
            "end_header\n",
            "1 2 3\n",
        );
        let cloud = parse_splat_data(ply.as_bytes()).expect("PLY should parse");
        assert_eq!(cloud.splats.len(), 1);

        let mut splat_data = Vec::new();
        splat_data.extend_from_slice(&1.0f32.to_le_bytes());
        splat_data.extend_from_slice(&2.0f32.to_le_bytes());
        splat_data.extend_from_slice(&3.0f32.to_le_bytes());
        splat_data.extend([0.1f32; 3].iter().flat_map(|v| v.to_le_bytes()));
        splat_data.extend_from_slice(&[255, 128, 0, 200]);
        splat_data.extend_from_slice(&[255, 128, 128, 128]);
        let cloud = parse_splat_data(&splat_data).expect(".splat should parse");
        assert_eq!(cloud.splats.len(), 1);
    }

    #[test]
    fn test_export_splat_ply_round_trip() {
        let cloud = GaussianSplatCloud {
            splats: vec![
                GaussianSplat {
                    position: [1.0, 2.0, 3.0],
                    scale: [0.5, 0.6, 0.7],
                    rotation: [1.0, 0.0, 0.0, 0.0],
                    color: [0.8, 0.2, 0.4],
                    opacity: 0.9,
                },
                GaussianSplat {
                    position: [4.0, 5.0, 6.0],
                    scale: [0.1, 0.2, 0.3],
                    rotation: [0.707, 0.0, 0.707, 0.0],
                    color: [0.1, 0.9, 0.5],
                    opacity: 0.5,
                },
            ],
            coordinate_frame: "world".to_string(),
            bounding_box: [1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
        };
        let data = export_splat_ply(&cloud);
        let parsed = parse_ply_splats(&data).expect("exported PLY should re-parse");
        assert_eq!(parsed.splats.len(), 2);
        for (a, b) in cloud.splats.iter().zip(parsed.splats.iter()) {
            assert!((a.position[0] - b.position[0]).abs() < 1e-5);
            assert!((a.position[1] - b.position[1]).abs() < 1e-5);
            assert!((a.position[2] - b.position[2]).abs() < 1e-5);
            assert!((a.scale[0] - b.scale[0]).abs() < 1e-5);
            assert!((a.scale[1] - b.scale[1]).abs() < 1e-5);
            assert!((a.scale[2] - b.scale[2]).abs() < 1e-5);
            assert!((a.color[0] - b.color[0]).abs() < 1e-5);
            assert!((a.color[1] - b.color[1]).abs() < 1e-5);
            assert!((a.color[2] - b.color[2]).abs() < 1e-5);
            assert!((a.opacity - b.opacity).abs() < 1e-4);
        }
    }

    #[test]
    fn test_export_splat_bytes_round_trip() {
        let cloud = GaussianSplatCloud {
            splats: vec![GaussianSplat {
                position: [1.5, -2.5, 3.5],
                scale: [0.25, 0.5, 0.75],
                rotation: [1.0, 0.0, 0.0, 0.0],
                color: [0.5, 0.5, 0.5],
                opacity: 0.8,
            }],
            coordinate_frame: "world".to_string(),
            bounding_box: [1.5, -2.5, 3.5, 1.5, -2.5, 3.5],
        };
        let data = export_splat_bytes(&cloud);
        assert_eq!(data.len(), 32);
        let parsed = parse_splat_bytes(&data).expect("exported .splat should re-parse");
        assert_eq!(parsed.splats.len(), 1);
        let s = &parsed.splats[0];
        assert!((s.position[0] - 1.5).abs() < 1e-5);
        assert!((s.position[1] + 2.5).abs() < 1e-5);
        assert!((s.position[2] - 3.5).abs() < 1e-5);
        assert!((s.scale[0] - 0.25).abs() < 1e-5);
        assert!((s.opacity - 0.8).abs() < 0.01);
        // Linear 0.5 -> sRGB ~0.735 -> byte ~187 -> back to linear ~0.497.
        assert!((s.color[0] - 0.5).abs() < 0.01);
    }
}
