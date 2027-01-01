//! ASPRS LAS point-cloud import with geospatial validation.
//!
//! Supports uncompressed LAS versions 1.0–1.4 (point data record formats
//! 0–10). LAZ (compressed) remains planned and requires a decompression
//! dependency. Coordinates are decoded as `stored × scale + offset` per the
//! LAS specification; classification, return numbers, intensity, RGB colour
//! and GPS time are preserved when present.
//!
//! Reference: ASPRS LAS Specification 1.4 R13 / 1.5 R0 (little-endian).

/// Errors produced by LAS import.
#[derive(Debug, thiserror::Error)]
pub enum LasError {
    /// The file does not start with the `LASF` signature.
    #[error("not a LAS file: missing LASF signature")]
    NotLas,
    /// The file is too short to contain a header.
    #[error("LAS file too short for header: {0} bytes")]
    TruncatedHeader(usize),
    /// The header declares an unsupported version.
    #[error("unsupported LAS version {major}.{minor}")]
    UnsupportedVersion { major: u8, minor: u8 },
    /// The point data record format is not supported.
    #[error("unsupported point data record format {0}")]
    UnsupportedPointFormat(u8),
    /// The file is truncated before the declared point count.
    #[error("LAS file truncated: expected {expected} point bytes, found {found}")]
    TruncatedPoints { expected: usize, found: usize },
    /// A scale factor is zero or negative (coordinates would be unusable).
    #[error("invalid LAS scale factor for axis {axis}: {value}")]
    InvalidScale { axis: char, value: f64 },
    /// The declared point count disagrees with the file size.
    #[error(
        "LAS point count {declared} disagrees with file size ({size} bytes at {record_len} bytes/point)"
    )]
    PointCountMismatch {
        declared: u64,
        size: usize,
        record_len: usize,
    },
    /// Geospatial validation failed.
    #[error("geospatial validation failed: {0}")]
    Geospatial(String),
}

/// Parsed LAS public header block.
#[derive(Debug, Clone, PartialEq)]
pub struct LasHeader {
    /// Version major (1).
    pub version_major: u8,
    /// Version minor (0–5).
    pub version_minor: u8,
    /// System identifier (hardware or operation, 32 bytes, NUL-padded).
    pub system_identifier: String,
    /// Generating software (32 bytes, NUL-padded).
    pub generating_software: String,
    /// File creation day of year (1–366).
    pub creation_day: u16,
    /// File creation year (four digits).
    pub creation_year: u16,
    /// Header size in bytes (227 for 1.0–1.2, 235 for 1.3, 375 for 1.4).
    pub header_size: u16,
    /// Byte offset from file start to the first point record.
    pub offset_to_point_data: u32,
    /// Number of variable length records between header and points.
    pub number_of_vlrs: u32,
    /// Point data record format (0–10).
    pub point_data_record_format: u8,
    /// Bytes per point record (may include extra bytes).
    pub point_data_record_length: u16,
    /// Legacy 32-bit point count (LAS 1.0–1.3; 0 in 1.4 unless legacy-compatible).
    pub legacy_point_count: u32,
    /// 64-bit point count (LAS 1.4+; always filled).
    pub point_count: u64,
    /// X scale factor.
    pub scale_x: f64,
    /// Y scale factor.
    pub scale_y: f64,
    /// Z scale factor.
    pub scale_z: f64,
    /// X offset (added after scaling).
    pub offset_x: f64,
    /// Y offset.
    pub offset_y: f64,
    /// Z offset.
    pub offset_z: f64,
    /// Maximum X coordinate (real units).
    pub max_x: f64,
    /// Minimum X coordinate.
    pub min_x: f64,
    /// Maximum Y coordinate.
    pub max_y: f64,
    /// Minimum Y coordinate.
    pub min_y: f64,
    /// Maximum Z coordinate.
    pub max_z: f64,
    /// Minimum Z coordinate.
    pub min_z: f64,
    /// Global encoding bit field (GPS time type, waveform flags, WKT flag).
    pub global_encoding: u16,
    /// Whether the coordinate system is given as OGC WKT (global encoding bit 4).
    pub has_wkt: bool,
}

