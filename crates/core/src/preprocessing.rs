//! Preprocessing contract implementation for single-image-to-3D models.
//!
//! This module implements the exact preprocessing contracts required by
//! different model families (TripoSR, TripoSG, TRELLIS.2, etc.).

use crate::model_package::PreprocessingContract;
use image::{DynamicImage, ImageBuffer, Rgba, imageops};

/// TripoSR preprocessing contract.
///
/// Based on the community converter documentation:
/// 1. Isolate foreground into RGBA
/// 2. Crop to alpha bounds
/// 3. Pad to square
/// 4. Frame subject at ~85% of square
/// 5. Resize to 512×512
/// 6. Composite transparent pixels onto mid-grey
pub struct TripoSRPreprocessor;

impl TripoSRPreprocessor {
    /// Get the preprocessing contract for TripoSR.
    pub fn contract() -> PreprocessingContract {
        PreprocessingContract {
            family_id: "triposr".to_string(),
            input_dimensions: (512, 512),
            color_space: "RGBA".to_string(),
            orientation: "upright".to_string(),
            steps: vec![
                PreprocessingStep {
                    name: "isolate_foreground".to_string(),
                    parameters: serde_json::json!({
                        "method": "alpha_channel",
                        "threshold": 0.5
                    }),
                },
                PreprocessingStep {
                    name: "crop_to_alpha_bounds".to_string(),
                    parameters: serde_json::json!({}),
                },
                PreprocessingStep {
                    name: "pad_to_square".to_string(),
                    parameters: serde_json::json!({}),
                },
                PreprocessingStep {
                    name: "frame_subject".to_string(),
                    parameters: serde_json::json!({
                        "target_ratio": 0.85
                    }),
                },
                PreprocessingStep {
                    name: "resize".to_string(),
                    parameters: serde_json::json!({
                        "width": 512,
                        "height": 512,
                        "filter": "lanczos3"
                    }),
                },
                PreprocessingStep {
                    name: "composite_background".to_string(),
                    parameters: serde_json::json!({
                        "background_color": [128, 128, 128, 255]
                    }),
                },
            ],
        }
    }

    /// Preprocess an image for TripoSR inference.
    pub fn preprocess(
        image: &DynamicImage,
        mask: Option<&DynamicImage>,
    ) -> Result<DynamicImage, PreprocessingError> {
        // Step 1: Isolate foreground into RGBA
        let mut rgba = image.to_rgba8();

        if let Some(mask_img) = mask {
            let mask_rgba = mask_img.to_rgba8();
            apply_mask(&mut rgba, &mask_rgba)?;
        }

        // Step 2: Crop to alpha bounds
        let (cropped, _crop_rect) = crop_to_alpha_bounds(&rgba)?;

        // Step 3: Pad to square
        let padded = pad_to_square(&cropped);

        // Step 4: Frame subject at ~85% of square
        let framed = frame_subject(&padded, 0.85);

        // Step 5: Resize to 512×512
        let resized = imageops::resize(&framed, 512, 512, imageops::FilterType::Lanczos3);

        // Step 6: Composite transparent pixels onto mid-grey
        let composited = composite_background(&resized, [128, 128, 128, 255]);

        Ok(DynamicImage::ImageRgba8(composited))
    }
}

/// TripoSG preprocessing contract.
///
/// TripoSG uses similar preprocessing to TripoSR but with different
/// resolution and normalization parameters.
pub struct TripoSGPreprocessor;

impl TripoSGPreprocessor {
    /// Get the preprocessing contract for TripoSG.
    pub fn contract() -> PreprocessingContract {
        PreprocessingContract {
            family_id: "tripsG".to_string(),
            input_dimensions: (1024, 1024),
            color_space: "RGBA".to_string(),
            orientation: "upright".to_string(),
            steps: vec![
                PreprocessingStep {
                    name: "isolate_foreground".to_string(),
                    parameters: serde_json::json!({
                        "method": "alpha_channel",
                        "threshold": 0.5
                    }),
                },
                PreprocessingStep {
                    name: "crop_to_alpha_bounds".to_string(),
                    parameters: serde_json::json!({}),
                },
                PreprocessingStep {
                    name: "pad_to_square".to_string(),
                    parameters: serde_json::json!({}),
                },
                PreprocessingStep {
                    name: "frame_subject".to_string(),
                    parameters: serde_json::json!({
                        "target_ratio": 0.85
                    }),
                },
                PreprocessingStep {
                    name: "resize".to_string(),
                    parameters: serde_json::json!({
                        "width": 1024,
                        "height": 1024,
                        "filter": "lanczos3"
                    }),
                },
                PreprocessingStep {
                    name: "normalize".to_string(),
                    parameters: serde_json::json!({
                        "mean": [0.485, 0.456, 0.406],
                        "std": [0.229, 0.224, 0.225]
                    }),
                },
            ],
        }
    }

