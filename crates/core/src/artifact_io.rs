//! Artifact import/export adapters for mesh and point-cloud interchange files.
//!
//! Supported formats:
//! - Point clouds: PLY (ASCII and binary little-endian), XYZ.
//! - Meshes: Wavefront OBJ, STL (ASCII and binary).
//!
//! Mesh data uses per-corner parallel arrays: every triangle corner owns one
//! entry in `vertices`, `normals` and `uvs`, so imported OBJ files with
//! per-corner attributes survive a round trip without welding.
//!
//! GLB/glTF, PCD and LAS/LAZ remain planned.

use crate::reconstruction::{DensePointCloud, MeshGenerationResult, SurfaceReconstructionMethod};

/// Errors produced by artifact import/export.
#[derive(Debug, thiserror::Error)]
pub enum ArtifactIoError {
    #[error("unsupported format: {0}")]
    UnsupportedFormat(String),
    #[error("malformed file: {0}")]
    Malformed(String),
    #[error("unexpected end of file")]
    UnexpectedEof,
    #[error("index out of range: {0}")]
    IndexOutOfRange(usize),
}

/// Point-cloud interchange formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointCloudFormat {
    Ply,
    Xyz,
    Pcd,
}

/// Mesh interchange formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshFormat {
    Obj,
    Stl,
    Glb,
}

/// A point cloud imported from an interchange file.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedPointCloud {
    pub positions: Vec<[f64; 3]>,
    /// Colors in 0.0..=1.0; empty when the file carries none.
    pub colors: Vec<[f32; 3]>,
    /// Normals; empty when the file carries none.
    pub normals: Vec<[f32; 3]>,
    pub format: PointCloudFormat,
}

/// A mesh imported from an interchange file.
///
/// `vertices`, `normals` and `uvs` are per-corner arrays parallel to each
/// other; `triangles` indexes into them. `face_materials` is parallel to
/// `triangles` and carries the `usemtl` material name for each triangle
/// (None when the OBJ declares no material).
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedMesh {
    pub vertices: Vec<[f64; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
    pub face_materials: Vec<Option<String>>,
    pub format: MeshFormat,
}

/// One material from a Wavefront MTL library.
#[derive(Debug, Clone, PartialEq)]
pub struct MtlMaterial {
    pub name: String,
    /// `Ka` ambient reflectance.
    pub ambient: Option<[f32; 3]>,
    /// `Kd` diffuse reflectance.
    pub diffuse: Option<[f32; 3]>,
    /// `Ks` specular reflectance.
    pub specular: Option<[f32; 3]>,
    /// `Ke` emissive reflectance.
    pub emissive: Option<[f32; 3]>,
    /// Opacity in 0..1 from `d`, or `1 - Tr` when `Tr` is used.
    pub opacity: Option<f32>,
    /// `Ns` specular exponent.
    pub specular_exponent: Option<f32>,
    /// `map_Kd` diffuse texture path (rest of the line, may contain spaces).
    pub diffuse_map: Option<String>,
}

/// A material resolved for viewer rendering: name, RGB color and opacity.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedMaterial {
    pub name: String,
    /// Diffuse color in 0..1 (from `Kd`, or a deterministic fallback).
    pub color: [f32; 3],
    /// Opacity in 0..1 (from `d`/`Tr`, or 1.0).
    pub opacity: f32,
}

/// Default viewer color (`#6fa9ff`) for triangles without a material.
const DEFAULT_MATERIAL_COLOR: [f32; 3] = [0.435, 0.663, 1.0];

/// Resolve per-triangle material assignments for viewer rendering.
///
/// Returns the material index for each triangle (parallel to
/// `face_materials`) and the resolved materials in first-appearance order.
/// Index 0 is always a default material for triangles without `usemtl`.
/// Names found in `library` take their `Kd` color (default color when
/// absent) and opacity from `d`/`Tr`; names missing from the library get a
/// deterministic color derived from the name hash so material groups stay
/// visually distinct across loads.
pub fn resolve_face_materials(
    face_materials: &[Option<String>],
    library: &[MtlMaterial],
) -> (Vec<usize>, Vec<ResolvedMaterial>) {
    let mut indices = Vec::with_capacity(face_materials.len());
    let mut materials = vec![ResolvedMaterial {
        name: "<default>".to_string(),
        color: DEFAULT_MATERIAL_COLOR,
        opacity: 1.0,
    }];
    let mut name_to_index: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for name in face_materials {
        let Some(name) = name else {
            indices.push(0);
            continue;
        };
        let index = *name_to_index.entry(name.as_str()).or_insert_with(|| {
            let library_material = library.iter().find(|m| m.name == *name);
            let color = library_material
                .and_then(|m| m.diffuse)
                .unwrap_or_else(|| deterministic_material_color(name));
            let opacity = library_material.and_then(|m| m.opacity).unwrap_or(1.0);
            materials.push(ResolvedMaterial {
                name: name.to_string(),
                color,
                opacity,
            });
            materials.len() - 1
        });
        indices.push(index);
    }
    (indices, materials)
}

/// Deterministic RGB color for a material name missing from the library
/// (FNV-1a hash mapped to a saturated HSV hue).
fn deterministic_material_color(name: &str) -> [f32; 3] {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in name.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hsv_to_rgb((hash % 360) as f32, 0.55, 0.95)
}

/// Convert HSV (h in degrees, s/v in 0..1) to RGB in 0..1.
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let c = v * s;
    let hp = h / 60.0;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r1, g1, b1) = if hp < 1.0 {
        (c, x, 0.0)
    } else if hp < 2.0 {
        (x, c, 0.0)
    } else if hp < 3.0 {
        (0.0, c, x)
    } else if hp < 4.0 {
        (0.0, x, c)
    } else if hp < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = v - c;
    [r1 + m, g1 + m, b1 + m]
}

/// Parse a Wavefront MTL material library.
///
/// Recognized directives: `newmtl`, `Ka`, `Kd`, `Ks`, `Ke`, `d`, `Tr`, `Ns`
/// and `map_Kd`. Lines before the first `newmtl` are ignored; comments start
/// with `#`. Malformed color triples are rejected.
pub fn parse_mtl(data: &[u8]) -> Result<Vec<MtlMaterial>, ArtifactIoError> {
    let text = std::str::from_utf8(data)
        .map_err(|_| ArtifactIoError::Malformed("MTL file is not UTF-8".to_string()))?;
    let mut materials: Vec<MtlMaterial> = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let key = parts.next().unwrap_or("");
        match key {
            "newmtl" => {
                let name = parts.collect::<Vec<_>>().join(" ");
                if name.is_empty() {
                    return Err(ArtifactIoError::Malformed(format!(
                        "line {}: newmtl without a name",
                        line_no + 1
                    )));
                }
                materials.push(MtlMaterial {
                    name,
                    ambient: None,
                    diffuse: None,
                    specular: None,
                    emissive: None,
                    opacity: None,
                    specular_exponent: None,
                    diffuse_map: None,
                });
            }
            "Ka" | "Kd" | "Ks" | "Ke" => {
                let material = materials.last_mut().ok_or_else(|| {
                    ArtifactIoError::Malformed(format!(
                        "line {}: {key} before any newmtl",
                        line_no + 1
                    ))
                })?;
                let color = [
                    parts.next().and_then(|v| v.parse().ok()).ok_or_else(|| {
                        ArtifactIoError::Malformed(format!("line {}: bad {key} color", line_no + 1))
                    })?,
                    parts.next().and_then(|v| v.parse().ok()).ok_or_else(|| {
                        ArtifactIoError::Malformed(format!("line {}: bad {key} color", line_no + 1))
                    })?,
                    parts.next().and_then(|v| v.parse().ok()).ok_or_else(|| {
                        ArtifactIoError::Malformed(format!("line {}: bad {key} color", line_no + 1))
                    })?,
                ];
                match key {
                    "Ka" => material.ambient = Some(color),
                    "Kd" => material.diffuse = Some(color),
                    "Ks" => material.specular = Some(color),
                    _ => material.emissive = Some(color),
                }
            }
            "d" => {
                let material = materials.last_mut().ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: d before any newmtl", line_no + 1))
                })?;
                material.opacity =
                    Some(parts.next().and_then(|v| v.parse().ok()).ok_or_else(|| {
                        ArtifactIoError::Malformed(format!("line {}: bad d value", line_no + 1))
                    })?);
            }
            "Tr" => {
                let material = materials.last_mut().ok_or_else(|| {
                    ArtifactIoError::Malformed(format!(
                        "line {}: Tr before any newmtl",
                        line_no + 1
                    ))
                })?;
                let tr: f32 = parts.next().and_then(|v| v.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad Tr value", line_no + 1))
                })?;
                material.opacity = Some(1.0 - tr);
            }
            "Ns" => {
                let material = materials.last_mut().ok_or_else(|| {
                    ArtifactIoError::Malformed(format!(
                        "line {}: Ns before any newmtl",
                        line_no + 1
                    ))
                })?;
                material.specular_exponent =
                    Some(parts.next().and_then(|v| v.parse().ok()).ok_or_else(|| {
                        ArtifactIoError::Malformed(format!("line {}: bad Ns value", line_no + 1))
                    })?);
            }
            "map_Kd" => {
                let material = materials.last_mut().ok_or_else(|| {
                    ArtifactIoError::Malformed(format!(
                        "line {}: map_Kd before any newmtl",
                        line_no + 1
                    ))
                })?;
                // The path is the rest of the line (may contain spaces).
                let path = line["map_Kd".len()..].trim();
                if path.is_empty() {
                    return Err(ArtifactIoError::Malformed(format!(
                        "line {}: map_Kd without a path",
                        line_no + 1
                    )));
                }
                material.diffuse_map = Some(path.to_string());
            }
            _ => {} // ignore other directives (map_*, illum, etc.)
        }
    }
    Ok(materials)
}

impl ImportedPointCloud {
    /// Convert into a [`DensePointCloud`] with the given coordinate frame.
    pub fn to_dense(self, coordinate_frame: &str) -> DensePointCloud {
        let count = self.positions.len();
        DensePointCloud {
            positions: self.positions,
            colors: if self.colors.len() == count {
                self.colors
            } else {
                vec![[0.8, 0.8, 0.8]; count]
            },
            normals: if self.normals.len() == count {
                self.normals
            } else {
                vec![[0.0, 0.0, 1.0]; count]
            },
            confidence: vec![1.0; count],
            coordinate_frame: coordinate_frame.to_string(),
        }
    }
}

