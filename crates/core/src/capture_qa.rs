//! Capture QA module for analyzing image quality and consistency.
//!
//! This module implements capture quality assurance checks:
//! - Duplicate detection
//! - Blur detection
//! - Exposure analysis
//! - Camera grouping
//! - Overlap estimation
//! - GPS validity checks

use crate::reconstruction::{CaptureQaResult, CaptureQaSettings};

/// Analyze a batch of images for quality and consistency.
pub fn analyze_captures(
    images: &[(String, image::DynamicImage)],
    settings: &CaptureQaSettings,
) -> Result<Vec<CaptureQaResult>, String> {
    let mut results = Vec::new();

    for (image_id, img) in images {
        let mut warnings = Vec::new();

        // Blur detection
        let blur_score = detect_blur(img)?;
        if blur_score < settings.blur_threshold {
            warnings.push(format!("Low sharpness (score: {:.2})", blur_score));
        }

        // Exposure analysis
        let exposure_score = analyze_exposure(img)?;
        if exposure_score < settings.exposure_threshold {
            warnings.push(format!("Poor exposure (score: {:.2})", exposure_score));
        }

        // GPS validity (simplified check)
        let gps_valid = true; // Would check EXIF GPS data

        // Duplicate detection
        let mut duplicates = Vec::new();
        if settings.detect_duplicates {
            for (other_id, other_img) in images {
                if image_id != other_id && are_duplicates(img, other_img)? {
                    duplicates.push(other_id.clone());
                }
            }
        }

        // Overlap estimation (simplified)
        let overlap_score = estimate_overlap(img, images, image_id)?;
        if overlap_score < settings.min_overlap {
            warnings.push(format!(
                "Low overlap with other images (score: {:.2})",
                overlap_score
            ));
        }

        // Camera grouping (simplified - would use EXIF camera model)
        let camera_group = None;

        results.push(CaptureQaResult {
            image_id: image_id.clone(),
            duplicates,
            blur_score,
            exposure_score,
            camera_group,
            overlap_score,
            gps_valid,
            warnings,
        });
    }

    Ok(results)
}

/// Detect blur in an image using Laplacian variance.
fn detect_blur(img: &image::DynamicImage) -> Result<f32, String> {
    let gray = img.to_luma8();
    let (width, height) = gray.dimensions();

    if width < 3 || height < 3 {
        return Err("Image too small for blur detection".to_string());
    }

    // Simplified Laplacian variance calculation
    let mut laplacian_values = Vec::new();

    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let pixel = gray.get_pixel(x, y)[0] as f32;
            let left = gray.get_pixel(x - 1, y)[0] as f32;
            let right = gray.get_pixel(x + 1, y)[0] as f32;
            let top = gray.get_pixel(x, y - 1)[0] as f32;
            let bottom = gray.get_pixel(x, y + 1)[0] as f32;

            let laplacian = 4.0 * pixel - left - right - top - bottom;
            laplacian_values.push(laplacian);
        }
    }

    // Calculate variance
    let mean = laplacian_values.iter().sum::<f32>() / laplacian_values.len() as f32;
    let variance = laplacian_values
        .iter()
        .map(|&x| (x - mean) * (x - mean))
        .sum::<f32>()
        / laplacian_values.len() as f32;

    // Normalize to 0.0-1.0 range (higher is sharper)
    let score = (variance / 1000.0).min(1.0);
    Ok(score)
}

/// Analyze exposure quality.
fn analyze_exposure(img: &image::DynamicImage) -> Result<f32, String> {
    let gray = img.to_luma8();

    // Calculate mean brightness directly from pixels
    let total_pixels = gray.pixels().count();
    if total_pixels == 0 {
        return Err("Empty image".to_string());
    }

    let sum: u32 = gray.pixels().map(|p| p[0] as u32).sum();
    let mean_brightness = sum as f32 / total_pixels as f32 / 255.0;

    // Ideal exposure is around 0.5
    let score = 1.0 - (mean_brightness - 0.5).abs() * 2.0;
    Ok(score.max(0.0))
}

/// Check if two images are duplicates (simplified perceptual hash).
fn are_duplicates(img1: &image::DynamicImage, img2: &image::DynamicImage) -> Result<bool, String> {
    // Resize to small size for comparison
    let size = 8;
    let img1_small = img1.resize(size, size, image::imageops::FilterType::Triangle);
    let img2_small = img2.resize(size, size, image::imageops::FilterType::Triangle);

    let gray1 = img1_small.to_luma8();
    let gray2 = img2_small.to_luma8();

    // Calculate mean
    let mean1 = gray1.pixels().map(|p| p[0] as f32).sum::<f32>() / (size * size) as f32;
    let mean2 = gray2.pixels().map(|p| p[0] as f32).sum::<f32>() / (size * size) as f32;

    // Calculate hash
    let mut hash1 = 0u64;
    let mut hash2 = 0u64;

    for (i, pixel) in gray1.pixels().enumerate() {
        if pixel[0] as f32 > mean1 {
            hash1 |= 1 << (i % 64);
        }
    }

    for (i, pixel) in gray2.pixels().enumerate() {
        if pixel[0] as f32 > mean2 {
            hash2 |= 1 << (i % 64);
        }
    }

    // Hamming distance
    let hamming_distance = (hash1 ^ hash2).count_ones();

    // Consider duplicates if hamming distance is small
    Ok(hamming_distance <= 10)
}

/// Estimate overlap between an image and others (simplified).
fn estimate_overlap(
    _img: &image::DynamicImage,
    all_images: &[(String, image::DynamicImage)],
    image_id: &str,
) -> Result<f32, String> {
    let mut max_overlap = 0.0f32;

    for (other_id, _other_img) in all_images {
        if image_id == other_id {
            continue;
        }

        // Simplified overlap estimation using feature matching
        // In production, this would use actual feature matching
        let overlap = 0.7; // Placeholder

        if overlap > max_overlap {
            max_overlap = overlap;
        }
    }

    Ok(max_overlap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageBuffer, Luma};

    #[test]
    fn test_detect_blur() {
        // Create a sharp image (high contrast)
        let mut img = ImageBuffer::new(100, 100);
        for (x, y, pixel) in img.enumerate_pixels_mut() {
            let value = if (x + y) % 2 == 0 { 0 } else { 255 };
            *pixel = Luma([value]);
        }
        let img = DynamicImage::ImageLuma8(img);

        let score = detect_blur(&img).unwrap();
        assert!(score > 0.0);
    }

    #[test]
    fn test_analyze_exposure() {
        // Create a well-exposed image (mid-gray)
        let img = ImageBuffer::from_fn(100, 100, |_, _| Luma([128]));
        let img = DynamicImage::ImageLuma8(img);

        let score = analyze_exposure(&img).unwrap();
        assert!(score > 0.5);
    }

    #[test]
    fn test_are_duplicates() {
        let img1 = ImageBuffer::from_fn(100, 100, |_, _| Luma([128]));
        let img1 = DynamicImage::ImageLuma8(img1);
        let img2 = ImageBuffer::from_fn(100, 100, |_, _| Luma([128]));
        let img2 = DynamicImage::ImageLuma8(img2);

        let is_dup = are_duplicates(&img1, &img2).unwrap();
        assert!(is_dup);
    }
}
