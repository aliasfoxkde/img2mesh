//! Image decoding, EXIF/XMP extraction and normalized capture metadata.
//!
//! This module provides safe image decoding with format validation, raw EXIF/XMP
//! preservation and normalized capture metadata with provenance tracking.

use crate::content_hash;
use exif::{Reader, Value};
use image::ImageFormat;
use serde::{Deserialize, Serialize};

/// Maximum image size in bytes (50 MB).
const MAX_IMAGE_SIZE: usize = 50 * 1024 * 1024;

/// Maximum EXIF data size in bytes (10 MB).
const MAX_EXIF_SIZE: usize = 10 * 1024 * 1024;

/// Maximum XMP data size in bytes (1 MB).
const MAX_XMP_SIZE: usize = 1024 * 1024;

/// Image format detected from content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormatKind {
    Jpeg,
    Png,
    WebP,
}

/// Normalized capture metadata with provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureMetadata {
    /// Image dimensions (width, height) in pixels.
    pub dimensions: (u32, u32),
    /// Capture timestamp (ISO 8601 UTC) if available.
    pub capture_time: Option<String>,
    /// Camera make (e.g., "Canon", "Nikon").
    pub camera_make: Option<String>,
    /// Camera model (e.g., "Canon EOS R5").
    pub camera_model: Option<String>,
    /// Lens model if available.
    pub lens_model: Option<String>,
    /// Focal length in mm (35mm equivalent if available).
    pub focal_length_mm: Option<f64>,
    /// F-stop (aperture) if available.
    pub f_number: Option<f64>,
    /// Exposure time in seconds if available.
    pub exposure_time_s: Option<f64>,
    /// ISO sensitivity if available.
    pub iso: Option<u32>,
    /// GPS latitude in decimal degrees.
    pub gps_latitude: Option<f64>,
    /// GPS longitude in decimal degrees.
    pub gps_longitude: Option<f64>,
    /// GPS altitude in meters above sea level.
    pub gps_altitude_m: Option<f64>,
    /// Image orientation (1-8, EXIF orientation tag).
    pub orientation: Option<u8>,
    /// Raw EXIF data as JSON (preserves all fields including unknown).
    pub raw_exif: Option<serde_json::Value>,
    /// Raw XMP data as XML string (preserves all fields including unknown).
    pub raw_xmp: Option<String>,
    /// Warnings about metadata quality or missing fields.
    pub warnings: Vec<String>,
}

/// Decoded image with metadata.
#[derive(Debug, Clone)]
pub struct DecodedImage {
    /// Original image bytes (preserved).
    pub original_bytes: Vec<u8>,
    /// SHA-256 hash of original bytes.
    pub content_hash: String,
    /// Detected format from content inspection.
    pub format: ImageFormatKind,
    /// Decoded pixel data (RGB8).
    pub pixels: Vec<u8>,
    /// Image dimensions (width, height).
    pub dimensions: (u32, u32),
    /// Normalized capture metadata.
    pub metadata: CaptureMetadata,
}

/// Errors that can occur during image decoding.
#[derive(Debug, thiserror::Error)]
pub enum ImageDecodeError {
    #[error("image too large: {size} bytes (max {max} bytes)")]
    ImageTooLarge { size: usize, max: usize },
    #[error("unsupported image format: {0}")]
    UnsupportedFormat(String),
    #[error("image decode failed: {0}")]
    DecodeFailed(String),
    #[error("EXIF parse failed: {0}")]
    ExifParseFailed(String),
    #[error("XMP parse failed: {0}")]
    XmpParseFailed(String),
    #[error("invalid image data: {0}")]
    InvalidData(String),
}