impl LasHeader {
    /// Parse the public header block from `data`.
    ///
    /// The header size is read from the header itself (byte 94) rather than
    /// assumed from the version, per the specification.
    pub fn parse(data: &[u8]) -> Result<Self, LasError> {
        if data.len() < 4 || &data[0..4] != b"LASF" {
            return Err(LasError::NotLas);
        }
        if data.len() < 100 {
            return Err(LasError::TruncatedHeader(data.len()));
        }
        let version_major = data[24];
        let version_minor = data[25];
        if version_major != 1 || version_minor > 5 {
            return Err(LasError::UnsupportedVersion {
                major: version_major,
                minor: version_minor,
            });
        }
        let header_size = u16::from_le_bytes([data[94], data[95]]) as usize;
        if data.len() < header_size {
            return Err(LasError::TruncatedHeader(data.len()));
        }
        let system_identifier = read_text_field(&data[26..58]);
        let generating_software = read_text_field(&data[58..90]);
        let offset_to_point_data = u32::from_le_bytes([data[96], data[97], data[98], data[99]]);
        let number_of_vlrs = u32::from_le_bytes([data[100], data[101], data[102], data[103]]);
        let point_data_record_format = data[104];
        let point_data_record_length = u16::from_le_bytes([data[105], data[106]]);
        let legacy_point_count = u32::from_le_bytes([data[107], data[108], data[109], data[110]]);
        let scale_x = f64::from_le_bytes(data[131..139].try_into().unwrap());
        let scale_y = f64::from_le_bytes(data[139..147].try_into().unwrap());
        let scale_z = f64::from_le_bytes(data[147..155].try_into().unwrap());
        let offset_x = f64::from_le_bytes(data[155..163].try_into().unwrap());
        let offset_y = f64::from_le_bytes(data[163..171].try_into().unwrap());
        let offset_z = f64::from_le_bytes(data[171..179].try_into().unwrap());
        let max_x = f64::from_le_bytes(data[179..187].try_into().unwrap());
        let min_x = f64::from_le_bytes(data[187..195].try_into().unwrap());
        let max_y = f64::from_le_bytes(data[195..203].try_into().unwrap());
        let min_y = f64::from_le_bytes(data[203..211].try_into().unwrap());
        let max_z = f64::from_le_bytes(data[211..219].try_into().unwrap());
        let min_z = f64::from_le_bytes(data[219..227].try_into().unwrap());
        let global_encoding = u16::from_le_bytes([data[6], data[7]]);
        // 64-bit point count exists only in LAS 1.4+ (header >= 247+8 bytes).
        let point_count = if header_size >= 255 {
            u64::from_le_bytes(data[247..255].try_into().unwrap())
        } else {
            legacy_point_count as u64
        };
        Ok(Self {
            version_major,
            version_minor,
            system_identifier,
            generating_software,
            creation_day: u16::from_le_bytes([data[90], data[91]]),
            creation_year: u16::from_le_bytes([data[92], data[93]]),
            header_size: header_size as u16,
            offset_to_point_data,
            number_of_vlrs,
            point_data_record_format,
            point_data_record_length,
            legacy_point_count,
            point_count,
            scale_x,
            scale_y,
            scale_z,
            offset_x,
            offset_y,
            offset_z,
            max_x,
            min_x,
            max_y,
            min_y,
            max_z,
            min_z,
            global_encoding,
            has_wkt: global_encoding & (1 << 4) != 0,
        })
    }
}

/// Read a NUL-padded ASCII text field, trimming trailing NULs and whitespace.
fn read_text_field(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

/// A single decoded LAS point.
#[derive(Debug, Clone, PartialEq)]
pub struct LasPoint {
    /// Decoded position in real coordinates (`stored × scale + offset`).
    pub position: [f64; 3],
    /// Return strength scaled to 16 bits; 0 when not recorded.
    pub intensity: u16,
    /// ASPRS classification code (0–31 for formats 0–5, 0–255 for 6–10).
    pub classification: u8,
    /// Which return of its pulse this point is (1-based).
    pub return_number: u8,
    /// How many returns the pulse had.
    pub number_of_returns: u8,
    /// Scan angle in degrees (format 6–10: stored int16 × 0.006).
    pub scan_angle: f64,
    /// Point source ID (file the point came from); 0 when unassigned.
    pub point_source_id: u16,
    /// RGB colour scaled to 16 bits; `None` when the format carries no colour.
    pub color: Option<[u16; 3]>,
    /// GPS time in the file's encoding; `None` when the format carries none.
    pub gps_time: Option<f64>,
    /// True when the withheld flag is set (leave out of processing).
    pub withheld: bool,
}

/// A decoded LAS point cloud with header metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct LasCloud {
    /// Parsed public header block.
    pub header: LasHeader,
    /// Decoded points in file order.
    pub points: Vec<LasPoint>,
    /// OGC WKT coordinate system text, when the WKT global-encoding bit is set
    /// and a WKT VLR is present.
    pub crs_wkt: Option<String>,
}

