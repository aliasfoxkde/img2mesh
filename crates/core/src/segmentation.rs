//! Deterministic subject segmentation from decoded RGB pixels.
//!
//! This is a classical image-processing starter, not learned segmentation:
//! the background colour is estimated as the per-channel median of a border
//! band, the connected background region is flood-filled from every border
//! pixel within a colour tolerance, and everything else is treated as the
//! object. Small isolated foreground components are removed as specks.
//!
//! It works best for subjects on a reasonably uniform background (product
//! shots, documents, objects on a plain backdrop) and makes no semantic
//! claims about what was found. Subjects that touch the image border with
//! background-like colour can leak; learned segmentation is a separate,
//! opt-in capability.

use crate::relief::{BinaryMask, MAX_MASK_PIXELS};
use std::collections::VecDeque;

/// Tunables for [`segment_subject`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentationOptions {
    /// Euclidean RGB distance (0–441) within which a pixel counts as
    /// background-coloured. Larger values absorb more of the background.
    pub color_tolerance: u16,
    /// Foreground connected components smaller than this are removed as specks.
    pub min_component_pixels: usize,
    /// Longest side of the working resolution; larger images are box-downsampled.
    pub max_dimension: u32,
}

impl Default for SegmentationOptions {
    fn default() -> Self {
        Self {
            color_tolerance: 60,
            min_component_pixels: 16,
            max_dimension: 512,
        }
    }
}

/// What [`segment_subject`] did, for status reporting and provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentationReport {
    pub source_width: u32,
    pub source_height: u32,
    pub mask_width: u32,
    pub mask_height: u32,
    /// Median colour of the border band, used as the background estimate.
    pub background_color: [u8; 3],
    pub object_pixels: usize,
    pub removed_speck_pixels: usize,
    pub downsampled: bool,
}

/// Errors from [`segment_subject`].
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum SegmentationError {
    #[error("image width and height must both be greater than zero")]
    EmptyDimensions,
    #[error("pixel data does not match the declared dimensions")]
    PixelCountMismatch,
    #[error("segmentation found no object pixels; the image may be entirely background")]
    EmptyMask,
    #[error("segmented mask exceeds the maximum supported pixel count of {MAX_MASK_PIXELS}")]
    TooManyPixels,
}

/// Segment a subject from row-major RGB8 pixels.
///
/// Returns a [`BinaryMask`] (`true` = object) at the working resolution and
/// a [`SegmentationReport`] describing the run. The mask is bounded by
/// `options.max_dimension` and never exceeds [`MAX_MASK_PIXELS`].
pub fn segment_subject(
    pixels: &[u8],
    dimensions: (u32, u32),
    options: &SegmentationOptions,
) -> Result<(BinaryMask, SegmentationReport), SegmentationError> {
    let (width, height) = dimensions;
    if width == 0 || height == 0 {
        return Err(SegmentationError::EmptyDimensions);
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|count| count.checked_mul(3))
        .ok_or(SegmentationError::TooManyPixels)?;
    if pixels.len() != expected {
        return Err(SegmentationError::PixelCountMismatch);
    }

    let (work, work_width, work_height, downsampled) =
        downsample(pixels, width, height, options.max_dimension);
    if (work_width as usize)
        .checked_mul(work_height as usize)
        .is_none_or(|count| count > MAX_MASK_PIXELS)
    {
        return Err(SegmentationError::TooManyPixels);
    }

    let background = border_median(&work, work_width, work_height);
    let tolerance = options.color_tolerance as u32;
    let tolerance_sq = tolerance * tolerance;

    let mut background_mask = vec![false; work_width as usize * work_height as usize];
    flood_fill_background(
        &work,
        work_width,
        work_height,
        &background,
        tolerance_sq,
        &mut background_mask,
    );

    let mut foreground: Vec<bool> = background_mask.iter().map(|flag| !*flag).collect();
    let removed_speck_pixels = remove_specks(
        &mut foreground,
        work_width,
        work_height,
        options.min_component_pixels,
    );

    let object_pixels = foreground.iter().filter(|flag| **flag).count();
    if object_pixels == 0 {
        return Err(SegmentationError::EmptyMask);
    }

    let report = SegmentationReport {
        source_width: width,
        source_height: height,
        mask_width: work_width,
        mask_height: work_height,
        background_color: background,
        object_pixels,
        removed_speck_pixels,
        downsampled,
    };
    Ok((
        BinaryMask {
            width: work_width,
            height: work_height,
            pixels: foreground,
        },
        report,
    ))
}