impl ImportedMesh {
    /// Convert into a [`MeshGenerationResult`] attributed to `method`.
    ///
    /// Topology metrics (watertight, genus) are unknown for imported meshes
    /// and reported as false/0; edge length and bounding box are computed.
    pub fn to_mesh_result(self, method: SurfaceReconstructionMethod) -> MeshGenerationResult {
        let vertex_count = self.vertices.len();
        let triangle_count = self.triangles.len();
        let mut edge_sum = 0.0f64;
        let mut edge_count = 0usize;
        let mut min = [f64::MAX; 3];
        let mut max = [f64::MIN; 3];
        for tri in &self.triangles {
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                if let (Some(&pa), Some(&pb)) =
                    (self.vertices.get(a as usize), self.vertices.get(b as usize))
                {
                    edge_sum += dist(pa, pb);
                    edge_count += 1;
                }
            }
        }
        for p in &self.vertices {
            for axis in 0..3 {
                min[axis] = min[axis].min(p[axis]);
                max[axis] = max[axis].max(p[axis]);
            }
        }
        let bounding_box = if self.vertices.is_empty() {
            [0.0; 6]
        } else {
            [min[0], min[1], min[2], max[0], max[1], max[2]]
        };
        MeshGenerationResult {
            vertices: self.vertices,
            triangles: self.triangles,
            normals: self.normals,
            uvs: self.uvs,
            method,
            quality: crate::reconstruction::MeshQualityMetrics {
                vertex_count,
                triangle_count,
                watertight: false,
                genus: 0,
                average_edge_length: if edge_count > 0 {
                    (edge_sum / edge_count as f64) as f32
                } else {
                    0.0
                },
                bounding_box,
            },
        }
    }
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Parse a point cloud from an interchange file.
pub fn parse_point_cloud(
    data: &[u8],
    format: PointCloudFormat,
) -> Result<ImportedPointCloud, ArtifactIoError> {
    match format {
        PointCloudFormat::Ply => parse_ply_point_cloud(data),
        PointCloudFormat::Xyz => parse_xyz(data),
        PointCloudFormat::Pcd => parse_pcd(data),
    }
}

/// Parse a mesh from an interchange file.
pub fn parse_mesh(data: &[u8], format: MeshFormat) -> Result<ImportedMesh, ArtifactIoError> {
    match format {
        MeshFormat::Obj => parse_obj(data),
        MeshFormat::Stl => parse_stl(data),
        MeshFormat::Glb => parse_glb(data),
    }
}

fn parse_xyz(data: &[u8]) -> Result<ImportedPointCloud, ArtifactIoError> {
    let text = std::str::from_utf8(data)
        .map_err(|_| ArtifactIoError::Malformed("XYZ file is not valid UTF-8".to_string()))?;
    let mut positions = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let x = parts
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .ok_or_else(|| {
                ArtifactIoError::Malformed(format!("line {}: bad x coordinate", line_no + 1))
            })?;
        let y = parts
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .ok_or_else(|| {
                ArtifactIoError::Malformed(format!("line {}: bad y coordinate", line_no + 1))
            })?;
        let z = parts
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .ok_or_else(|| {
                ArtifactIoError::Malformed(format!("line {}: bad z coordinate", line_no + 1))
            })?;
        positions.push([x, y, z]);
    }
    if positions.is_empty() {
        return Err(ArtifactIoError::Malformed(
            "XYZ file contains no points".to_string(),
        ));
    }
    Ok(ImportedPointCloud {
        positions,
        colors: Vec::new(),
        normals: Vec::new(),
        format: PointCloudFormat::Xyz,
    })
}

/// Parse a PCD (Point Cloud Data) file — ascii or binary layout.
///
/// Supports the PCL header vocabulary (`VERSION`, `FIELDS`, `SIZE`, `TYPE`,
/// `COUNT`, `WIDTH`, `HEIGHT`, `VIEWPOINT`, `POINTS`, `DATA`). Recognized
/// fields: `x`/`y`/`z` positions, `rgb` packed color (uint32 `0xRRGGBB`, or a
/// float whose bit pattern is that uint32) and `normal_x`/`normal_y`/`normal_z`
/// (or `nx`/`ny`/`nz`) normals. Other fields (intensity, label, padding) are
/// skipped. Organized clouds (`HEIGHT > 1`) are read row-major as a flat list.
/// `binary_compressed` (LZF) is rejected as unsupported.
fn parse_pcd(data: &[u8]) -> Result<ImportedPointCloud, ArtifactIoError> {
    // Header: lines up to and including DATA.
    let mut fields: Vec<String> = Vec::new();
    let mut sizes: Vec<usize> = Vec::new();
    let mut types: Vec<u8> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    let mut points = 0usize;
    let mut data_format: Option<String> = None;
    let mut header_end = None;

    let text_end = data.len().min(64 * 1024);
    let mut cursor = 0usize;
    while cursor < text_end {
        let line_end = data[cursor..]
            .iter()
            .position(|b| *b == b'\n')
            .map(|p| cursor + p)
            .unwrap_or(data.len());
        let line = std::str::from_utf8(&data[cursor..line_end])
            .map_err(|_| ArtifactIoError::Malformed("PCD header is not UTF-8".to_string()))?;
        let line = line.trim();
        cursor = line_end + 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let key = parts.next().unwrap_or("");
        match key {
            "FIELDS" => fields = parts.map(|p| p.to_string()).collect(),
            "SIZE" => {
                sizes = parts.filter_map(|p| p.parse().ok()).collect();
            }
            "TYPE" => {
                types = parts
                    .map(|p| match p.as_bytes().first() {
                        Some(b'I') => b'I',
                        Some(b'U') => b'U',
                        Some(b'F') => b'F',
                        _ => b'?',
                    })
                    .collect();
            }
            "COUNT" => {
                counts = parts.filter_map(|p| p.parse().ok()).collect();
            }
            "POINTS" => {
                points = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
            }
            "DATA" => {
                data_format = parts.next().map(|p| p.to_string());
                header_end = Some(cursor);
                break;
            }
            _ => {}
        }
    }

    let header_end = header_end
        .ok_or_else(|| ArtifactIoError::Malformed("PCD header missing DATA line".to_string()))?;
    if fields.is_empty() || sizes.len() != fields.len() || types.len() != fields.len() {
        return Err(ArtifactIoError::Malformed(
            "PCD FIELDS/SIZE/TYPE counts disagree".to_string(),
        ));
    }
    if counts.len() != fields.len() {
        counts = vec![1; fields.len()];
    }
    if !["x", "y", "z"]
        .iter()
        .all(|axis| fields.iter().any(|f| f == axis))
    {
        return Err(ArtifactIoError::Malformed(
            "PCD missing x/y/z fields".to_string(),
        ));
    }
    if points == 0 {
        return Err(ArtifactIoError::Malformed(
            "PCD contains no points".to_string(),
        ));
    }
    let data_format = data_format
        .ok_or_else(|| ArtifactIoError::Malformed("PCD DATA format missing".to_string()))?;

    // Record layout: byte offset and component count per field.
    let mut offsets = Vec::with_capacity(fields.len());
    let mut record_size = 0usize;
    for index in 0..fields.len() {
        offsets.push(record_size);
        let component_count = counts[index].max(1);
        record_size += sizes[index].saturating_mul(component_count);
    }

    let body = &data[header_end..];

    match data_format.as_str() {
        "ascii" => {
            let body_text = std::str::from_utf8(body).map_err(|_| {
                ArtifactIoError::Malformed("PCD ascii body is not UTF-8".to_string())
            })?;
            let mut positions = Vec::with_capacity(points);
            let mut colors = Vec::new();
            let mut normals = Vec::new();
            for (line_no, line) in body_text.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                // Values appear in FIELDS order; consume COUNT values per field.
                let values: Vec<&str> = trimmed.split_whitespace().collect();
                let mut cursor = 0usize;
                let mut position = [0.0; 3];
                let mut packed_rgb: Option<u32> = None;
                let mut normal = [0.0; 3];
                let mut has_normal = false;
                for index in 0..fields.len() {
                    let component_count = counts[index].max(1);
                    let role = field_role(&fields[index]);
                    if let Some(axis) = role.axis {
                        let raw = values.get(cursor).ok_or_else(|| {
                            ArtifactIoError::Malformed(format!(
                                "line {}: field {} missing",
                                line_no + 1,
                                fields[index]
                            ))
                        })?;
                        let value = raw.parse::<f64>().map_err(|_| {
                            ArtifactIoError::Malformed(format!(
                                "line {}: bad value for field {}",
                                line_no + 1,
                                fields[index]
                            ))
                        })?;
                        match role.kind {
                            FieldRoleKind::Position => position[axis] = value,
                            FieldRoleKind::Normal => {
                                normal[axis] = value;
                                has_normal = true;
                            }
                            FieldRoleKind::Rgb | FieldRoleKind::Other => {}
                        }
                    } else if role.kind == FieldRoleKind::Rgb {
                        let raw = values.get(cursor).ok_or_else(|| {
                            ArtifactIoError::Malformed(format!("line {}: rgb missing", line_no + 1))
                        })?;
                        packed_rgb = Some(pcd_parse_rgb(raw)?);
                    }
                    cursor += component_count;
                }
                positions.push(position);
                if let Some(packed) = packed_rgb {
                    colors.push(pcd_packed_rgb_to_color(packed));
                }
                if has_normal {
                    normals.push([normal[0] as f32, normal[1] as f32, normal[2] as f32]);
                }
                if positions.len() >= points {
                    break;
                }
            }
            if positions.is_empty() {
                return Err(ArtifactIoError::Malformed(
                    "PCD ascii body contains no points".to_string(),
                ));
            }
            Ok(ImportedPointCloud {
                positions,
                colors,
                normals,
                format: PointCloudFormat::Pcd,
            })
        }
        "binary" => {
            if body.len() < points.saturating_mul(record_size) {
                return Err(ArtifactIoError::UnexpectedEof);
            }
            let mut positions = Vec::with_capacity(points);
            let mut colors = Vec::new();
            let mut normals = Vec::new();
            for point in 0..points {
                let base = point * record_size;
                let mut position = [0.0; 3];
                let mut packed_rgb: Option<u32> = None;
                let mut normal = [0.0; 3];
                let mut has_normal = false;
                for index in 0..fields.len() {
                    let role = field_role(&fields[index]);
                    let start = base + offsets[index];
                    match role.kind {
                        FieldRoleKind::Position => {
                            position[role.axis.unwrap()] =
                                pcd_read_scalar(&body[start..], types[index], sizes[index])?;
                        }
                        FieldRoleKind::Normal => {
                            normal[role.axis.unwrap()] =
                                pcd_read_scalar(&body[start..], types[index], sizes[index])?;
                            has_normal = true;
                        }
                        FieldRoleKind::Rgb => {
                            packed_rgb =
                                Some(pcd_read_raw(&body[start..], types[index], sizes[index])?);
                        }
                        FieldRoleKind::Other => {}
                    }
                }
                positions.push(position);
                if let Some(packed) = packed_rgb {
                    colors.push(pcd_packed_rgb_to_color(packed));
                }
                if has_normal {
                    normals.push([normal[0] as f32, normal[1] as f32, normal[2] as f32]);
                }
            }
            Ok(ImportedPointCloud {
                positions,
                colors,
                normals,
                format: PointCloudFormat::Pcd,
            })
        }
        "binary_compressed" => Err(ArtifactIoError::UnsupportedFormat(
            "PCD binary_compressed (LZF) is not supported".to_string(),
        )),
        other => Err(ArtifactIoError::UnsupportedFormat(format!(
            "PCD DATA format '{other}'"
        ))),
    }
}