/// Minimum point record size per format (bytes beyond this are extra bytes).
fn format_min_size(format: u8) -> Option<usize> {
    match format {
        0 => Some(20),
        1 => Some(28),
        2 => Some(26),
        3 => Some(34),
        4 => Some(57),
        5 => Some(63),
        6 => Some(30),
        7 => Some(36),
        8 => Some(38),
        9 => Some(59),
        10 => Some(67),
        _ => None,
    }
}

/// Parse an uncompressed LAS file into a [`LasCloud`].
///
/// Variable length records between the header and the first point are skipped
/// (their reserved uint16 and record length are read, payload ignored). A WKT
/// VLR (record ID 2112 in LAS 1.4) is captured as [`LasCloud::crs_wkt`].
pub fn parse_las(data: &[u8]) -> Result<LasCloud, LasError> {
    let header = LasHeader::parse(data)?;
    let mut cursor = header.header_size as usize;
    let mut crs_wkt = None;

    // Skip variable length records.
    for _ in 0..header.number_of_vlrs {
        if cursor + 4 > data.len() {
            return Err(LasError::TruncatedHeader(data.len()));
        }
        // LAS 1.0 uses a 0xAABB signature; later versions use a reserved uint16.
        // Both are 2 bytes followed by a 2-byte record length.
        let record_length = u16::from_le_bytes([data[cursor + 2], data[cursor + 3]]) as usize;
        // LAS 1.4 WKT VLR: reserved(2) + length(2) + record id(4) + ...
        // Record ID 2112 = "LASF_Projection" WKT. We read the record ID when
        // the record is long enough and capture the WKT payload.
        if header.version_minor >= 4 && record_length >= 44 + 2 {
            let record_id = u32::from_le_bytes([
                data[cursor + 4],
                data[cursor + 5],
                data[cursor + 6],
                data[cursor + 7],
            ]);
            if record_id == 2112 {
                // WKT VLR: reserved(2)+length(2)+id(4)+name(32)+description(256... )
                // Simplified: capture the WKT text from the payload when present.
                // The full VLR layout is complex; we capture a best-effort WKT.
                let payload_start = cursor + 4 + 4 + 32; // after id and record name
                if payload_start + 4 <= data.len() {
                    let wkt_len = u32::from_le_bytes([
                        data[payload_start],
                        data[payload_start + 1],
                        data[payload_start + 2],
                        data[payload_start + 3],
                    ]) as usize;
                    if wkt_len > 0 && payload_start + 4 + wkt_len <= data.len() {
                        crs_wkt = Some(
                            String::from_utf8_lossy(
                                &data[payload_start + 4..payload_start + 4 + wkt_len],
                            )
                            .trim()
                            .to_string(),
                        );
                    }
                }
            }
        }
        cursor += 4 + record_length;
    }

    // LAS 1.0 has a 0xCCDD point data start signature between VLRs and points.
    if header.version_minor == 0
        && cursor + 2 <= data.len()
        && u16::from_le_bytes([data[cursor], data[cursor + 1]]) == 0xCCDD
    {
        cursor += 2;
    }

    let record_len = header.point_data_record_length as usize;
    let min_size = format_min_size(header.point_data_record_format).ok_or(
        LasError::UnsupportedPointFormat(header.point_data_record_format),
    )?;
    if record_len < min_size {
        return Err(LasError::UnsupportedPointFormat(
            header.point_data_record_format,
        ));
    }

    let available = data.len().saturating_sub(cursor);
    let declared = header.point_count as usize;
    let count = if declared * record_len <= available {
        declared
    } else {
        available / record_len
    };
    if declared > 0 && count < declared {
        return Err(LasError::PointCountMismatch {
            declared: header.point_count,
            size: available,
            record_len,
        });
    }

    let mut points = Vec::with_capacity(count);
    for i in 0..count {
        let start = cursor + i * record_len;
        let rec = &data[start..start + record_len];
        points.push(parse_point_record(rec, &header)?);
    }

    Ok(LasCloud {
        header,
        points,
        crs_wkt,
    })
}