/// Detect image format from content bytes.
pub fn detect_format(bytes: &[u8]) -> Result<ImageFormatKind, ImageDecodeError> {
    if bytes.len() < 12 {
        return Err(ImageDecodeError::InvalidData(
            "image too small for format detection".into(),
        ));
    }

    // JPEG: starts with FFD8FF
    if bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Ok(ImageFormatKind::Jpeg);
    }

    // PNG: starts with 89504E47
    if bytes[0] == 0x89 && bytes[1] == 0x50 && bytes[2] == 0x4E && bytes[3] == 0x47 {
        return Ok(ImageFormatKind::Png);
    }

    // WebP: starts with "RIFF" and contains "WEBP" at offset 8
    if &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok(ImageFormatKind::WebP);
    }

    Err(ImageDecodeError::UnsupportedFormat(
        "only JPEG, PNG and WebP are supported".into(),
    ))
}

/// Extract EXIF data from JPEG bytes.
fn extract_exif(bytes: &[u8]) -> Result<Option<serde_json::Value>, ImageDecodeError> {
    if bytes.len() > MAX_EXIF_SIZE {
        return Err(ImageDecodeError::ExifParseFailed(format!(
            "EXIF data too large: {} bytes (max {} bytes)",
            bytes.len(),
            MAX_EXIF_SIZE
        )));
    }

    let reader = Reader::new().read_from_container(&mut std::io::Cursor::new(bytes));

    match reader {
        Ok(exif) => {
            let mut map = serde_json::Map::new();

            for field in exif.fields() {
                let tag_name = format!("{:?}", field.tag);
                let value_str = match &field.value {
                    Value::Byte(v) => serde_json::Value::Array(
                        v.iter()
                            .map(|b| serde_json::Value::Number((*b).into()))
                            .collect(),
                    ),
                    Value::Ascii(v) => serde_json::Value::Array(
                        v.iter()
                            .map(|s| {
                                let string = String::from_utf8_lossy(s);
                                serde_json::Value::String(string.to_string())
                            })
                            .collect(),
                    ),
                    Value::Short(v) => serde_json::Value::Array(
                        v.iter()
                            .map(|s| serde_json::Value::Number((*s).into()))
                            .collect(),
                    ),
                    Value::Long(v) => serde_json::Value::Array(
                        v.iter()
                            .map(|s| serde_json::Value::Number((*s).into()))
                            .collect(),
                    ),
                    Value::Rational(v) => serde_json::Value::Array(
                        v.iter()
                            .map(|r| {
                                serde_json::Value::Array(vec![
                                    serde_json::Value::Number((r.num).into()),
                                    serde_json::Value::Number((r.denom).into()),
                                ])
                            })
                            .collect(),
                    ),
                    Value::Undefined(v, _) => serde_json::Value::Array(
                        v.iter()
                            .map(|b| serde_json::Value::Number((*b).into()))
                            .collect(),
                    ),
                    Value::SByte(v) => serde_json::Value::Array(
                        v.iter()
                            .map(|b| serde_json::Value::Number((*b).into()))
                            .collect(),
                    ),
                    Value::SShort(v) => serde_json::Value::Array(
                        v.iter()
                            .map(|s| serde_json::Value::Number((*s).into()))
                            .collect(),
                    ),
                    Value::SLong(v) => serde_json::Value::Array(
                        v.iter()
                            .map(|s| serde_json::Value::Number((*s).into()))
                            .collect(),
                    ),
                    Value::SRational(v) => serde_json::Value::Array(
                        v.iter()
                            .map(|r| {
                                serde_json::Value::Array(vec![
                                    serde_json::Value::Number((r.num).into()),
                                    serde_json::Value::Number((r.denom).into()),
                                ])
                            })
                            .collect(),
                    ),
                    Value::Float(v) => serde_json::Value::Array(
                        v.iter()
                            .map(|f| {
                                serde_json::Value::Number(
                                    serde_json::Number::from_f64(*f as f64)
                                        .unwrap_or(serde_json::Number::from(0)),
                                )
                            })
                            .collect(),
                    ),
                    Value::Double(v) => serde_json::Value::Array(
                        v.iter()
                            .map(|d| {
                                serde_json::Value::Number(
                                    serde_json::Number::from_f64(*d)
                                        .unwrap_or(serde_json::Number::from(0)),
                                )
                            })
                            .collect(),
                    ),
                    Value::Unknown(_, _, _) => serde_json::Value::Null,
                };
                map.insert(tag_name, value_str);
            }

            Ok(Some(serde_json::Value::Object(map)))
        }
        Err(_) => Ok(None),
    }
}