/// What a PCD field contributes to the imported cloud.
#[derive(Clone, Copy)]
struct FieldRole {
    kind: FieldRoleKind,
    /// Axis index for position/normal fields.
    axis: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldRoleKind {
    Position,
    Normal,
    Rgb,
    Other,
}

fn field_role(name: &str) -> FieldRole {
    match name {
        "x" => FieldRole {
            kind: FieldRoleKind::Position,
            axis: Some(0),
        },
        "y" => FieldRole {
            kind: FieldRoleKind::Position,
            axis: Some(1),
        },
        "z" => FieldRole {
            kind: FieldRoleKind::Position,
            axis: Some(2),
        },
        "normal_x" | "nx" => FieldRole {
            kind: FieldRoleKind::Normal,
            axis: Some(0),
        },
        "normal_y" | "ny" => FieldRole {
            kind: FieldRoleKind::Normal,
            axis: Some(1),
        },
        "normal_z" | "nz" => FieldRole {
            kind: FieldRoleKind::Normal,
            axis: Some(2),
        },
        "rgb" => FieldRole {
            kind: FieldRoleKind::Rgb,
            axis: None,
        },
        _ => FieldRole {
            kind: FieldRoleKind::Other,
            axis: None,
        },
    }
}

/// Read one scalar field from a binary PCD record.
fn pcd_read_scalar(bytes: &[u8], type_code: u8, size: usize) -> Result<f64, ArtifactIoError> {
    if bytes.len() < size {
        return Err(ArtifactIoError::UnexpectedEof);
    }
    Ok(match (type_code, size) {
        (b'F', 4) => f32::from_le_bytes(bytes[0..4].try_into().unwrap()) as f64,
        (b'F', 8) => f64::from_le_bytes(bytes[0..8].try_into().unwrap()),
        (b'I', 1) => i8::from_le_bytes(bytes[0..1].try_into().unwrap()) as f64,
        (b'I', 2) => i16::from_le_bytes(bytes[0..2].try_into().unwrap()) as f64,
        (b'I', 4) => i32::from_le_bytes(bytes[0..4].try_into().unwrap()) as f64,
        (b'I', 8) => i64::from_le_bytes(bytes[0..8].try_into().unwrap()) as f64,
        (b'U', 1) => u8::from_le_bytes(bytes[0..1].try_into().unwrap()) as f64,
        (b'U', 2) => u16::from_le_bytes(bytes[0..2].try_into().unwrap()) as f64,
        (b'U', 4) => u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as f64,
        (b'U', 8) => u64::from_le_bytes(bytes[0..8].try_into().unwrap()) as f64,
        _ => {
            return Err(ArtifactIoError::Malformed(format!(
                "unsupported PCD field type {}/size {size}",
                type_code as char
            )));
        }
    })
}

/// Read one raw field (used for packed rgb) as a u32 bit pattern.
fn pcd_read_raw(bytes: &[u8], type_code: u8, size: usize) -> Result<u32, ArtifactIoError> {
    if bytes.len() < size {
        return Err(ArtifactIoError::UnexpectedEof);
    }
    Ok(match (type_code, size) {
        (b'U', 4) => u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
        (b'F', 4) => f32::from_le_bytes(bytes[0..4].try_into().unwrap()).to_bits(),
        (b'U', 8) => u64::from_le_bytes(bytes[0..8].try_into().unwrap()) as u32,
        _ => {
            return Err(ArtifactIoError::Malformed(format!(
                "unsupported PCD rgb field type {}/size {size}",
                type_code as char
            )));
        }
    })
}

/// PCL packs rgb as uint32 `0xRRGGBB` (alpha byte unused).
fn pcd_packed_rgb_to_color(packed: u32) -> [f32; 3] {
    [
        ((packed >> 16) & 0xFF) as f32 / 255.0,
        ((packed >> 8) & 0xFF) as f32 / 255.0,
        (packed & 0xFF) as f32 / 255.0,
    ]
}

/// Parse an ascii rgb value (decimal packed uint or float bit pattern).
fn pcd_parse_rgb(raw: &str) -> Result<u32, ArtifactIoError> {
    if let Ok(packed) = raw.parse::<u32>() {
        return Ok(packed);
    }
    if let Ok(value) = raw.parse::<f32>() {
        return Ok(value.to_bits());
    }
    Err(ArtifactIoError::Malformed(format!(
        "bad PCD rgb value '{raw}'"
    )))
}

/// One PLY header property.
struct PlyProperty {
    name: String,
    kind: PlyKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlyKind {
    Float,
    Double,
    UChar,
    Int,
    Uint,
    Short,
    UShort,
}

impl PlyKind {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "float" | "float32" => PlyKind::Float,
            "double" | "float64" => PlyKind::Double,
            "uchar" | "uint8" => PlyKind::UChar,
            "char" | "int8" => PlyKind::Int,
            "ushort" | "uint16" => PlyKind::UShort,
            "short" | "int16" => PlyKind::Short,
            "uint" | "uint32" => PlyKind::Uint,
            "int" | "int32" => PlyKind::Int,
            _ => return None,
        })
    }

    fn width(&self) -> usize {
        match self {
            PlyKind::Float => 4,
            PlyKind::Double => 8,
            PlyKind::UChar | PlyKind::Int => 1,
            PlyKind::UShort | PlyKind::Short => 2,
            PlyKind::Uint => 4,
        }
    }
}

fn parse_ply_point_cloud(data: &[u8]) -> Result<ImportedPointCloud, ArtifactIoError> {
    // Locate end_header.
    let header_end = data
        .windows(11)
        .position(|w| w == b"end_header\n")
        .map(|p| p + 11)
        .ok_or_else(|| ArtifactIoError::Malformed("PLY header not terminated".to_string()))?;
    let header = std::str::from_utf8(&data[..header_end])
        .map_err(|_| ArtifactIoError::Malformed("PLY header is not UTF-8".to_string()))?;

    let mut format = None;
    let mut vertex_count = 0usize;
    let mut properties: Vec<PlyProperty> = Vec::new();
    let mut in_vertex = false;
    for line in header.lines() {
        let line = line.trim();
        if line.starts_with("format ") {
            format = Some(line.split_whitespace().nth(1).unwrap_or("").to_string());
        } else if line.starts_with("element ") {
            let name = line.split_whitespace().nth(1).unwrap_or("");
            in_vertex = name == "vertex";
            if in_vertex {
                vertex_count = line
                    .split_whitespace()
                    .nth(2)
                    .and_then(|v| v.parse::<usize>().ok())
                    .ok_or_else(|| {
                        ArtifactIoError::Malformed("PLY vertex count missing".to_string())
                    })?;
            }
        } else if line.starts_with("property ") && in_vertex {
            let parts: Vec<&str> = line.split_whitespace().collect();
            // "property list <count> <type> <name>" — skip list properties.
            if parts.len() >= 4 && parts[1] == "list" {
                continue;
            }
            // Scalar: "property <type> <name>".
            if parts.len() == 3
                && let Some(kind) = PlyKind::from_name(parts[1])
            {
                properties.push(PlyProperty {
                    name: parts[2].to_string(),
                    kind,
                });
            }
        }
    }
    if vertex_count == 0 {
        return Err(ArtifactIoError::Malformed(
            "PLY contains no vertices".to_string(),
        ));
    }

    let fmt = format.unwrap_or_default();
    let body = &data[header_end..];
    let cloud = if fmt == "ascii" {
        parse_ply_ascii(body, vertex_count, &properties)?
    } else if fmt == "binary_little_endian" {
        parse_ply_binary_le(body, vertex_count, &properties)?
    } else {
        return Err(ArtifactIoError::UnsupportedFormat(format!(
            "PLY format '{fmt}'"
        )));
    };
    Ok(ImportedPointCloud {
        format: PointCloudFormat::Ply,
        ..cloud
    })
}

fn ply_field_index(props: &[PlyProperty], name: &str) -> Option<usize> {
    props.iter().position(|p| p.name == name)
}

fn parse_ply_ascii(
    body: &[u8],
    count: usize,
    props: &[PlyProperty],
) -> Result<ImportedPointCloud, ArtifactIoError> {
    let text = std::str::from_utf8(body)
        .map_err(|_| ArtifactIoError::Malformed("PLY body is not UTF-8".to_string()))?;
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    let mut rows = 0usize;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let get = |name: &str| -> Option<f64> {
            let idx = ply_field_index(props, name)?;
            parts.get(idx).and_then(|v| v.parse::<f64>().ok())
        };
        let x = get("x").ok_or(ArtifactIoError::Malformed("PLY vertex missing x".into()))?;
        let y = get("y").ok_or(ArtifactIoError::Malformed("PLY vertex missing y".into()))?;
        let z = get("z").ok_or(ArtifactIoError::Malformed("PLY vertex missing z".into()))?;
        positions.push([x, y, z]);
        if let (Some(r), Some(g), Some(b)) = (get("red"), get("green"), get("blue")) {
            colors.push([r as f32, g as f32, b as f32]);
        }
        if let (Some(nx), Some(ny), Some(nz)) = (get("nx"), get("ny"), get("nz")) {
            normals.push([nx as f32, ny as f32, nz as f32]);
        }
        rows += 1;
    }
    if rows != count {
        return Err(ArtifactIoError::Malformed(format!(
            "PLY header declares {count} vertices but body has {rows}"
        )));
    }
    Ok(ImportedPointCloud {
        positions,
        colors,
        normals,
        format: PointCloudFormat::Ply,
    })
}

fn parse_ply_binary_le(
    body: &[u8],
    count: usize,
    props: &[PlyProperty],
) -> Result<ImportedPointCloud, ArtifactIoError> {
    let stride: usize = props.iter().map(|p| p.kind.width()).sum();
    if stride == 0 {
        return Err(ArtifactIoError::Malformed(
            "PLY vertex properties have no width".to_string(),
        ));
    }
    // checked_mul: a hostile header can declare a huge vertex count.
    let required = stride
        .checked_mul(count)
        .ok_or(ArtifactIoError::UnexpectedEof)?;
    if body.len() < required {
        return Err(ArtifactIoError::UnexpectedEof);
    }
    let mut positions = Vec::with_capacity(count);
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    let mut offsets = Vec::with_capacity(props.len());
    let mut acc = 0usize;
    for p in props {
        offsets.push(acc);
        acc += p.kind.width();
    }
    let read_f64 = |buf: &[u8], off: usize, kind: PlyKind| -> Option<f64> {
        match kind {
            PlyKind::Float => {
                Some(f32::from_le_bytes(buf.get(off..off + 4)?.try_into().ok()?) as f64)
            }
            PlyKind::Double => Some(f64::from_le_bytes(buf.get(off..off + 8)?.try_into().ok()?)),
            PlyKind::UChar => Some(*buf.get(off)? as f64),
            PlyKind::Int => Some(buf.get(off..off + 1)?[0] as f64),
            PlyKind::UShort => {
                Some(u16::from_le_bytes(buf.get(off..off + 2)?.try_into().ok()?) as f64)
            }
            PlyKind::Short => {
                Some(i16::from_le_bytes(buf.get(off..off + 2)?.try_into().ok()?) as f64)
            }
            PlyKind::Uint => {
                Some(u32::from_le_bytes(buf.get(off..off + 4)?.try_into().ok()?) as f64)
            }
        }
    };
    for i in 0..count {
        let rec = &body[i * stride..(i + 1) * stride];
        let field = |name: &str| -> Result<Option<f64>, ArtifactIoError> {
            match ply_field_index(props, name) {
                None => Ok(None),
                Some(idx) => read_f64(rec, offsets[idx], props[idx].kind)
                    .map(Some)
                    .ok_or(ArtifactIoError::UnexpectedEof),
            }
        };
        let required = |name: &str| -> Result<f64, ArtifactIoError> {
            field(name)?
                .ok_or_else(|| ArtifactIoError::Malformed(format!("PLY vertex missing {name}")))
        };
        let x = required("x")?;
        let y = required("y")?;
        let z = required("z")?;
        positions.push([x, y, z]);
        if let (Some(r), Some(g), Some(b)) = (field("red")?, field("green")?, field("blue")?) {
            colors.push([r as f32, g as f32, b as f32]);
        }
        if let (Some(nx), Some(ny), Some(nz)) = (field("nx")?, field("ny")?, field("nz")?) {
            normals.push([nx as f32, ny as f32, nz as f32]);
        }
    }
    Ok(ImportedPointCloud {
        positions,
        colors,
        normals,
        format: PointCloudFormat::Ply,
    })
}