    /// Preprocess an image for TripoSG inference.
    pub fn preprocess(
        image: &DynamicImage,
        mask: Option<&DynamicImage>,
    ) -> Result<DynamicImage, PreprocessingError> {
        // Similar to TripoSR but with 1024×1024 resolution
        let mut rgba = image.to_rgba8();

        if let Some(mask_img) = mask {
            let mask_rgba = mask_img.to_rgba8();
            apply_mask(&mut rgba, &mask_rgba)?;
        }

        let (cropped, _) = crop_to_alpha_bounds(&rgba)?;
        let padded = pad_to_square(&cropped);
        let framed = frame_subject(&padded, 0.85);
        let resized = imageops::resize(&framed, 1024, 1024, imageops::FilterType::Lanczos3);

        Ok(DynamicImage::ImageRgba8(resized))
    }
}

/// TRELLIS.2 preprocessing contract.
///
/// TRELLIS.2 uses 1024×1024 resolution with specific normalization.
pub struct Trellis2Preprocessor;

impl Trellis2Preprocessor {
    /// Get the preprocessing contract for TRELLIS.2.
    pub fn contract() -> PreprocessingContract {
        PreprocessingContract {
            family_id: "trellis2".to_string(),
            input_dimensions: (1024, 1024),
            color_space: "RGBA".to_string(),
            orientation: "upright".to_string(),
            steps: vec![
                PreprocessingStep {
                    name: "isolate_foreground".to_string(),
                    parameters: serde_json::json!({
                        "method": "alpha_channel",
                        "threshold": 0.5
                    }),
                },
                PreprocessingStep {
                    name: "crop_to_alpha_bounds".to_string(),
                    parameters: serde_json::json!({}),
                },
                PreprocessingStep {
                    name: "pad_to_square".to_string(),
                    parameters: serde_json::json!({}),
                },
                PreprocessingStep {
                    name: "frame_subject".to_string(),
                    parameters: serde_json::json!({
                        "target_ratio": 0.85
                    }),
                },
                PreprocessingStep {
                    name: "resize".to_string(),
                    parameters: serde_json::json!({
                        "width": 1024,
                        "height": 1024,
                        "filter": "lanczos3"
                    }),
                },
                PreprocessingStep {
                    name: "normalize".to_string(),
                    parameters: serde_json::json!({
                        "mean": [0.5, 0.5, 0.5],
                        "std": [0.5, 0.5, 0.5]
                    }),
                },
            ],
        }
    }

    /// Preprocess an image for TRELLIS.2 inference.
    pub fn preprocess(
        image: &DynamicImage,
        mask: Option<&DynamicImage>,
    ) -> Result<DynamicImage, PreprocessingError> {
        // Similar to TripoSG
        let mut rgba = image.to_rgba8();

        if let Some(mask_img) = mask {
            let mask_rgba = mask_img.to_rgba8();
            apply_mask(&mut rgba, &mask_rgba)?;
        }

        let (cropped, _) = crop_to_alpha_bounds(&rgba)?;
        let padded = pad_to_square(&cropped);
        let framed = frame_subject(&padded, 0.85);
        let resized = imageops::resize(&framed, 1024, 1024, imageops::FilterType::Lanczos3);

        Ok(DynamicImage::ImageRgba8(resized))
    }
}

/// Preprocessing error types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreprocessingError {
    /// Image too small.
    ImageTooSmall,
    /// Image too large.
    ImageTooLarge,
    /// Mask dimensions don't match image.
    MaskDimensionMismatch,
    /// Invalid mask.
    InvalidMask,
    /// Preprocessing failed.
    Failed(String),
}

/// Preprocessing step (re-exported from model_package for convenience).
pub use crate::model_package::PreprocessingStep;

/// Apply mask to RGBA image.
fn apply_mask(
    rgba: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    mask: &ImageBuffer<Rgba<u8>, Vec<u8>>,
) -> Result<(), PreprocessingError> {
    if rgba.dimensions() != mask.dimensions() {
        return Err(PreprocessingError::MaskDimensionMismatch);
    }

    for (x, y, pixel) in rgba.enumerate_pixels_mut() {
        let mask_pixel = mask.get_pixel(x, y);
        let mask_value = mask_pixel[0] as f32 / 255.0;

        if mask_value < 0.5 {
            *pixel = Rgba([0, 0, 0, 0]);
        }
    }

    Ok(())
}

/// RGBA image buffer type used throughout preprocessing.
type RgbaImage = ImageBuffer<Rgba<u8>, Vec<u8>>;