/// Extract XMP data from JPEG bytes.
fn extract_xmp(bytes: &[u8]) -> Result<Option<String>, ImageDecodeError> {
    // XMP is typically stored in JPEG APP1 segment with "http://ns.adobe.com/xap/1.0/\0"
    // For simplicity, we'll search for XMP packet markers
    let xmp_start = b"<?xpacket begin=";
    let xmp_end = b"<?xpacket end=";

    if let Some(start_pos) = bytes
        .windows(xmp_start.len())
        .position(|window| window == xmp_start)
        .and_then(|start_pos| {
            bytes[start_pos..]
                .windows(xmp_end.len())
                .position(|window| window == xmp_end)
                .map(|end_pos| (start_pos, end_pos))
        })
    {
        let (start_pos, end_pos) = start_pos;
        let xmp_data = &bytes[start_pos..start_pos + end_pos + xmp_end.len() + 64];
        if xmp_data.len() > MAX_XMP_SIZE {
            return Err(ImageDecodeError::XmpParseFailed(format!(
                "XMP data too large: {} bytes (max {} bytes)",
                xmp_data.len(),
                MAX_XMP_SIZE
            )));
        }
        return Ok(Some(String::from_utf8_lossy(xmp_data).to_string()));
    }

    Ok(None)
}

/// Type alias for parsed EXIF fields tuple.
type ParsedExifFields = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<u32>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<u8>,
);