fn parse_obj(data: &[u8]) -> Result<ImportedMesh, ArtifactIoError> {
    let text = std::str::from_utf8(data)
        .map_err(|_| ArtifactIoError::Malformed("OBJ file is not UTF-8".to_string()))?;
    let mut v: Vec<[f64; 3]> = Vec::new();
    let mut vt: Vec<[f32; 2]> = Vec::new();
    let mut vn: Vec<[f32; 3]> = Vec::new();
    // Per-corner arrays.
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    // Per-triangle material names from `usemtl` directives.
    let mut face_materials: Vec<Option<String>> = Vec::new();
    let mut current_material: Option<String> = None;

    // Resolve one OBJ face index (1-based, negative = relative to end).
    let resolve = |idx: i64, len: usize| -> Result<usize, ArtifactIoError> {
        let resolved = if idx > 0 {
            (idx - 1) as usize
        } else if idx < 0 {
            (len as i64 + idx) as usize
        } else {
            return Err(ArtifactIoError::Malformed("OBJ face index is zero".into()));
        };
        if resolved >= len {
            return Err(ArtifactIoError::IndexOutOfRange(resolved));
        }
        Ok(resolved)
    };

    for (line_no, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let x = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad v", line_no + 1))
                })?;
                let y = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad v", line_no + 1))
                })?;
                let z = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad v", line_no + 1))
                })?;
                v.push([x, y, z]);
            }
            Some("vt") => {
                let u = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad vt", line_no + 1))
                })?;
                let w = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad vt", line_no + 1))
                })?;
                vt.push([u, w]);
            }
            Some("vn") => {
                let x = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad vn", line_no + 1))
                })?;
                let y = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad vn", line_no + 1))
                })?;
                let z = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad vn", line_no + 1))
                })?;
                vn.push([x, y, z]);
            }
            Some("f") => {
                // Collect corner tokens: v, v/vt, v//vn, v/vt/vn.
                let mut corners: Vec<(usize, Option<usize>, Option<usize>)> = Vec::new();
                for tok in parts {
                    let fields: Vec<&str> = tok.split('/').collect();
                    let vi = resolve(
                        fields[0].parse().map_err(|_| {
                            ArtifactIoError::Malformed(format!(
                                "line {}: bad face index",
                                line_no + 1
                            ))
                        })?,
                        v.len(),
                    )?;
                    let ti = if fields.len() > 1 && !fields[1].is_empty() {
                        Some(resolve(
                            fields[1].parse().map_err(|_| {
                                ArtifactIoError::Malformed(format!(
                                    "line {}: bad vt index",
                                    line_no + 1
                                ))
                            })?,
                            vt.len(),
                        )?)
                    } else {
                        None
                    };
                    let ni = if fields.len() > 2 && !fields[2].is_empty() {
                        Some(resolve(
                            fields[2].parse().map_err(|_| {
                                ArtifactIoError::Malformed(format!(
                                    "line {}: bad vn index",
                                    line_no + 1
                                ))
                            })?,
                            vn.len(),
                        )?)
                    } else {
                        None
                    };
                    corners.push((vi, ti, ni));
                }
                if corners.len() < 3 {
                    return Err(ArtifactIoError::Malformed(format!(
                        "line {}: face with fewer than 3 corners",
                        line_no + 1
                    )));
                }
                // Fan-triangulate polygons.
                for k in 1..corners.len() - 1 {
                    for &ci in &[corners[0], corners[k], corners[k + 1]] {
                        let (vi, ti, ni) = ci;
                        vertices.push(v[vi]);
                        normals.push(ni.map(|n| vn[n]).unwrap_or([0.0, 0.0, 0.0]));
                        uvs.push(ti.map(|t| vt[t]).unwrap_or([0.0, 0.0]));
                    }
                    let base = (triangles.len() as u32) * 3;
                    triangles.push([base, base + 1, base + 2]);
                    face_materials.push(current_material.clone());
                }
            }
            Some("usemtl") => {
                let name = parts.collect::<Vec<_>>().join(" ");
                current_material = if name.is_empty() { None } else { Some(name) };
            }
            _ => {} // ignore other directives (o, g, s, mtllib, …)
        }
    }
    if vertices.is_empty() {
        return Err(ArtifactIoError::Malformed(
            "OBJ contains no faces".to_string(),
        ));
    }
    Ok(ImportedMesh {
        vertices,
        normals,
        uvs,
        triangles,
        face_materials,
        format: MeshFormat::Obj,
    })
}

fn parse_stl(data: &[u8]) -> Result<ImportedMesh, ArtifactIoError> {
    // Binary STL: 80-byte header, uint32 triangle count, 50 bytes per triangle.
    if data.len() >= 84 {
        let count = u32::from_le_bytes(data[80..84].try_into().unwrap()) as usize;
        // checked_mul: arbitrary bytes at offset 80 can decode to a huge count.
        if count
            .checked_mul(50)
            .is_some_and(|bytes| data.len() == 84 + bytes)
        {
            let mut vertices = Vec::with_capacity(count * 3);
            let mut normals = Vec::with_capacity(count * 3);
            let mut triangles = Vec::with_capacity(count);
            for i in 0..count {
                let rec = &data[84 + i * 50..84 + (i + 1) * 50];
                let nx = f32::from_le_bytes(rec[0..4].try_into().unwrap());
                let ny = f32::from_le_bytes(rec[4..8].try_into().unwrap());
                let nz = f32::from_le_bytes(rec[8..12].try_into().unwrap());
                for v in 0..3 {
                    let off = 12 + v * 12;
                    let x = f32::from_le_bytes(rec[off..off + 4].try_into().unwrap()) as f64;
                    let y = f32::from_le_bytes(rec[off + 4..off + 8].try_into().unwrap()) as f64;
                    let z = f32::from_le_bytes(rec[off + 8..off + 12].try_into().unwrap()) as f64;
                    vertices.push([x, y, z]);
                    normals.push([nx, ny, nz]);
                }
                let base = (i as u32) * 3;
                triangles.push([base, base + 1, base + 2]);
            }
            return Ok(ImportedMesh {
                vertices,
                normals,
                uvs: Vec::new(),
                triangles,
                face_materials: Vec::new(),
                format: MeshFormat::Stl,
            });
        }
    }
    // ASCII STL.
    let text = std::str::from_utf8(data)
        .map_err(|_| ArtifactIoError::Malformed("STL file is not valid UTF-8".to_string()))?;
    let mut vertices = Vec::new();
    let mut normals = Vec::new();
    let mut triangles = Vec::new();
    let mut current_normal = [0.0f32; 3];
    let mut facet_vertices = Vec::new();
    let mut in_facet = false;
    for (line_no, line) in text.lines().enumerate() {
        let line = line.trim();
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("facet") => {
                in_facet = true;
                facet_vertices.clear();
                if parts.next().is_some_and(|n| n == "normal") {
                    let nx = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                        ArtifactIoError::Malformed(format!("line {}: bad normal", line_no + 1))
                    })?;
                    let ny = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                        ArtifactIoError::Malformed(format!("line {}: bad normal", line_no + 1))
                    })?;
                    let nz = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                        ArtifactIoError::Malformed(format!("line {}: bad normal", line_no + 1))
                    })?;
                    current_normal = [nx, ny, nz];
                }
            }
            Some("vertex") if in_facet => {
                let x = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad vertex", line_no + 1))
                })?;
                let y = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad vertex", line_no + 1))
                })?;
                let z = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    ArtifactIoError::Malformed(format!("line {}: bad vertex", line_no + 1))
                })?;
                facet_vertices.push([x, y, z]);
            }
            Some("endfacet") if in_facet => {
                if facet_vertices.len() != 3 {
                    return Err(ArtifactIoError::Malformed(format!(
                        "line {}: facet without 3 vertices",
                        line_no + 1
                    )));
                }
                let base = vertices.len() as u32;
                for v in facet_vertices.drain(..) {
                    vertices.push(v);
                    normals.push(current_normal);
                }
                triangles.push([base, base + 1, base + 2]);
                in_facet = false;
            }
            _ => {}
        }
    }
    if triangles.is_empty() {
        return Err(ArtifactIoError::Malformed(
            "STL contains no facets".to_string(),
        ));
    }
    Ok(ImportedMesh {
        vertices,
        normals,
        uvs: Vec::new(),
        triangles,
        face_materials: Vec::new(),
        format: MeshFormat::Stl,
    })
}

/// Export a point cloud as ASCII PLY with colors and normals.
pub fn export_point_cloud_ply(cloud: &DensePointCloud) -> Vec<u8> {
    let mut out = String::new();
    out.push_str("ply\nformat ascii 1.0\n");
    out.push_str(&format!("element vertex {}\n", cloud.positions.len()));
    out.push_str("property double x\nproperty double y\nproperty double z\n");
    if !cloud.colors.is_empty() {
        out.push_str("property float red\nproperty float green\nproperty float blue\n");
    }
    if !cloud.normals.is_empty() {
        out.push_str("property float nx\nproperty float ny\nproperty float nz\n");
    }
    out.push_str("end_header\n");
    for i in 0..cloud.positions.len() {
        let p = cloud.positions[i];
        out.push_str(&format!("{} {} {}", p[0], p[1], p[2]));
        if let Some(c) = cloud.colors.get(i) {
            out.push_str(&format!(" {} {} {}", c[0], c[1], c[2]));
        }
        if let Some(n) = cloud.normals.get(i) {
            out.push_str(&format!(" {} {} {}", n[0], n[1], n[2]));
        }
        out.push('\n');
    }
    out.into_bytes()
}

