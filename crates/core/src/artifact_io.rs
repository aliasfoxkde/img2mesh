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
}

/// Mesh interchange formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshFormat {
    Obj,
    Stl,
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
/// other; `triangles` indexes into them.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedMesh {
    pub vertices: Vec<[f64; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
    pub format: MeshFormat,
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
    }
}

/// Parse a mesh from an interchange file.
pub fn parse_mesh(data: &[u8], format: MeshFormat) -> Result<ImportedMesh, ArtifactIoError> {
    match format {
        MeshFormat::Obj => parse_obj(data),
        MeshFormat::Stl => parse_stl(data),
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
    if body.len() < stride * count {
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
                }
            }
            _ => {} // ignore other directives (o, g, s, usemtl, …)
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
        format: MeshFormat::Obj,
    })
}

fn parse_stl(data: &[u8]) -> Result<ImportedMesh, ArtifactIoError> {
    // Binary STL: 80-byte header, uint32 triangle count, 50 bytes per triangle.
    if data.len() >= 84 {
        let count = u32::from_le_bytes(data[80..84].try_into().unwrap()) as usize;
        if data.len() == 84 + count * 50 {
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

/// Detect the mesh interchange format of `data`.
///
/// Rules: ASCII STL when the file starts with `solid` and contains a `facet`
/// line; binary STL when the length matches the 84 + 50*n layout; otherwise
/// OBJ when any line starts with a `v ` or `f ` directive. Returns `None`
/// when no rule matches.
pub fn detect_mesh_format(data: &[u8]) -> Option<MeshFormat> {
    let is_ascii_stl = data.starts_with(b"solid")
        && data
            .split(|b| *b == b'\n')
            .any(|line| line.starts_with(b"facet"));
    if is_ascii_stl {
        return Some(MeshFormat::Stl);
    }
    if data.len() >= 84 {
        let count = u32::from_le_bytes(data[80..84].try_into().ok()?) as usize;
        if data.len() == 84 + count * 50 && count > 0 {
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
}