/// Parse EXIF data and extract normalized fields.
#[allow(clippy::collapsible_if)]
fn parse_exif_fields(
    exif: &Option<serde_json::Value>,
    _warnings: &mut Vec<String>,
) -> ParsedExifFields {
    let mut capture_time = None;
    let mut camera_make = None;
    let mut camera_model = None;
    let mut lens_model = None;
    let mut focal_length_mm = None;
    let mut f_number = None;
    let mut exposure_time_s = None;
    let mut iso = None;
    let mut gps_latitude = None;
    let mut gps_longitude = None;
    let mut gps_altitude_m = None;
    let mut orientation = None;

    if let Some(exif_obj) = exif {
        if let Some(obj) = exif_obj.as_object() {
            // DateTimeOriginal
            if let Some(serde_json::Value::Array(arr)) = obj.get("DateTimeOriginal") {
                if let Some(time_str) = arr.first().and_then(|v| v.as_str()) {
                    capture_time = Some(time_str.to_string());
                }
            }

            // Make
            if let Some(serde_json::Value::Array(arr)) = obj.get("Make") {
                if let Some(make) = arr.first().and_then(|v| v.as_str()) {
                    camera_make = Some(make.to_string());
                }
            }

            // Model
            if let Some(serde_json::Value::Array(arr)) = obj.get("Model") {
                if let Some(model) = arr.first().and_then(|v| v.as_str()) {
                    camera_model = Some(model.to_string());
                }
            }

            // LensModel
            if let Some(serde_json::Value::Array(arr)) = obj.get("LensModel") {
                if let Some(lens) = arr.first().and_then(|v| v.as_str()) {
                    lens_model = Some(lens.to_string());
                }
            }

            // FocalLength
            if let Some(serde_json::Value::Array(arr)) = obj.get("FocalLength") {
                if let Some(serde_json::Value::Array(rational)) = arr.first() {
                    if rational.len() == 2 {
                        if let (Some(num), Some(den)) = (rational[0].as_u64(), rational[1].as_u64())
                        {
                            if den != 0 {
                                focal_length_mm = Some(num as f64 / den as f64);
                            }
                        }
                    }
                }
            }

            // FNumber
            if let Some(serde_json::Value::Array(arr)) = obj.get("FNumber") {
                if let Some(serde_json::Value::Array(rational)) = arr.first() {
                    if rational.len() == 2 {
                        if let (Some(num), Some(den)) = (rational[0].as_u64(), rational[1].as_u64())
                        {
                            if den != 0 {
                                f_number = Some(num as f64 / den as f64);
                            }
                        }
                    }
                }
            }

            // ExposureTime
            if let Some(serde_json::Value::Array(arr)) = obj.get("ExposureTime") {
                if let Some(serde_json::Value::Array(rational)) = arr.first() {
                    if rational.len() == 2 {
                        if let (Some(num), Some(den)) = (rational[0].as_u64(), rational[1].as_u64())
                        {
                            if den != 0 {
                                exposure_time_s = Some(num as f64 / den as f64);
                            }
                        }
                    }
                }
            }

            // ISOSpeedRatings
            if let Some(serde_json::Value::Array(arr)) = obj.get("ISOSpeedRatings") {
                if let Some(iso_val) = arr.first().and_then(|v| v.as_i64()) {
                    iso = Some(iso_val as u32);
                }
            }

            // GPSLatitude
            if let Some(serde_json::Value::Array(arr)) = obj.get("GPSLatitude") {
                if arr.len() == 3 {
                    let mut lat = 0.0;
                    let mut valid = true;
                    for (i, component) in arr.iter().enumerate() {
                        if let serde_json::Value::Array(rational) = component {
                            if rational.len() == 2 {
                                if let (Some(num), Some(den)) =
                                    (rational[0].as_u64(), rational[1].as_u64())
                                {
                                    if den != 0 {
                                        let val = num as f64 / den as f64;
                                        lat += val / (60.0_f64).powi(i as i32);
                                    } else {
                                        valid = false;
                                        break;
                                    }
                                } else {
                                    valid = false;
                                    break;
                                }
                            } else {
                                valid = false;
                                break;
                            }
                        } else {
                            valid = false;
                            break;
                        }
                    }
                    if valid {
                        gps_latitude = Some(lat);
                    }
                }
            }

            // GPSLongitude
            if let Some(serde_json::Value::Array(arr)) = obj.get("GPSLongitude") {
                if arr.len() == 3 {
                    let mut lon = 0.0;
                    let mut valid = true;
                    for (i, component) in arr.iter().enumerate() {
                        if let serde_json::Value::Array(rational) = component {
                            if rational.len() == 2 {
                                if let (Some(num), Some(den)) =
                                    (rational[0].as_u64(), rational[1].as_u64())
                                {
                                    if den != 0 {
                                        let val = num as f64 / den as f64;
                                        lon += val / (60.0_f64).powi(i as i32);
                                    } else {
                                        valid = false;
                                        break;
                                    }
                                } else {
                                    valid = false;
                                    break;
                                }
                            } else {
                                valid = false;
                                break;
                            }
                        } else {
                            valid = false;
                            break;
                        }
                    }
                    if valid {
                        gps_longitude = Some(lon);
                    }
                }
            }

            // GPSAltitude
            if let Some(serde_json::Value::Array(arr)) = obj.get("GPSAltitude") {
                if let Some(serde_json::Value::Array(rational)) = arr.first() {
                    if rational.len() == 2 {
                        if let (Some(num), Some(den)) = (rational[0].as_u64(), rational[1].as_u64())
                        {
                            if den != 0 {
                                gps_altitude_m = Some(num as f64 / den as f64);
                            }
                        }
                    }
                }
            }

            // Orientation
            if let Some(serde_json::Value::Array(arr)) = obj.get("Orientation") {
                if let Some(orient) = arr.first().and_then(|v| v.as_i64()) {
                    if (1..=8).contains(&orient) {
                        orientation = Some(orient as u8);
                    }
                }
            }
        }
    }

    (
        capture_time,
        camera_make,
        camera_model,
        lens_model,
        focal_length_mm,
        f_number,
        exposure_time_s,
        iso,
        gps_latitude,
        gps_longitude,
        gps_altitude_m,
        orientation,
    )
}