/// Export a point cloud as ASCII PCD (PCL header vocabulary, float64 positions).
///
/// Colors are packed as uint32 `0xRRGGBB`; normals use `normal_x/y/z` fields.
pub fn export_point_cloud_pcd(cloud: &DensePointCloud) -> Vec<u8> {
    let count = cloud.positions.len();
    let mut fields = vec!["x", "y", "z"];
    let mut sizes: Vec<usize> = vec![8, 8, 8];
    let mut types = vec!["F", "F", "F"];
    if !cloud.colors.is_empty() {
        fields.push("rgb");
        sizes.push(4);
        types.push("U");
    }
    if !cloud.normals.is_empty() {
        fields.extend(["normal_x", "normal_y", "normal_z"]);
        sizes.extend([4, 4, 4]);
        types.extend(["F", "F", "F"]);
    }
    let mut out = String::new();
    out.push_str("# .PCD v0.7 - Point Cloud Data file format\n");
    out.push_str("VERSION 0.7\n");
    out.push_str(&format!("FIELDS {}\n", fields.join(" ")));
    out.push_str(&format!(
        "SIZE {}\n",
        sizes
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    ));
    out.push_str(&format!("TYPE {}\n", types.join(" ")));
    out.push_str(&format!("COUNT {}\n", vec!["1"; fields.len()].join(" ")));
    out.push_str(&format!("WIDTH {count}\nHEIGHT 1\n"));
    out.push_str("VIEWPOINT 0 0 0 1 0 0 0\n");
    out.push_str(&format!("POINTS {count}\nDATA ascii\n"));
    for i in 0..count {
        let p = cloud.positions[i];
        out.push_str(&format!("{} {} {}", p[0], p[1], p[2]));
        if let Some(c) = cloud.colors.get(i) {
            let packed = ((c[0] * 255.0).round() as u32) << 16
                | ((c[1] * 255.0).round() as u32) << 8
                | (c[2] * 255.0).round() as u32;
            out.push_str(&format!(" {packed}"));
        }
        if let Some(n) = cloud.normals.get(i) {
            out.push_str(&format!(" {} {} {}", n[0], n[1], n[2]));
        }
        out.push('\n');
    }
    out.into_bytes()
}

/// Export mesh parts as Wavefront OBJ (per-corner vertices, normals and UVs).
pub fn export_obj_parts(
    vertices: &[[f64; 3]],
    normals: &[[f32; 3]],
    uvs: &[[f32; 2]],
    triangles: &[[u32; 3]],
) -> String {
    let mut out = String::new();
    out.push_str("# img2mesh mesh export\n");
    for v in vertices {
        out.push_str(&format!("v {} {} {}\n", v[0], v[1], v[2]));
    }
    for n in normals {
        out.push_str(&format!("vn {} {} {}\n", n[0], n[1], n[2]));
    }
    for t in uvs {
        out.push_str(&format!("vt {} {}\n", t[0], t[1]));
    }
    for tri in triangles {
        // Per-corner indices: position/uv/normal.
        let corner = |i: usize| -> String {
            let v = i + 1;
            if uvs.is_empty() && normals.is_empty() {
                format!("{v}")
            } else if normals.is_empty() {
                format!("{v}/{v}")
            } else {
                format!("{v}/{v}/{v}")
            }
        };
        out.push_str(&format!(
            "f {} {} {}\n",
            corner(tri[0] as usize),
            corner(tri[1] as usize),
            corner(tri[2] as usize)
        ));
    }
    out
}

/// Export a mesh as Wavefront OBJ.
pub fn export_mesh_obj(mesh: &MeshGenerationResult) -> String {
    export_obj_parts(&mesh.vertices, &mesh.normals, &mesh.uvs, &mesh.triangles)
}

/// Export mesh parts as binary STL (per-facet normals computed from vertices).
pub fn export_stl_parts(vertices: &[[f64; 3]], triangles: &[[u32; 3]]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"img2mesh binary STL");
    out.resize(80, 0);
    out.extend_from_slice(&(triangles.len() as u32).to_le_bytes());
    for tri in triangles {
        let a = vertices[tri[0] as usize];
        let b = vertices[tri[1] as usize];
        let c = vertices[tri[2] as usize];
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let n = if len > 0.0 {
            [n[0] / len, n[1] / len, n[2] / len]
        } else {
            [0.0, 0.0, 0.0]
        };
        out.extend_from_slice(&(n[0] as f32).to_le_bytes());
        out.extend_from_slice(&(n[1] as f32).to_le_bytes());
        out.extend_from_slice(&(n[2] as f32).to_le_bytes());
        for p in [a, b, c] {
            out.extend_from_slice(&(p[0] as f32).to_le_bytes());
            out.extend_from_slice(&(p[1] as f32).to_le_bytes());
            out.extend_from_slice(&(p[2] as f32).to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes()); // attribute byte count
    }
    out
}

/// Export a mesh as binary STL.
pub fn export_mesh_stl(mesh: &MeshGenerationResult) -> Vec<u8> {
    export_stl_parts(&mesh.vertices, &mesh.triangles)
}

/// Export mesh parts as GLB (glTF 2.0 binary).
///
/// Writes POSITION (float32 VEC3, with min/max), optional NORMAL (float32
/// VEC3) and TEXCOORD_0 (float32 VEC2) attributes plus uint32 indices into
/// one BIN chunk. Vertex positions are stored as float32; the in-memory
/// f64 precision is reduced on export.
pub fn export_glb_parts(
    vertices: &[[f64; 3]],
    normals: &[[f32; 3]],
    uvs: &[[f32; 2]],
    triangles: &[[u32; 3]],
) -> Vec<u8> {
    // Binary buffer layout: positions, normals, uvs, indices.
    // Every component is 4 bytes, so sequential layout stays 4-byte aligned.
    let mut bin: Vec<u8> = Vec::new();
    let mut min = [f64::MAX; 3];
    let mut max = [f64::MIN; 3];
    for v in vertices {
        for axis in 0..3 {
            min[axis] = min[axis].min(v[axis]);
            max[axis] = max[axis].max(v[axis]);
        }
        for component in v {
            bin.extend_from_slice(&(*component as f32).to_le_bytes());
        }
    }
    if vertices.is_empty() {
        min = [0.0; 3];
        max = [0.0; 3];
    }
    let position_offset = 0usize;
    let position_length = vertices.len() * 3 * 4;

    let normal_offset = bin.len();
    for n in normals {
        for component in n {
            bin.extend_from_slice(&component.to_le_bytes());
        }
    }
    let normal_length = normals.len() * 3 * 4;

    let uv_offset = bin.len();
    for t in uvs {
        bin.extend_from_slice(&t[0].to_le_bytes());
        bin.extend_from_slice(&t[1].to_le_bytes());
    }
    let uv_length = uvs.len() * 2 * 4;

    let index_offset = bin.len();
    for tri in triangles {
        for idx in tri {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
    }
    let index_length = triangles.len() * 3 * 4;

    // Accessor/bufferView indices depend on which optional attributes exist.
    let mut attributes = serde_json::Map::new();
    let mut accessors = Vec::new();
    let mut buffer_views = Vec::new();

    attributes.insert("POSITION".to_string(), serde_json::Value::Number(0.into()));
    accessors.push(serde_json::json!({
        "bufferView": 0,
        "componentType": 5126,
        "count": vertices.len(),
        "type": "VEC3",
        "min": [min[0], min[1], min[2]],
        "max": [max[0], max[1], max[2]],
    }));
    buffer_views.push(serde_json::json!({
        "buffer": 0,
        "byteOffset": position_offset,
        "byteLength": position_length,
        "target": 34962,
    }));

    let mut next_accessor = 1usize;
    let mut next_view = 1usize;
    if !normals.is_empty() {
        attributes.insert(
            "NORMAL".to_string(),
            serde_json::Value::Number((next_accessor as u64).into()),
        );
        accessors.push(serde_json::json!({
            "bufferView": next_view,
            "componentType": 5126,
            "count": normals.len(),
            "type": "VEC3",
        }));
        buffer_views.push(serde_json::json!({
            "buffer": 0,
            "byteOffset": normal_offset,
            "byteLength": normal_length,
            "target": 34962,
        }));
        next_accessor += 1;
        next_view += 1;
    }
    if !uvs.is_empty() {
        attributes.insert(
            "TEXCOORD_0".to_string(),
            serde_json::Value::Number((next_accessor as u64).into()),
        );
        accessors.push(serde_json::json!({
            "bufferView": next_view,
            "componentType": 5126,
            "count": uvs.len(),
            "type": "VEC2",
        }));
        buffer_views.push(serde_json::json!({
            "buffer": 0,
            "byteOffset": uv_offset,
            "byteLength": uv_length,
            "target": 34962,
        }));
        next_accessor += 1;
        next_view += 1;
    }

    let mut primitive = serde_json::json!({ "attributes": attributes });
    if !triangles.is_empty() {
        primitive["indices"] = serde_json::Value::Number((next_accessor as u64).into());
        accessors.push(serde_json::json!({
            "bufferView": next_view,
            "componentType": 5125,
            "count": triangles.len() * 3,
            "type": "SCALAR",
        }));
        buffer_views.push(serde_json::json!({
            "buffer": 0,
            "byteOffset": index_offset,
            "byteLength": index_length,
            "target": 34963,
        }));
    }

    let json = serde_json::json!({
        "asset": { "version": "2.0", "generator": "img2mesh" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [primitive] }],
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{ "byteLength": bin.len() }],
    });
    let mut json_bytes = serde_json::to_vec(&json).expect("GLB JSON serialization cannot fail");
    // JSON chunk pads with spaces to a 4-byte boundary.
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    // BIN chunk pads with zeros to a 4-byte boundary.
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let total_length = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total_length);
    out.extend_from_slice(&0x46546C67u32.to_le_bytes()); // "glTF"
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_length as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes()); // "JSON"
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes()); // "BIN\0"
    out.extend_from_slice(&bin);
    out
}

/// Export a mesh as GLB (glTF 2.0 binary).
pub fn export_mesh_glb(mesh: &MeshGenerationResult) -> Vec<u8> {
    export_glb_parts(&mesh.vertices, &mesh.normals, &mesh.uvs, &mesh.triangles)
}