/// Parse one point record according to the header's format.
fn parse_point_record(rec: &[u8], header: &LasHeader) -> Result<LasPoint, LasError> {
    let sx = i32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]);
    let sy = i32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]);
    let sz = i32::from_le_bytes([rec[8], rec[9], rec[10], rec[11]]);
    let position = [
        sx as f64 * header.scale_x + header.offset_x,
        sy as f64 * header.scale_y + header.offset_y,
        sz as f64 * header.scale_z + header.offset_z,
    ];
    let intensity = u16::from_le_bytes([rec[12], rec[13]]);

    let (
        return_number,
        number_of_returns,
        classification,
        withheld,
        scan_angle,
        point_source_id,
        color,
        gps_time,
    ) = match header.point_data_record_format {
        0..=5 => {
            // Legacy formats 0–5.
            let byte14 = rec[14];
            let byte15 = rec[15];
            let ret = byte14 & 0x07; // bits 0–2
            let norets = (byte14 >> 3) & 0x07; // bits 3–5
            let class = byte15 & 0x1F; // bits 0–4
            let withheld = byte15 & 0x80 != 0; // bit 7
            let scan_rank = rec[16] as i8 as f64; // whole degrees
            let psid = u16::from_le_bytes([rec[18], rec[19]]);
            let color = if matches!(header.point_data_record_format, 2 | 3 | 5) {
                let off = if header.point_data_record_format == 2 {
                    20
                } else {
                    28
                };
                Some([
                    u16::from_le_bytes([rec[off], rec[off + 1]]),
                    u16::from_le_bytes([rec[off + 2], rec[off + 3]]),
                    u16::from_le_bytes([rec[off + 4], rec[off + 5]]),
                ])
            } else {
                None
            };
            let gps_time = if matches!(header.point_data_record_format, 1 | 3 | 4 | 5) {
                // GPS time is at offset 20 for all legacy formats that carry it.
                Some(f64::from_le_bytes(rec[20..28].try_into().unwrap()))
            } else {
                None
            };
            (
                ret, norets, class, withheld, scan_rank, psid, color, gps_time,
            )
        }
        6..=10 => {
            // New formats 6–10.
            let byte14 = rec[14];
            let byte15 = rec[15];
            let ret = byte14 & 0x0F; // bits 0–3
            let norets = (byte14 >> 4) & 0x0F; // bits 4–7
            let class = rec[16]; // full byte
            let withheld = byte15 & 0x04 != 0; // bit 2
            let scan_angle = i16::from_le_bytes([rec[18], rec[19]]) as f64 * 0.006;
            let psid = u16::from_le_bytes([rec[20], rec[21]]);
            let color = if matches!(header.point_data_record_format, 7 | 8 | 10) {
                // RGB is at offset 30 for all new formats that carry it.
                Some([
                    u16::from_le_bytes([rec[30], rec[31]]),
                    u16::from_le_bytes([rec[32], rec[33]]),
                    u16::from_le_bytes([rec[34], rec[35]]),
                ])
            } else {
                None
            };
            let gps_time = Some(f64::from_le_bytes(rec[22..30].try_into().unwrap()));
            (
                ret, norets, class, withheld, scan_angle, psid, color, gps_time,
            )
        }
        _ => {
            return Err(LasError::UnsupportedPointFormat(
                header.point_data_record_format,
            ));
        }
    };

    Ok(LasPoint {
        position,
        intensity,
        classification,
        return_number,
        number_of_returns,
        scan_angle,
        point_source_id,
        color,
        gps_time,
        withheld,
    })
}

/// Geospatial validation result for a LAS cloud.
#[derive(Debug, Clone, PartialEq)]
pub struct LasValidation {
    /// Whether the cloud passed all checks.
    pub valid: bool,
    /// Human-readable issues found (empty when valid).
    pub issues: Vec<String>,
    /// Number of points with non-finite coordinates.
    pub non_finite_points: usize,
    /// Number of withheld points.
    pub withheld_points: usize,
    /// Bounding box [min_x, min_y, min_z, max_x, max_y, max_z] of valid points.
    pub bounding_box: Option<[f64; 6]>,
}