/// Crop rectangle (x, y, width, height).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CropRect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// Crop image to alpha bounds.
fn crop_to_alpha_bounds(rgba: &RgbaImage) -> Result<(RgbaImage, CropRect), PreprocessingError> {
    let (width, height) = rgba.dimensions();
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut has_alpha = false;

    for (x, y, pixel) in rgba.enumerate_pixels() {
        if pixel[3] > 0 {
            has_alpha = true;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }

    if !has_alpha {
        return Err(PreprocessingError::InvalidMask);
    }

    let crop_width = max_x - min_x + 1;
    let crop_height = max_y - min_y + 1;

    let cropped = imageops::crop_imm(rgba, min_x, min_y, crop_width, crop_height).to_image();

    Ok((
        cropped,
        CropRect {
            x: min_x,
            y: min_y,
            width: crop_width,
            height: crop_height,
        },
    ))
}

/// Pad image to square.
fn pad_to_square(rgba: &ImageBuffer<Rgba<u8>, Vec<u8>>) -> ImageBuffer<Rgba<u8>, Vec<u8>> {
    let (width, height) = rgba.dimensions();
    let size = width.max(height);

    let mut padded = ImageBuffer::new(size, size);

    let offset_x = (size - width) / 2;
    let offset_y = (size - height) / 2;

    imageops::overlay(&mut padded, rgba, offset_x as i64, offset_y as i64);

    padded
}

/// Frame subject at target ratio.
fn frame_subject(
    rgba: &ImageBuffer<Rgba<u8>, Vec<u8>>,
    target_ratio: f32,
) -> ImageBuffer<Rgba<u8>, Vec<u8>> {
    let (width, height) = rgba.dimensions();
    let size = width.max(height) as f32;
    let target_size = (size * target_ratio) as u32;

    if target_size >= size as u32 {
        return rgba.clone();
    }

    let scale = target_size as f32 / size;
    let new_width = (width as f32 * scale) as u32;
    let new_height = (height as f32 * scale) as u32;

    let scaled = imageops::resize(rgba, new_width, new_height, imageops::FilterType::Lanczos3);

    let mut framed = ImageBuffer::new(size as u32, size as u32);
    let offset_x = (size as u32 - new_width) / 2;
    let offset_y = (size as u32 - new_height) / 2;

    imageops::overlay(&mut framed, &scaled, offset_x as i64, offset_y as i64);

    framed
}

/// Composite background color.
fn composite_background(
    rgba: &ImageBuffer<Rgba<u8>, Vec<u8>>,
    background: [u8; 4],
) -> ImageBuffer<Rgba<u8>, Vec<u8>> {
    let mut result = ImageBuffer::new(rgba.width(), rgba.height());

    for (x, y, pixel) in rgba.enumerate_pixels() {
        let alpha = pixel[3] as f32 / 255.0;
        let bg_alpha = background[3] as f32 / 255.0;

        let r = (pixel[0] as f32 * alpha + background[0] as f32 * bg_alpha * (1.0 - alpha)) as u8;
        let g = (pixel[1] as f32 * alpha + background[1] as f32 * bg_alpha * (1.0 - alpha)) as u8;
        let b = (pixel[2] as f32 * alpha + background[2] as f32 * bg_alpha * (1.0 - alpha)) as u8;
        // Source-over alpha in 0..=1 space; scale to 0..=255 with rounding.
        let a = ((alpha + bg_alpha * (1.0 - alpha)) * 255.0).round() as u8;

        result.put_pixel(x, y, Rgba([r, g, b, a]));
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    #[test]
    fn test_triposr_contract() {
        let contract = TripoSRPreprocessor::contract();
        assert_eq!(contract.family_id, "triposr");
        assert_eq!(contract.input_dimensions, (512, 512));
        assert_eq!(contract.color_space, "RGBA");
    }

    #[test]
    fn test_trips_g_contract() {
        let contract = TripoSGPreprocessor::contract();
        assert_eq!(contract.family_id, "tripsG");
        assert_eq!(contract.input_dimensions, (1024, 1024));
    }

    #[test]
    fn test_trellis2_contract() {
        let contract = Trellis2Preprocessor::contract();
        assert_eq!(contract.family_id, "trellis2");
        assert_eq!(contract.input_dimensions, (1024, 1024));
    }

    #[test]
    fn test_pad_to_square() {
        let img = ImageBuffer::from_fn(100, 50, |_, _| Rgba([255, 255, 255, 255]));
        let padded = pad_to_square(&img);
        assert_eq!(padded.dimensions(), (100, 100));
    }

    #[test]
    fn test_composite_background() {
        let img = ImageBuffer::from_fn(10, 10, |_, _| Rgba([255, 0, 0, 128]));
        let composited = composite_background(&img, [0, 255, 0, 255]);

        // Check that alpha is now 255
        let pixel = composited.get_pixel(0, 0);
        assert_eq!(pixel[3], 255);
    }
}