/// Parse a GLB (glTF binary) mesh file.
///
/// This is a minimal parser that extracts mesh geometry from the first mesh
/// primitive. It supports POSITION, NORMAL, TEXCOORD_0 attributes and indices
/// with component types 5120 (BYTE), 5121 (UNSIGNED_BYTE), 5122 (SHORT),
/// 5123 (UNSIGNED_SHORT), 5125 (UNSIGNED_INT) and 5126 (FLOAT).
///
/// Limitations: single primitive per mesh, no skeletal animation, no
/// morph targets, no KHR extensions, no texture loading.
fn parse_glb(data: &[u8]) -> Result<ImportedMesh, ArtifactIoError> {
    // GLB header: magic (0x46546C67), version (2), length.
    if data.len() < 12 {
        return Err(ArtifactIoError::Malformed(
            "GLB file too short for header".to_string(),
        ));
    }
    let magic = u32::from_le_bytes(data[0..4].try_into().unwrap());
    if magic != 0x46546C67 {
        return Err(ArtifactIoError::Malformed("GLB magic mismatch".to_string()));
    }
    let version = u32::from_le_bytes(data[4..8].try_into().unwrap());
    if version != 2 {
        return Err(ArtifactIoError::Malformed(format!(
            "unsupported GLB version {version}"
        )));
    }
    let total_length = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
    if data.len() < total_length {
        return Err(ArtifactIoError::Malformed(
            "GLB file shorter than declared length".to_string(),
        ));
    }

    // Parse chunks.
    let mut offset = 12;
    let mut json_chunk: Option<&[u8]> = None;
    let mut bin_chunk: Option<&[u8]> = None;
    while offset + 8 <= data.len() {
        let chunk_length =
            u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap()) as usize;
        let chunk_type = u32::from_le_bytes(data[offset + 4..offset + 8].try_into().unwrap());
        offset += 8;
        if offset + chunk_length > data.len() {
            return Err(ArtifactIoError::UnexpectedEof);
        }
        let chunk_data = &data[offset..offset + chunk_length];
        match chunk_type {
            0x4E4F534A => json_chunk = Some(chunk_data), // "JSON"
            0x004E4942 => bin_chunk = Some(chunk_data),  // "BIN\0"
            _ => {}                                      // Skip unknown chunks.
        }
        offset += chunk_length;
    }

    let json_data = json_chunk
        .ok_or_else(|| ArtifactIoError::Malformed("GLB missing JSON chunk".to_string()))?;
    let json: serde_json::Value = serde_json::from_slice(json_data)
        .map_err(|e| ArtifactIoError::Malformed(format!("GLB JSON parse error: {e}")))?;

    // Extract the first mesh's first primitive.
    let meshes = json["meshes"]
        .as_array()
        .ok_or_else(|| ArtifactIoError::Malformed("GLB missing meshes array".to_string()))?;
    let first_mesh = meshes
        .first()
        .ok_or_else(|| ArtifactIoError::Malformed("GLB has no meshes".to_string()))?;
    let primitives = first_mesh["primitives"]
        .as_array()
        .ok_or_else(|| ArtifactIoError::Malformed("GLB mesh has no primitives".to_string()))?;
    let primitive = primitives
        .first()
        .ok_or_else(|| ArtifactIoError::Malformed("GLB primitive is empty".to_string()))?;

    let attributes = &primitive["attributes"];
    let accessors = json["accessors"]
        .as_array()
        .ok_or_else(|| ArtifactIoError::Malformed("GLB missing accessors array".to_string()))?;
    let buffer_views = json["bufferViews"]
        .as_array()
        .ok_or_else(|| ArtifactIoError::Malformed("GLB missing bufferViews array".to_string()))?;
    let buffers = json["buffers"]
        .as_array()
        .ok_or_else(|| ArtifactIoError::Malformed("GLB missing buffers array".to_string()))?;

    // Extract POSITION (required).
    let position_accessor_idx = attributes["POSITION"]
        .as_u64()
        .ok_or_else(|| ArtifactIoError::Malformed("GLB primitive missing POSITION".to_string()))?;
    let positions = extract_accessor_data(
        accessors,
        buffer_views,
        buffers,
        bin_chunk,
        position_accessor_idx as usize,
        3, // VEC3
    )?;

    // Extract NORMAL (optional).
    let normals = if let Some(normal_idx) = attributes["NORMAL"].as_u64() {
        extract_accessor_data(
            accessors,
            buffer_views,
            buffers,
            bin_chunk,
            normal_idx as usize,
            3,
        )?
    } else {
        vec![]
    };

    // Extract TEXCOORD_0 (optional).
    let uvs = if let Some(tex_idx) = attributes["TEXCOORD_0"].as_u64() {
        extract_accessor_data(
            accessors,
            buffer_views,
            buffers,
            bin_chunk,
            tex_idx as usize,
            2, // VEC2
        )?
    } else {
        vec![]
    };

    // Extract indices (optional; if missing, assume sequential triangles).
    let triangles = if let Some(indices_idx) = primitive["indices"].as_u64() {
        let indices = extract_accessor_data(
            accessors,
            buffer_views,
            buffers,
            bin_chunk,
            indices_idx as usize,
            1, // SCALAR
        )?;
        let mut triangles = Vec::new();
        for chunk in indices.chunks(3) {
            if chunk.len() == 3 {
                triangles.push([chunk[0] as u32, chunk[1] as u32, chunk[2] as u32]);
            }
        }
        triangles
    } else {
        // No indices: assume sequential triangles.
        let mut triangles = Vec::new();
        let mut i = 0;
        while i + 2 < positions.len() {
            triangles.push([i as u32, (i + 1) as u32, (i + 2) as u32]);
            i += 3;
        }
        triangles
    };

    // Convert positions/normals/uvs from f64 to the expected types.
    let vertices: Vec<[f64; 3]> = positions.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
    let normals_final: Vec<[f32; 3]> = normals
        .chunks(3)
        .map(|c| [c[0] as f32, c[1] as f32, c[2] as f32])
        .collect();
    let uvs_final: Vec<[f32; 2]> = uvs.chunks(2).map(|c| [c[0] as f32, c[1] as f32]).collect();

    Ok(ImportedMesh {
        vertices,
        normals: normals_final,
        uvs: uvs_final,
        triangles,
        face_materials: Vec::new(),
        format: MeshFormat::Glb,
    })
}

/// Extract data from a glTF accessor.
///
/// Returns a flat array of f64 values. The `components_per_element` parameter
/// specifies how many values per vertex (1 for SCALAR, 2 for VEC2, 3 for VEC3).
fn extract_accessor_data(
    accessors: &[serde_json::Value],
    buffer_views: &[serde_json::Value],
    buffers: &[serde_json::Value],
    bin_chunk: Option<&[u8]>,
    accessor_idx: usize,
    components_per_element: usize,
) -> Result<Vec<f64>, ArtifactIoError> {
    let accessor = accessors
        .get(accessor_idx)
        .ok_or(ArtifactIoError::IndexOutOfRange(accessor_idx))?;
    let buffer_view_idx = accessor["bufferView"]
        .as_u64()
        .ok_or_else(|| ArtifactIoError::Malformed("accessor missing bufferView".to_string()))?;
    let component_type = accessor["componentType"]
        .as_u64()
        .ok_or_else(|| ArtifactIoError::Malformed("accessor missing componentType".to_string()))?;
    let count = accessor["count"]
        .as_u64()
        .ok_or_else(|| ArtifactIoError::Malformed("accessor missing count".to_string()))?
        as usize;
    let byte_offset = accessor["byteOffset"].as_u64().unwrap_or(0) as usize;

    let buffer_view = buffer_views
        .get(buffer_view_idx as usize)
        .ok_or(ArtifactIoError::IndexOutOfRange(buffer_view_idx as usize))?;
    let buffer_idx = buffer_view["buffer"]
        .as_u64()
        .ok_or_else(|| ArtifactIoError::Malformed("bufferView missing buffer".to_string()))?;
    let view_byte_offset = buffer_view["byteOffset"].as_u64().unwrap_or(0) as usize;

    let buffer = buffers
        .get(buffer_idx as usize)
        .ok_or(ArtifactIoError::IndexOutOfRange(buffer_idx as usize))?;
    let _buffer_byte_length = buffer["byteLength"]
        .as_u64()
        .ok_or_else(|| ArtifactIoError::Malformed("buffer missing byteLength".to_string()))?;

    // For GLB, buffer data is in the BIN chunk.
    let bin_data = bin_chunk.ok_or_else(|| {
        ArtifactIoError::Malformed("GLB missing BIN chunk for buffer data".to_string())
    })?;

    let mut result = Vec::with_capacity(count.saturating_mul(components_per_element));
    let element_size = match component_type {
        5120 => 1, // BYTE
        5121 => 1, // UNSIGNED_BYTE
        5122 => 2, // SHORT
        5123 => 2, // UNSIGNED_SHORT
        5125 => 4, // UNSIGNED_INT
        5126 => 4, // FLOAT
        _ => {
            return Err(ArtifactIoError::Malformed(format!(
                "unsupported componentType {component_type}"
            )));
        }
    };

    // stride is bounded (element_size <= 4, components_per_element <= 4).
    let stride = element_size * components_per_element;
    for i in 0..count {
        // checked arithmetic: a hostile accessor count must not overflow.
        let Some(base_offset) = view_byte_offset
            .checked_add(byte_offset)
            .and_then(|v| v.checked_add(i.checked_mul(stride)?))
        else {
            return Err(ArtifactIoError::UnexpectedEof);
        };
        if base_offset
            .checked_add(stride)
            .is_none_or(|end| end > bin_data.len())
        {
            return Err(ArtifactIoError::UnexpectedEof);
        }

        for j in 0..components_per_element {
            let offset = base_offset + j * element_size;
            let value = match component_type {
                5120 => {
                    let bytes = bin_data[offset..offset + 1].try_into().unwrap();
                    i8::from_le_bytes(bytes) as f64
                }
                5121 => {
                    let bytes = bin_data[offset..offset + 1].try_into().unwrap();
                    u8::from_le_bytes(bytes) as f64
                }
                5122 => {
                    let bytes = bin_data[offset..offset + 2].try_into().unwrap();
                    i16::from_le_bytes(bytes) as f64
                }
                5123 => {
                    let bytes = bin_data[offset..offset + 2].try_into().unwrap();
                    u16::from_le_bytes(bytes) as f64
                }
                5125 => {
                    let bytes = bin_data[offset..offset + 4].try_into().unwrap();
                    u32::from_le_bytes(bytes) as f64
                }
                5126 => {
                    let bytes = bin_data[offset..offset + 4].try_into().unwrap();
                    f32::from_le_bytes(bytes) as f64
                }
                _ => unreachable!(),
            };
            result.push(value);
        }
    }

    Ok(result)
}