/// Validate a LAS cloud for geospatial usability.
///
/// Checks: scale factors positive and finite, coordinates finite, bounding
/// box consistent with header extents, classification codes in range for the
/// point format, and reports withheld points.
pub fn validate_las(cloud: &LasCloud) -> LasValidation {
    let mut issues = Vec::new();
    let h = &cloud.header;

    // Scale factors must be positive and finite.
    for (axis, scale) in [('x', h.scale_x), ('y', h.scale_y), ('z', h.scale_z)] {
        if !scale.is_finite() || scale <= 0.0 {
            issues.push(format!("scale factor for {axis} is invalid: {scale}"));
        }
    }
    if !h.offset_x.is_finite() || !h.offset_y.is_finite() || !h.offset_z.is_finite() {
        issues.push("coordinate offsets are not finite".to_string());
    }

    // Check points.
    let mut non_finite = 0usize;
    let mut withheld = 0usize;
    let mut min = [f64::MAX; 3];
    let mut max = [f64::MIN; 3];
    let mut has_valid = false;
    let max_class = if h.point_data_record_format >= 6 {
        255
    } else {
        31
    };

    for p in &cloud.points {
        if p.withheld {
            withheld += 1;
        }
        if !p.position.iter().all(|v| v.is_finite()) {
            non_finite += 1;
            continue;
        }
        if p.classification as u16 > max_class {
            issues.push(format!(
                "classification {} exceeds format maximum {}",
                p.classification, max_class
            ));
        }
        has_valid = true;
        for i in 0..3 {
            min[i] = min[i].min(p.position[i]);
            max[i] = max[i].max(p.position[i]);
        }
    }

    if non_finite > 0 {
        issues.push(format!("{non_finite} points have non-finite coordinates"));
    }

    // Bounding box consistency with header extents (tolerance for float rounding).
    if has_valid {
        let tol = 1e-6;
        if (min[0] - h.min_x).abs() > tol || (max[0] - h.max_x).abs() > tol {
            issues.push(format!(
                "X extent mismatch: points [{}, {}] vs header [{}, {}]",
                min[0], max[0], h.min_x, h.max_x
            ));
        }
        if (min[1] - h.min_y).abs() > tol || (max[1] - h.max_y).abs() > tol {
            issues.push(format!(
                "Y extent mismatch: points [{}, {}] vs header [{}, {}]",
                min[1], max[1], h.min_y, h.max_y
            ));
        }
        if (min[2] - h.min_z).abs() > tol || (max[2] - h.max_z).abs() > tol {
            issues.push(format!(
                "Z extent mismatch: points [{}, {}] vs header [{}, {}]",
                min[2], max[2], h.min_z, h.max_z
            ));
        }
    }

    let bounding_box = if has_valid {
        Some([min[0], min[1], min[2], max[0], max[1], max[2]])
    } else {
        None
    };

    LasValidation {
        valid: issues.is_empty(),
        issues,
        non_finite_points: non_finite,
        withheld_points: withheld,
        bounding_box,
    }
}