/// Box-average downsample so the longest side fits `max_dimension`.
/// Returns the working pixels, dimensions and whether downsampling happened.
fn downsample(
    pixels: &[u8],
    width: u32,
    height: u32,
    max_dimension: u32,
) -> (Vec<u8>, u32, u32, bool) {
    let max_dimension = max_dimension.max(1);
    let longest = width.max(height);
    if longest <= max_dimension {
        return (pixels.to_vec(), width, height, false);
    }
    let scale = longest as f64 / max_dimension as f64;
    let new_width = ((width as f64) / scale).floor().max(1.0) as u32;
    let new_height = ((height as f64) / scale).floor().max(1.0) as u32;
    let mut output = vec![0u8; (new_width as usize) * (new_height as usize) * 3];
    for out_y in 0..new_height {
        let y0 = ((out_y as f64) * scale).floor() as u32;
        let y1 = ((((out_y + 1) as f64) * scale).floor() as u32)
            .max(y0 + 1)
            .min(height);
        for out_x in 0..new_width {
            let x0 = ((out_x as f64) * scale).floor() as u32;
            let x1 = ((((out_x + 1) as f64) * scale).floor() as u32)
                .max(x0 + 1)
                .min(width);
            let mut sums = [0u64; 3];
            let mut count = 0u64;
            for y in y0..y1 {
                for x in x0..x1 {
                    let base = ((y * width + x) * 3) as usize;
                    sums[0] += pixels[base] as u64;
                    sums[1] += pixels[base + 1] as u64;
                    sums[2] += pixels[base + 2] as u64;
                    count += 1;
                }
            }
            let base = ((out_y * new_width + out_x) * 3) as usize;
            output[base] = (sums[0] / count) as u8;
            output[base + 1] = (sums[1] / count) as u8;
            output[base + 2] = (sums[2] / count) as u8;
        }
    }
    (output, new_width, new_height, true)
}

/// Per-channel median of a border band, used as the background estimate.
fn border_median(pixels: &[u8], width: u32, height: u32) -> [u8; 3] {
    let band = (width.min(height) / 32).clamp(1, 8);
    let mut channels = [Vec::new(), Vec::new(), Vec::new()];
    for y in 0..height {
        for x in 0..width {
            if x < band || x + band > width || y < band || y + band > height {
                let base = ((y * width + x) * 3) as usize;
                for channel in 0..3 {
                    channels[channel].push(pixels[base + channel]);
                }
            }
        }
    }
    let mut median = [0u8; 3];
    for channel in 0..3 {
        channels[channel].sort_unstable();
        median[channel] = channels[channel][channels[channel].len() / 2];
    }
    median
}

/// Flood-fill the background from every border pixel within `tolerance_sq`
/// of `background` (squared Euclidean RGB distance), 4-connected.
fn flood_fill_background(
    pixels: &[u8],
    width: u32,
    height: u32,
    background: &[u8; 3],
    tolerance_sq: u32,
    background_mask: &mut [bool],
) {
    let width_us = width as usize;
    let height_us = height as usize;
    let mut queue: VecDeque<usize> = VecDeque::new();
    let seed = |index: usize, background_mask: &mut [bool], queue: &mut VecDeque<usize>| {
        if !background_mask[index] && is_background_color(pixels, index, background, tolerance_sq) {
            background_mask[index] = true;
            queue.push_back(index);
        }
    };
    for x in 0..width {
        seed(x as usize, background_mask, &mut queue);
        seed(
            ((height - 1) * width + x) as usize,
            background_mask,
            &mut queue,
        );
    }
    for y in 0..height {
        seed((y * width) as usize, background_mask, &mut queue);
        seed(
            (y * width + width - 1) as usize,
            background_mask,
            &mut queue,
        );
    }
    while let Some(index) = queue.pop_front() {
        let x = index % width_us;
        let y = index / width_us;
        if x > 0 {
            seed(index - 1, background_mask, &mut queue);
        }
        if x + 1 < width_us {
            seed(index + 1, background_mask, &mut queue);
        }
        if y > 0 {
            seed(index - width_us, background_mask, &mut queue);
        }
        if y + 1 < height_us {
            seed(index + width_us, background_mask, &mut queue);
        }
    }
}