/// Detect the mesh interchange format of `data`.
///
/// Rules: GLB when the file starts with the glTF binary magic; ASCII STL when
/// the file starts with `solid` and contains a `facet` line; binary STL when
/// the length matches the 84 + 50*n layout; otherwise OBJ when any line
/// starts with a `v ` or `f ` directive. Returns `None` when no rule matches.
pub fn detect_mesh_format(data: &[u8]) -> Option<MeshFormat> {
    // GLB magic: 0x46546C67 ("glTF" in little-endian).
    if data.len() >= 4 {
        let magic = u32::from_le_bytes(data[0..4].try_into().unwrap());
        if magic == 0x46546C67 {
            return Some(MeshFormat::Glb);
        }
    }
    let is_ascii_stl = data.starts_with(b"solid")
        && data
            .split(|b| *b == b'\n')
            .any(|line| line.starts_with(b"facet"));
    if is_ascii_stl {
        return Some(MeshFormat::Stl);
    }
    if data.len() >= 84 {
        let count = u32::from_le_bytes(data[80..84].try_into().ok()?) as usize;
        // checked_mul: arbitrary file bytes at offset 80 can decode to a huge
        // count; the multiplication must not overflow (debug builds panic).
        if count > 0
            && count
                .checked_mul(50)
                .is_some_and(|bytes| data.len() == 84 + bytes)
        {
            return Some(MeshFormat::Stl);
        }
    }
    let looks_obj = data
        .split(|b| *b == b'\n')
        .any(|line| line.starts_with(b"v ") || line.starts_with(b"f "));
    if looks_obj {
        return Some(MeshFormat::Obj);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_cloud() -> DensePointCloud {
        DensePointCloud {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 2.0, 3.0], [-4.5, 5.0, 6.25]],
            colors: vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            normals: vec![[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
            confidence: vec![1.0, 1.0, 1.0],
            coordinate_frame: "world".to_string(),
        }
    }

    fn sample_mesh() -> MeshGenerationResult {
        MeshGenerationResult {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            method: SurfaceReconstructionMethod::Poisson,
            quality: crate::reconstruction::MeshQualityMetrics {
                vertex_count: 3,
                triangle_count: 1,
                watertight: false,
                genus: 0,
                average_edge_length: 1.0,
                bounding_box: [0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
            },
        }
    }

    #[test]
    fn xyz_round_trip() {
        let cloud = sample_cloud();
        let mut text = String::new();
        for p in &cloud.positions {
            text.push_str(&format!("{} {} {}\n", p[0], p[1], p[2]));
        }
        let imported = parse_point_cloud(text.as_bytes(), PointCloudFormat::Xyz).unwrap();
        assert_eq!(imported.positions, cloud.positions);
        assert!(imported.colors.is_empty());
    }

    #[test]
    fn ply_ascii_round_trip() {
        let cloud = sample_cloud();
        let data = export_point_cloud_ply(&cloud);
        let imported = parse_point_cloud(&data, PointCloudFormat::Ply).unwrap();
        assert_eq!(imported.positions, cloud.positions);
        assert_eq!(imported.colors, cloud.colors);
        assert_eq!(imported.normals, cloud.normals);
    }

    #[test]
    fn ply_binary_little_endian_round_trip() {
        // Hand-built binary PLY: x y z as float32.
        let mut data = Vec::new();
        data.extend_from_slice(
            b"ply\nformat binary_little_endian 1.0\nelement vertex 2\nproperty float x\nproperty float y\nproperty float z\nend_header\n",
        );
        for p in [[1.5f32, -2.5, 3.0], [0.0, 0.0, 7.25]] {
            for c in p {
                data.extend_from_slice(&c.to_le_bytes());
            }
        }
        let imported = parse_point_cloud(&data, PointCloudFormat::Ply).unwrap();
        assert_eq!(imported.positions.len(), 2);
        assert!((imported.positions[0][0] - 1.5).abs() < 1e-6);
        assert!((imported.positions[1][2] - 7.25).abs() < 1e-6);
    }

    #[test]
    fn ply_rejects_truncated_body() {
        let data = b"ply\nformat ascii 1.0\nelement vertex 5\nproperty float x\nend_header\n1.0\n";
        assert!(parse_point_cloud(data, PointCloudFormat::Ply).is_err());
    }

    #[test]
    fn obj_parses_mixed_face_formats_and_triangulates() {
        let obj = b"# comment\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nvn 0 0 1\nf 1/1/1 2/2/1 3/3/1\nf 1/1 2/2 3/3 4/4\n";
        let mesh = parse_mesh(obj, MeshFormat::Obj).unwrap();
        // Triangle face -> 1 triangle; quad face fan-triangulates into 2.
        assert_eq!(mesh.triangles.len(), 3);
        assert_eq!(mesh.vertices.len(), 9);
        assert_eq!(mesh.normals.len(), 9);
        assert_eq!(mesh.uvs.len(), 9);
        // Negative relative indices resolve.
        let obj2 = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\n";
        let mesh2 = parse_mesh(obj2, MeshFormat::Obj).unwrap();
        assert_eq!(mesh2.triangles, vec![[0, 1, 2]]);
    }

    #[test]
    fn obj_rejects_out_of_range_index() {
        let obj = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 9\n";
        assert!(matches!(
            parse_mesh(obj, MeshFormat::Obj),
            Err(ArtifactIoError::IndexOutOfRange(_))
        ));
    }

    #[test]
    fn stl_binary_round_trip() {
        let mesh = sample_mesh();
        let data = export_mesh_stl(&mesh);
        let imported = parse_mesh(&data, MeshFormat::Stl).unwrap();
        assert_eq!(imported.triangles.len(), 1);
        assert_eq!(imported.vertices.len(), 3);
        assert!((imported.vertices[1][0] - 1.0).abs() < 1e-6);
        // Facet normal points +Z.
        assert!((imported.normals[0][2] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn stl_ascii_parse() {
        let stl = b"solid tri\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid tri\n";
        let imported = parse_mesh(stl, MeshFormat::Stl).unwrap();
        assert_eq!(imported.triangles.len(), 1);
        assert_eq!(imported.vertices[2], [0.0, 1.0, 0.0]);
    }

    #[test]
    fn obj_export_import_round_trip() {
        let mesh = sample_mesh();
        let obj = export_mesh_obj(&mesh);
        let imported = parse_mesh(obj.as_bytes(), MeshFormat::Obj).unwrap();
        assert_eq!(imported.triangles.len(), 1);
        assert_eq!(imported.vertices.len(), 3);
        assert!((imported.vertices[1][0] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn imported_mesh_computes_quality_metrics() {
        let mesh = sample_mesh();
        let obj = export_mesh_obj(&mesh);
        let imported = parse_mesh(obj.as_bytes(), MeshFormat::Obj).unwrap();
        let result = imported.to_mesh_result(SurfaceReconstructionMethod::Poisson);
        assert_eq!(result.quality.vertex_count, 3);
        assert_eq!(result.quality.triangle_count, 1);
        assert!(!result.quality.watertight);
        // Edges: 1, 1, sqrt(2) -> mean ~1.207.
        assert!(result.quality.average_edge_length > 1.0);
        assert_eq!(result.quality.bounding_box[3], 1.0);
    }

    #[test]
    fn imported_cloud_converts_to_dense() {
        let imported = parse_point_cloud(b"0 0 0\n1 1 1\n", PointCloudFormat::Xyz).unwrap();
        let dense = imported.to_dense("camera");
        assert_eq!(dense.positions.len(), 2);
        assert_eq!(dense.colors, vec![[0.8, 0.8, 0.8]; 2]);
        assert_eq!(dense.coordinate_frame, "camera");
    }

    /// Build a minimal GLB with one triangle: POSITION (float32 VEC3) and
    /// indices (uint16 SCALAR).
    fn build_test_glb() -> Vec<u8> {
        // Binary buffer: 9 float32 positions + 3 uint16 indices (padded to 4).
        let mut bin = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        bin.extend_from_slice(&[0u8; 2]); // Pad to 4-byte alignment.

        let json = serde_json::json!({
            "asset": {"version": "2.0"},
            "scenes": [{"nodes": [0]}],
            "scene": 0,
            "nodes": [{"mesh": 0}],
            "meshes": [{
                "primitives": [{
                    "attributes": {"POSITION": 0},
                    "indices": 1
                }]
            }],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}
            ],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 36},
                {"buffer": 0, "byteOffset": 36, "byteLength": 6}
            ],
            "buffers": [{"byteLength": bin.len()}]
        });
        let json_bytes = serde_json::to_vec(&json).unwrap();
        // Pad JSON chunk to 4-byte alignment with spaces.
        let mut json_padded = json_bytes;
        while !json_padded.len().is_multiple_of(4) {
            json_padded.push(b' ');
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }

        let mut glb = Vec::new();
        // Header: magic, version 2, total length.
        let total_length = 12 + 8 + json_padded.len() + 8 + bin.len();
        glb.extend_from_slice(&0x46546C67u32.to_le_bytes());
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_length as u32).to_le_bytes());
        // JSON chunk.
        glb.extend_from_slice(&(json_padded.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
        glb.extend_from_slice(&json_padded);
        // BIN chunk.
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);
        glb
    }

    #[test]
    fn glb_parses_triangle_with_indices() {
        let glb = build_test_glb();
        let mesh = parse_mesh(&glb, MeshFormat::Glb).unwrap();
        assert_eq!(mesh.format, MeshFormat::Glb);
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.triangles, vec![[0, 1, 2]]);
        assert!((mesh.vertices[1][0] - 1.0).abs() < 1e-6);
        assert!((mesh.vertices[2][1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn glb_detects_magic() {
        let glb = build_test_glb();
        assert_eq!(detect_mesh_format(&glb), Some(MeshFormat::Glb));
    }

    #[test]
    fn glb_export_round_trips_mesh_parts() {
        let vertices = vec![
            [0.0f64, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        let normals = vec![[0.0f32, 0.0, 1.0]; 4];
        let uvs = vec![[0.0f32, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        let triangles = vec![[0, 1, 2], [1, 3, 2]];
        let glb = export_glb_parts(&vertices, &normals, &uvs, &triangles);
        assert_eq!(detect_mesh_format(&glb), Some(MeshFormat::Glb));
        let mesh = parse_mesh(&glb, MeshFormat::Glb).unwrap();
        assert_eq!(mesh.vertices.len(), 4);
        assert_eq!(mesh.triangles, triangles);
        assert_eq!(mesh.normals.len(), 4);
        assert!((mesh.normals[0][2] - 1.0).abs() < 1e-6);
        assert_eq!(mesh.uvs.len(), 4);
        assert!((mesh.uvs[3][0] - 1.0).abs() < 1e-6);
        // Positions survive the f64 -> f32 -> f64 round trip.
        assert!((mesh.vertices[3][0] - 1.0).abs() < 1e-6);
        assert!((mesh.vertices[3][1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn glb_export_round_trips_without_optional_attributes() {
        let vertices = vec![[0.5f64, -0.25, 1.5], [2.0, 0.0, 0.0], [0.0, 3.0, 0.0]];
        let glb = export_glb_parts(&vertices, &[], &[], &[[0, 1, 2]]);
        let mesh = parse_mesh(&glb, MeshFormat::Glb).unwrap();
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.triangles, vec![[0, 1, 2]]);
        assert!(mesh.normals.is_empty());
        assert!(mesh.uvs.is_empty());
        assert!((mesh.vertices[0][0] - 0.5).abs() < 1e-6);
        assert!((mesh.vertices[0][1] + 0.25).abs() < 1e-6);
    }

    #[test]
    fn glb_export_empty_mesh_is_valid_glb() {
        let glb = export_glb_parts(&[], &[], &[], &[]);
        assert_eq!(detect_mesh_format(&glb), Some(MeshFormat::Glb));
        // Declared total length matches the actual file length.
        let declared = u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize;
        assert_eq!(declared, glb.len());
        // Parses back as an empty mesh without error.
        let mesh = parse_mesh(&glb, MeshFormat::Glb).unwrap();
        assert!(mesh.vertices.is_empty());
        assert!(mesh.triangles.is_empty());
    }

    #[test]
    fn detect_mesh_format_does_not_overflow_on_ascii_ply() {
        // Regression: an ASCII PLY whose bytes at offset 80..84 decode to a
        // huge u32 must not panic on `count * 50` in debug builds.
        let mut ply = b"ply\nformat ascii 1.0\nelement vertex 25\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nend_header\n".to_vec();
        // Pad so the file is >= 84 bytes and offset 80..84 holds large bytes.
        while ply.len() < 84 {
            ply.push(b'x');
        }
        ply[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
        // Must not panic; result is irrelevant (None or Obj is fine).
        let _ = detect_mesh_format(&ply);
    }

    #[test]
    fn parse_stl_does_not_overflow_on_huge_count() {
        // Regression: a binary-STL-shaped header with a huge triangle count
        // must return an error, not panic on `count * 50`.
        let mut data = vec![0u8; 84];
        data[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            parse_mesh(&data, MeshFormat::Stl),
            Err(ArtifactIoError::Malformed(_)) | Err(ArtifactIoError::UnexpectedEof)
        ));
    }

    #[test]
    fn glb_rejects_bad_magic() {
        let mut glb = build_test_glb();
        glb[0] = 0;
        assert!(matches!(
            parse_mesh(&glb, MeshFormat::Glb),
            Err(ArtifactIoError::Malformed(_))
        ));
    }

    #[test]
    fn glb_rejects_truncated_file() {
        let glb = build_test_glb();
        assert!(matches!(
            parse_mesh(&glb[..20], MeshFormat::Glb),
            Err(ArtifactIoError::Malformed(_)) | Err(ArtifactIoError::UnexpectedEof)
        ));
    }

    const PCD_ASCII: &str = "# .PCD v0.7 - Point Cloud Data file format\n\
VERSION 0.7\n\
FIELDS x y z rgb\n\
SIZE 4 4 4 4\n\
TYPE F F F U\n\
COUNT 1 1 1 1\n\
WIDTH 3\n\
HEIGHT 1\n\
VIEWPOINT 0 0 0 1 0 0 0\n\
POINTS 3\n\
DATA ascii\n\
1.0 2.0 3.0 16711680\n\
4.0 5.0 6.0 65280\n\
7.0 8.0 9.0 255\n";

    #[test]
    fn pcd_ascii_round_trip() {
        let imported = parse_point_cloud(PCD_ASCII.as_bytes(), PointCloudFormat::Pcd).unwrap();
        assert_eq!(
            imported.positions,
            vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]
        );
        assert_eq!(
            imported.colors,
            vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        );
        assert!(imported.normals.is_empty());
    }

    #[test]
    fn pcd_binary_round_trip() {
        // FIELDS x y z rgb, all SIZE 4: three float32 + one uint32 per point.
        let mut data = Vec::new();
        data.extend_from_slice(
            b"# .PCD v0.7\nVERSION 0.7\nFIELDS x y z rgb\nSIZE 4 4 4 4\n\
TYPE F F F U\nCOUNT 1 1 1 1\nWIDTH 2\nHEIGHT 1\nPOINTS 2\nDATA binary\n",
        );
        for (x, y, z, rgb) in [
            (1.5f32, -2.5f32, 3.0f32, 0xFF0000u32),
            (0.0f32, 0.0f32, 7.25f32, 0x00FF00u32),
        ] {
            data.extend_from_slice(&x.to_le_bytes());
            data.extend_from_slice(&y.to_le_bytes());
            data.extend_from_slice(&z.to_le_bytes());
            data.extend_from_slice(&rgb.to_le_bytes());
        }
        let imported = parse_point_cloud(&data, PointCloudFormat::Pcd).unwrap();
        assert_eq!(imported.positions, vec![[1.5, -2.5, 3.0], [0.0, 0.0, 7.25]]);
        assert_eq!(imported.colors, vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    }

    #[test]
    fn pcd_export_round_trip() {
        let cloud = sample_cloud();
        let data = export_point_cloud_pcd(&cloud);
        let imported = parse_point_cloud(&data, PointCloudFormat::Pcd).unwrap();
        assert_eq!(imported.positions, cloud.positions);
        // Colors round-trip through 8-bit packed rgb.
        for (imported_color, original) in imported.colors.iter().zip(&cloud.colors) {
            for axis in 0..3 {
                assert!((imported_color[axis] - original[axis]).abs() < 1.0 / 255.0);
            }
        }
        // Normals round-trip through float32.
        for (imported_normal, original) in imported.normals.iter().zip(&cloud.normals) {
            for axis in 0..3 {
                assert!((imported_normal[axis] - original[axis]).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn pcd_parses_normals() {
        let data = b"VERSION 0.7\nFIELDS x y z normal_x normal_y normal_z\n\
SIZE 4 4 4 4 4 4\nTYPE F F F F F F\nCOUNT 1 1 1 1 1 1\n\
WIDTH 1\nHEIGHT 1\nPOINTS 1\nDATA ascii\n1.0 2.0 3.0 0.0 0.0 1.0\n";
        let imported = parse_point_cloud(data, PointCloudFormat::Pcd).unwrap();
        assert_eq!(imported.normals, vec![[0.0, 0.0, 1.0]]);
    }

    #[test]
    fn pcd_organized_cloud_is_flat() {
        let data = b"VERSION 0.7\nFIELDS x y z\nSIZE 4 4 4\nTYPE F F F\n\
COUNT 1 1 1\nWIDTH 2\nHEIGHT 2\nPOINTS 4\nDATA ascii\n\
0.0 0.0 0.0\n1.0 0.0 0.0\n0.0 1.0 0.0\n1.0 1.0 0.0\n";
        let imported = parse_point_cloud(data, PointCloudFormat::Pcd).unwrap();
        assert_eq!(imported.positions.len(), 4);
        assert_eq!(imported.positions[3], [1.0, 1.0, 0.0]);
    }

    #[test]
    fn pcd_rejects_binary_compressed() {
        let data = b"VERSION 0.7\nFIELDS x y z\nSIZE 4 4 4\nTYPE F F F\n\
COUNT 1 1 1\nWIDTH 1\nHEIGHT 1\nPOINTS 1\nDATA binary_compressed\n";
        assert!(matches!(
            parse_point_cloud(data, PointCloudFormat::Pcd),
            Err(ArtifactIoError::UnsupportedFormat(_))
        ));
    }

    #[test]
    fn pcd_rejects_truncated_binary() {
        let mut data = Vec::new();
        data.extend_from_slice(
            b"VERSION 0.7\nFIELDS x y z\nSIZE 4 4 4\nTYPE F F F\nCOUNT 1 1 1\n\
WIDTH 2\nHEIGHT 1\nPOINTS 2\nDATA binary\n",
        );
        data.extend_from_slice(&[0u8; 8]); // Only one full record.
        assert!(matches!(
            parse_point_cloud(&data, PointCloudFormat::Pcd),
            Err(ArtifactIoError::UnexpectedEof)
        ));
    }

    #[test]
    fn mtl_parses_materials() {
        let data = b"# library\nnewmtl red\nKa 0.1 0.0 0.0\nKd 1.0 0.0 0.0\nKs 0.5 0.5 0.5\nNs 96.5\nd 0.75\nmap_Kd textures/red diffuse.png\nnewmtl glass\nTr 0.25\nKe 0.0 0.1 0.2\n";
        let materials = parse_mtl(data).unwrap();
        assert_eq!(materials.len(), 2);
        assert_eq!(materials[0].name, "red");
        assert_eq!(materials[0].ambient, Some([0.1, 0.0, 0.0]));
        assert_eq!(materials[0].diffuse, Some([1.0, 0.0, 0.0]));
        assert_eq!(materials[0].specular, Some([0.5, 0.5, 0.5]));
        assert_eq!(materials[0].specular_exponent, Some(96.5));
        assert_eq!(materials[0].opacity, Some(0.75));
        assert_eq!(
            materials[0].diffuse_map.as_deref(),
            Some("textures/red diffuse.png")
        );
        assert_eq!(materials[1].name, "glass");
        // Tr 0.25 → opacity 0.75.
        assert_eq!(materials[1].opacity, Some(0.75));
        assert_eq!(materials[1].emissive, Some([0.0, 0.1, 0.2]));
    }

    #[test]
    fn mtl_rejects_bad_color() {
        let data = b"newmtl bad\nKd 1.0 nope 0.0\n";
        assert!(matches!(
            parse_mtl(data),
            Err(ArtifactIoError::Malformed(_))
        ));
    }

    #[test]
    fn mtl_rejects_property_before_newmtl() {
        let data = b"Kd 1.0 0.0 0.0\n";
        assert!(matches!(
            parse_mtl(data),
            Err(ArtifactIoError::Malformed(_))
        ));
    }

    #[test]
    fn obj_tracks_usemtl_materials() {
        let data = b"mtllib scene.mtl\no cube\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\n\
usemtl red\nf 1 2 3\nusemtl blue\nf 2 4 3\nf 1 3 4\n";
        let mesh = parse_mesh(data, MeshFormat::Obj).unwrap();
        assert_eq!(mesh.triangles.len(), 3);
        assert_eq!(
            mesh.face_materials,
            vec![
                Some("red".to_string()),
                Some("blue".to_string()),
                Some("blue".to_string())
            ]
        );
    }

    #[test]
    fn obj_without_usemtl_has_no_materials() {
        let data = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
        let mesh = parse_mesh(data, MeshFormat::Obj).unwrap();
        assert_eq!(mesh.face_materials, vec![None]);
    }

    #[test]
    fn resolve_face_materials_orders_and_colors() {
        let face_materials = vec![
            Some("red".to_string()),
            None,
            Some("blue".to_string()),
            Some("red".to_string()),
            Some("unknown".to_string()),
        ];
        let library = vec![
            MtlMaterial {
                name: "red".to_string(),
                ambient: None,
                diffuse: Some([1.0, 0.0, 0.0]),
                specular: None,
                emissive: None,
                opacity: Some(0.5),
                specular_exponent: None,
                diffuse_map: None,
            },
            MtlMaterial {
                name: "blue".to_string(),
                ambient: None,
                diffuse: Some([0.0, 0.0, 1.0]),
                specular: None,
                emissive: None,
                opacity: None,
                specular_exponent: None,
                diffuse_map: None,
            },
        ];
        let (indices, materials) = resolve_face_materials(&face_materials, &library);
        assert_eq!(indices, vec![1, 0, 2, 1, 3]);
        assert_eq!(materials.len(), 4);
        assert_eq!(materials[0].name, "<default>");
        assert_eq!(materials[0].color, DEFAULT_MATERIAL_COLOR);
        assert_eq!(materials[1].name, "red");
        assert_eq!(materials[1].color, [1.0, 0.0, 0.0]);
        assert_eq!(materials[1].opacity, 0.5);
        assert_eq!(materials[2].name, "blue");
        assert_eq!(materials[2].opacity, 1.0);
        assert_eq!(materials[3].name, "unknown");
        // Fallback color is deterministic and distinct from the default.
        let (_, materials_again) = resolve_face_materials(&face_materials, &library);
        assert_eq!(materials[3].color, materials_again[3].color);
        assert_ne!(materials[3].color, DEFAULT_MATERIAL_COLOR);
    }

    #[test]
    fn resolve_face_materials_all_none_uses_default_only() {
        let face_materials = vec![None, None];
        let (indices, materials) = resolve_face_materials(&face_materials, &[]);
        assert_eq!(indices, vec![0, 0]);
        assert_eq!(materials.len(), 1);
        assert_eq!(materials[0].name, "<default>");
    }

    #[test]
    fn pcd_rejects_missing_xyz() {
        let data = b"VERSION 0.7\nFIELDS a b c\nSIZE 4 4 4\nTYPE F F F\n\
COUNT 1 1 1\nWIDTH 1\nHEIGHT 1\nPOINTS 1\nDATA ascii\n1.0 2.0 3.0\n";
        assert!(matches!(
            parse_point_cloud(data, PointCloudFormat::Pcd),
            Err(ArtifactIoError::Malformed(_))
        ));
    }
}