impl LasCloud {
    /// Convert to a [`DensePointCloud`] for the reconstruction/viewer pipeline.
    ///
    /// Withheld points are excluded. RGB colours (16-bit) are normalised to
    /// 0.0–1.0 when present. The coordinate frame is set from the CRS WKT
    /// when available, otherwise "LAS".
    pub fn to_dense_point_cloud(&self) -> crate::reconstruction::DensePointCloud {
        let frame = self
            .crs_wkt
            .as_deref()
            .map(|wkt| format!("WKT: {wkt}"))
            .unwrap_or_else(|| "LAS".to_string());
        let mut positions = Vec::new();
        let mut colors = Vec::new();
        for p in &self.points {
            if p.withheld || !p.position.iter().all(|v| v.is_finite()) {
                continue;
            }
            positions.push(p.position);
            if let Some([r, g, b]) = p.color {
                colors.push([r as f32 / 65535.0, g as f32 / 65535.0, b as f32 / 65535.0]);
            }
        }
        let confidence = vec![1.0f32; positions.len()];
        crate::reconstruction::DensePointCloud {
            positions,
            colors,
            normals: Vec::new(),
            confidence,
            coordinate_frame: frame,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal LAS 1.4 header with format 6 points.
    fn build_las_header(point_count: u64, format: u8, record_len: u16) -> Vec<u8> {
        let mut header = vec![0u8; 375]; // LAS 1.4 header size
        header[0..4].copy_from_slice(b"LASF");
        header[24] = 1; // version major
        header[25] = 4; // version minor
        header[26..58].copy_from_slice(&{
            let mut s = [0u8; 32];
            s[..11].copy_from_slice(b"TEST_SYSTEM");
            s
        });
        header[58..90].copy_from_slice(&{
            let mut s = [0u8; 32];
            s[..13].copy_from_slice(b"img2mesh-test");
            s
        });
        header[90..92].copy_from_slice(&100u16.to_le_bytes()); // creation day
        header[92..94].copy_from_slice(&2026u16.to_le_bytes()); // creation year
        header[94..96].copy_from_slice(&375u16.to_le_bytes()); // header size
        header[96..100].copy_from_slice(&375u32.to_le_bytes()); // offset to point data
        header[100..104].copy_from_slice(&0u32.to_le_bytes()); // number of VLRs
        header[104] = format; // point data record format
        header[105..107].copy_from_slice(&record_len.to_le_bytes()); // point data record length
        header[107..111].copy_from_slice(&0u32.to_le_bytes()); // legacy point count (0 in 1.4)
        // Scale factors: 0.01 for all axes.
        header[131..139].copy_from_slice(&0.01f64.to_le_bytes());
        header[139..147].copy_from_slice(&0.01f64.to_le_bytes());
        header[147..155].copy_from_slice(&0.01f64.to_le_bytes());
        // Offsets: 0 for all axes.
        header[155..163].copy_from_slice(&0.0f64.to_le_bytes());
        header[163..171].copy_from_slice(&0.0f64.to_le_bytes());
        header[171..179].copy_from_slice(&0.0f64.to_le_bytes());
        // Extents: 0 for all (will be computed from points).
        // Global encoding: 0 (no WKT).
        header[6..8].copy_from_slice(&0u16.to_le_bytes());
        // 64-bit point count at offset 247.
        header[247..255].copy_from_slice(&point_count.to_le_bytes());
        header
    }

    /// Build a format 6 point record (30 bytes minimum).
    fn build_format6_point(x: i32, y: i32, z: i32, intensity: u16, class: u8) -> Vec<u8> {
        let mut rec = vec![0u8; 30];
        rec[0..4].copy_from_slice(&x.to_le_bytes());
        rec[4..8].copy_from_slice(&y.to_le_bytes());
        rec[8..12].copy_from_slice(&z.to_le_bytes());
        rec[12..14].copy_from_slice(&intensity.to_le_bytes());
        rec[14] = 0x11; // return 1, 1 return total
        rec[15] = 0x40; // scan direction positive
        rec[16] = class; // classification
        rec[18..20].copy_from_slice(&500i16.to_le_bytes()); // scan angle 500 * 0.006 = 3 degrees
        rec[20..22].copy_from_slice(&1u16.to_le_bytes()); // point source ID
        rec[22..30].copy_from_slice(&1000000.0f64.to_le_bytes()); // GPS time
        rec
    }

    #[test]
    fn test_las_header_parse() {
        let header_bytes = build_las_header(10, 6, 30);
        let header = LasHeader::parse(&header_bytes).unwrap();
        assert_eq!(header.version_major, 1);
        assert_eq!(header.version_minor, 4);
        assert_eq!(header.system_identifier, "TEST_SYSTEM");
        assert_eq!(header.generating_software, "img2mesh-test");
        assert_eq!(header.point_data_record_format, 6);
        assert_eq!(header.point_data_record_length, 30);
        assert_eq!(header.point_count, 10);
        assert!((header.scale_x - 0.01).abs() < 1e-9);
    }

    #[test]
    fn test_las_not_las() {
        let data = b"NOT_LAS_FILE".to_vec();
        let result = LasHeader::parse(&data);
        assert!(matches!(result, Err(LasError::NotLas)));
    }

    #[test]
    fn test_las_unsupported_version() {
        let mut header_bytes = build_las_header(0, 6, 30);
        header_bytes[24] = 2; // version major 2 (unsupported)
        let result = LasHeader::parse(&header_bytes);
        assert!(matches!(
            result,
            Err(LasError::UnsupportedVersion { major: 2, .. })
        ));
    }

    #[test]
    fn test_las_parse_format6() {
        let mut data = build_las_header(3, 6, 30);
        // Add 3 points.
        data.extend_from_slice(&build_format6_point(100, 200, 300, 1000, 2));
        data.extend_from_slice(&build_format6_point(150, 250, 350, 2000, 5));
        data.extend_from_slice(&build_format6_point(200, 300, 400, 3000, 9));

        let cloud = parse_las(&data).unwrap();
        assert_eq!(cloud.points.len(), 3);

        // Check first point: 100 * 0.01 + 0 = 1.0
        let p0 = &cloud.points[0];
        assert!((p0.position[0] - 1.0).abs() < 1e-9);
        assert!((p0.position[1] - 2.0).abs() < 1e-9);
        assert!((p0.position[2] - 3.0).abs() < 1e-9);
        assert_eq!(p0.intensity, 1000);
        assert_eq!(p0.classification, 2);
        assert_eq!(p0.return_number, 1);
        assert_eq!(p0.number_of_returns, 1);
        assert!((p0.scan_angle - 3.0).abs() < 1e-9);
        assert_eq!(p0.point_source_id, 1);
        assert!(p0.gps_time.is_some());
        assert!((p0.gps_time.unwrap() - 1000000.0).abs() < 1e-9);
    }

    #[test]
    fn test_las_validation_valid() {
        let mut data = build_las_header(2, 6, 30);
        // Set header extents to match the points (100*0.01=1.0 to 200*0.01=2.0, etc.).
        data[179..187].copy_from_slice(&2.0f64.to_le_bytes()); // max_x
        data[187..195].copy_from_slice(&1.0f64.to_le_bytes()); // min_x
        data[195..203].copy_from_slice(&3.0f64.to_le_bytes()); // max_y
        data[203..211].copy_from_slice(&2.0f64.to_le_bytes()); // min_y
        data[211..219].copy_from_slice(&4.0f64.to_le_bytes()); // max_z
        data[219..227].copy_from_slice(&3.0f64.to_le_bytes()); // min_z
        data.extend_from_slice(&build_format6_point(100, 200, 300, 1000, 2));
        data.extend_from_slice(&build_format6_point(200, 300, 400, 2000, 5));

        let cloud = parse_las(&data).unwrap();
        let validation = validate_las(&cloud);
        assert!(validation.valid, "issues: {:?}", validation.issues);
        assert!(validation.issues.is_empty());
        assert_eq!(validation.non_finite_points, 0);
        assert_eq!(validation.withheld_points, 0);
        assert!(validation.bounding_box.is_some());
    }

    #[test]
    fn test_las_validation_invalid_scale() {
        let mut data = build_las_header(1, 6, 30);
        // Set scale to 0 (invalid).
        data[131..139].copy_from_slice(&0.0f64.to_le_bytes());
        data.extend_from_slice(&build_format6_point(100, 200, 300, 1000, 2));

        let cloud = parse_las(&data).unwrap();
        let validation = validate_las(&cloud);
        assert!(!validation.valid);
        assert!(validation.issues.iter().any(|i| i.contains("scale factor")));
    }

    #[test]
    fn test_las_to_dense_point_cloud() {
        let mut data = build_las_header(2, 6, 30);
        data.extend_from_slice(&build_format6_point(100, 200, 300, 1000, 2));
        data.extend_from_slice(&build_format6_point(200, 300, 400, 2000, 5));

        let cloud = parse_las(&data).unwrap();
        let dense = cloud.to_dense_point_cloud();
        assert_eq!(dense.positions.len(), 2);
        assert!((dense.positions[0][0] - 1.0).abs() < 1e-9);
        assert_eq!(dense.coordinate_frame, "LAS");
    }

    #[test]
    fn test_las_unsupported_format() {
        let mut data = build_las_header(1, 99, 30); // format 99 (unsupported)
        data.extend_from_slice(&[0u8; 30]);

        let result = parse_las(&data);
        assert!(matches!(result, Err(LasError::UnsupportedPointFormat(99))));
    }
}