fn is_background_color(
    pixels: &[u8],
    index: usize,
    background: &[u8; 3],
    tolerance_sq: u32,
) -> bool {
    let base = index * 3;
    let dr = pixels[base] as i32 - background[0] as i32;
    let dg = pixels[base + 1] as i32 - background[1] as i32;
    let db = pixels[base + 2] as i32 - background[2] as i32;
    (dr * dr + dg * dg + db * db) as u32 <= tolerance_sq
}

/// Clear foreground components smaller than `min_component_pixels`;
/// returns the number of pixels removed.
fn remove_specks(
    foreground: &mut [bool],
    width: u32,
    height: u32,
    min_component_pixels: usize,
) -> usize {
    if min_component_pixels <= 1 {
        return 0;
    }
    let width_us = width as usize;
    let height_us = height as usize;
    let mut visited = vec![false; foreground.len()];
    let mut removed = 0;
    for start in 0..foreground.len() {
        if !foreground[start] || visited[start] {
            continue;
        }
        let mut component: Vec<usize> = Vec::new();
        let mut queue = vec![start];
        visited[start] = true;
        while let Some(index) = queue.pop() {
            component.push(index);
            let x = index % width_us;
            let y = index / width_us;
            if x > 0 && foreground[index - 1] && !visited[index - 1] {
                visited[index - 1] = true;
                queue.push(index - 1);
            }
            if x + 1 < width_us && foreground[index + 1] && !visited[index + 1] {
                visited[index + 1] = true;
                queue.push(index + 1);
            }
            if y > 0 && foreground[index - width_us] && !visited[index - width_us] {
                visited[index - width_us] = true;
                queue.push(index - width_us);
            }
            if y + 1 < height_us && foreground[index + width_us] && !visited[index + width_us] {
                visited[index + width_us] = true;
                queue.push(index + width_us);
            }
        }
        if component.len() < min_component_pixels {
            for index in &component {
                foreground[*index] = false;
            }
            removed += component.len();
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
        let mut pixels = Vec::with_capacity((width * height * 3) as usize);
        for _ in 0..(width * height) {
            pixels.extend_from_slice(&color);
        }
        pixels
    }

    fn paint(pixels: &mut [u8], width: u32, x0: u32, y0: u32, x1: u32, y1: u32, color: [u8; 3]) {
        for y in y0..y1 {
            for x in x0..x1 {
                let base = ((y * width + x) * 3) as usize;
                pixels[base] = color[0];
                pixels[base + 1] = color[1];
                pixels[base + 2] = color[2];
            }
        }
    }

    fn mask_at(mask: &BinaryMask, x: u32, y: u32) -> bool {
        mask.pixels[(y * mask.width + x) as usize]
    }

    #[test]
    fn solid_color_image_yields_empty_mask() {
        let pixels = solid(4, 4, [200, 200, 200]);
        let error = segment_subject(&pixels, (4, 4), &SegmentationOptions::default())
            .expect_err("solid image is entirely background");
        assert_eq!(error, SegmentationError::EmptyMask);
    }

    #[test]
    fn dark_subject_on_light_background_is_recovered_exactly() {
        let mut pixels = solid(8, 8, [240, 240, 240]);
        paint(&mut pixels, 8, 2, 2, 6, 6, [30, 30, 30]);
        let (mask, report) = segment_subject(&pixels, (8, 8), &SegmentationOptions::default())
            .expect("segmentation should succeed");
        assert_eq!((mask.width, mask.height), (8, 8));
        assert_eq!(report.object_pixels, 16);
        assert_eq!(report.background_color, [240, 240, 240]);
        assert!(!report.downsampled);
        for y in 0..8 {
            for x in 0..8 {
                let expected = (2..6).contains(&x) && (2..6).contains(&y);
                assert_eq!(mask_at(&mask, x, y), expected, "pixel ({x}, {y})");
            }
        }
    }

    #[test]
    fn isolated_specks_are_removed() {
        let mut pixels = solid(16, 16, [240, 240, 240]);
        paint(&mut pixels, 16, 6, 6, 10, 10, [30, 30, 30]); // 4×4 subject
        paint(&mut pixels, 16, 1, 1, 2, 2, [30, 30, 30]); // 1×1 speck
        paint(&mut pixels, 16, 13, 13, 15, 15, [30, 30, 30]); // 2×2 speck
        let (mask, report) = segment_subject(&pixels, (16, 16), &SegmentationOptions::default())
            .expect("segmentation should succeed");
        assert_eq!(report.object_pixels, 16);
        assert_eq!(report.removed_speck_pixels, 5);
        assert!(!mask_at(&mask, 1, 1));
        assert!(!mask_at(&mask, 13, 13));
        assert!(mask_at(&mask, 7, 7));
    }

    #[test]
    fn tolerance_decides_shadow_inclusion() {
        let mut pixels = solid(12, 12, [240, 240, 240]);
        paint(&mut pixels, 12, 2, 2, 6, 6, [30, 30, 30]); // subject
        paint(&mut pixels, 12, 7, 7, 11, 11, [150, 150, 150]); // shadow block
        // Distance² from background: subject 210²·3, shadow 90²·3 = 24300.
        let tight = SegmentationOptions {
            color_tolerance: 60,
            ..SegmentationOptions::default()
        };
        let (_, report) = segment_subject(&pixels, (12, 12), &tight).expect("tight tolerance");
        assert_eq!(
            report.object_pixels, 32,
            "shadow counts as object at tolerance 60"
        );

        let loose = SegmentationOptions {
            color_tolerance: 160,
            ..SegmentationOptions::default()
        };
        let (_, report) = segment_subject(&pixels, (12, 12), &loose).expect("loose tolerance");
        assert_eq!(report.object_pixels, 16, "shadow absorbed at tolerance 160");
    }

    #[test]
    fn large_image_is_downsampled_to_working_resolution() {
        let mut pixels = solid(1024, 768, [240, 240, 240]);
        paint(&mut pixels, 1024, 400, 300, 600, 500, [30, 30, 30]);
        let (mask, report) = segment_subject(&pixels, (1024, 768), &SegmentationOptions::default())
            .expect("segmentation should succeed");
        assert!(report.downsampled);
        assert_eq!((report.source_width, report.source_height), (1024, 768));
        assert_eq!((mask.width, mask.height), (512, 384));
        assert!(report.object_pixels > 0);
    }

    #[test]
    fn working_resolution_above_mask_limit_is_rejected() {
        let pixels = solid(600, 600, [240, 240, 240]);
        let options = SegmentationOptions {
            max_dimension: 1024,
            ..SegmentationOptions::default()
        };
        let error = segment_subject(&pixels, (600, 600), &options)
            .expect_err("600×600 exceeds the mask pixel limit");
        assert_eq!(error, SegmentationError::TooManyPixels);
    }

    #[test]
    fn invalid_inputs_are_rejected() {
        let error = segment_subject(&[], (0, 0), &SegmentationOptions::default())
            .expect_err("zero dimensions");
        assert_eq!(error, SegmentationError::EmptyDimensions);

        let pixels = solid(2, 2, [10, 10, 10]);
        let error = segment_subject(&pixels[..5], (2, 2), &SegmentationOptions::default())
            .expect_err("pixel count mismatch");
        assert_eq!(error, SegmentationError::PixelCountMismatch);
    }

    #[test]
    fn segmentation_is_deterministic() {
        let mut pixels = solid(16, 16, [240, 240, 240]);
        paint(&mut pixels, 16, 5, 4, 11, 12, [30, 30, 30]);
        let options = SegmentationOptions::default();
        let (first, first_report) = segment_subject(&pixels, (16, 16), &options).unwrap();
        let (second, second_report) = segment_subject(&pixels, (16, 16), &options).unwrap();
        assert_eq!(first, second);
        assert_eq!(first_report, second_report);
    }
}