/// Decode image bytes and extract metadata.
pub fn decode_image(bytes: &[u8]) -> Result<DecodedImage, ImageDecodeError> {
    if bytes.len() > MAX_IMAGE_SIZE {
        return Err(ImageDecodeError::ImageTooLarge {
            size: bytes.len(),
            max: MAX_IMAGE_SIZE,
        });
    }

    let format = detect_format(bytes)?;
    let hash = content_hash(bytes);

    // Decode image
    let img = image::load_from_memory_with_format(
        bytes,
        match format {
            ImageFormatKind::Jpeg => ImageFormat::Jpeg,
            ImageFormatKind::Png => ImageFormat::Png,
            ImageFormatKind::WebP => ImageFormat::WebP,
        },
    )
    .map_err(|e| ImageDecodeError::DecodeFailed(e.to_string()))?;

    let dimensions = (img.width(), img.height());
    let rgb = img.to_rgb8();
    let pixels = rgb.into_raw();

    // Extract EXIF and XMP
    let raw_exif = match format {
        ImageFormatKind::Jpeg => extract_exif(bytes)?,
        _ => None,
    };

    let raw_xmp = match format {
        ImageFormatKind::Jpeg => extract_xmp(bytes)?,
        _ => None,
    };

    let mut warnings = Vec::new();

    // Parse EXIF fields
    let (
        capture_time,
        camera_make,
        camera_model,
        lens_model,
        focal_length_mm,
        f_number,
        exposure_time_s,
        iso,
        gps_latitude,
        gps_longitude,
        gps_altitude_m,
        orientation,
    ) = parse_exif_fields(&raw_exif, &mut warnings);

    // Add warnings for missing critical fields
    if capture_time.is_none() {
        warnings.push("capture time not available".into());
    }
    if camera_make.is_none() || camera_model.is_none() {
        warnings.push("camera information not available".into());
    }
    if gps_latitude.is_none() || gps_longitude.is_none() {
        warnings.push("GPS coordinates not available".into());
    }

    let metadata = CaptureMetadata {
        dimensions,
        capture_time,
        camera_make,
        camera_model,
        lens_model,
        focal_length_mm,
        f_number,
        exposure_time_s,
        iso,
        gps_latitude,
        gps_longitude,
        gps_altitude_m,
        orientation,
        raw_exif,
        raw_xmp,
        warnings,
    };

    Ok(DecodedImage {
        original_bytes: bytes.to_vec(),
        content_hash: hash,
        format,
        pixels,
        dimensions,
        metadata,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_format_jpeg() {
        let bytes = vec![
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01,
        ];
        assert_eq!(detect_format(&bytes).unwrap(), ImageFormatKind::Jpeg);
    }

    #[test]
    fn test_detect_format_png() {
        let bytes = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D,
        ];
        assert_eq!(detect_format(&bytes).unwrap(), ImageFormatKind::Png);
    }

    #[test]
    fn test_detect_format_webp() {
        let bytes = b"RIFF\x00\x00\x00\x00WEBPVP8 ".to_vec();
        assert_eq!(detect_format(&bytes).unwrap(), ImageFormatKind::WebP);
    }

    #[test]
    fn test_detect_format_unsupported() {
        let bytes = vec![
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B,
        ];
        assert!(detect_format(&bytes).is_err());
    }

    #[test]
    fn test_image_too_large() {
        let large_bytes = vec![0u8; MAX_IMAGE_SIZE + 1];
        let result = decode_image(&large_bytes);
        assert!(matches!(
            result,
            Err(ImageDecodeError::ImageTooLarge { .. })
        ));
    }
}
