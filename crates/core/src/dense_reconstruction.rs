//! Dense reconstruction module for Multi-View Stereo (MVS).
//!
//! This module implements dense reconstruction:
//! - Per-image depth estimation
//! - Depth filtering and consistency checks
//! - Point cloud fusion
//! - Normal estimation

use crate::reconstruction::{DensePointCloud, DenseReconstructionSettings, DepthMap};

/// Run dense reconstruction from SfM results.
pub fn run_dense_reconstruction(
    depth_maps: &[DepthMap],
    settings: &DenseReconstructionSettings,
) -> Result<DensePointCloud, String> {
    if depth_maps.is_empty() {
        return Err("No depth maps provided".to_string());
    }

    // Step 1: Filter depth maps for consistency
    let filtered_depths = filter_depth_maps(depth_maps, settings)?;

    // Step 2: Fuse depth maps into dense point cloud
    let point_cloud = fuse_depth_maps(&filtered_depths, settings)?;

    // Step 3: Estimate normals
    let point_cloud = estimate_normals(point_cloud)?;

    Ok(point_cloud)
}

/// Estimate depth for a single image (simplified).
pub fn estimate_depth(
    image_id: &str,
    image: &image::DynamicImage,
    _settings: &DenseReconstructionSettings,
) -> Result<DepthMap, String> {
    let (width, height) = (image.width(), image.height());

    // Simplified depth estimation: use brightness as depth proxy
    // In production, this would use MVS or learning-based depth estimation
    let gray = image.to_luma8();
    let mut depth = Vec::with_capacity((width * height) as usize);
    let mut confidence = Vec::with_capacity((width * height) as usize);

    for y in 0..height {
        for x in 0..width {
            let pixel = gray.get_pixel(x, y)[0] as f32;

            // Simplified: darker pixels are closer
            let depth_value = 1.0 - (pixel / 255.0);
            depth.push(depth_value);

            // Confidence: higher for mid-range values
            let confidence_value = 1.0 - (depth_value - 0.5).abs() * 2.0;
            confidence.push(confidence_value.max(0.0));
        }
    }

    Ok(DepthMap {
        image_id: image_id.to_string(),
        depth,
        width,
        height,
        confidence,
    })
}

/// Filter depth maps for consistency.
fn filter_depth_maps(
    depth_maps: &[DepthMap],
    settings: &DenseReconstructionSettings,
) -> Result<Vec<DepthMap>, String> {
    let mut filtered = Vec::new();

    for depth_map in depth_maps {
        // Simplified filtering: remove low-confidence regions
        let mut filtered_depth = depth_map.depth.clone();
        let filtered_confidence = depth_map.confidence.clone();

        for i in 0..filtered_depth.len() {
            if filtered_confidence[i] < settings.depth_filter_threshold {
                filtered_depth[i] = 0.0; // Mark as invalid
            }
        }

        filtered.push(DepthMap {
            image_id: depth_map.image_id.clone(),
            depth: filtered_depth,
            width: depth_map.width,
            height: depth_map.height,
            confidence: filtered_confidence,
        });
    }

    Ok(filtered)
}

/// Fuse depth maps into a dense point cloud.
fn fuse_depth_maps(
    depth_maps: &[DepthMap],
    settings: &DenseReconstructionSettings,
) -> Result<DensePointCloud, String> {
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut confidence = Vec::new();

    // Simplified fusion: sample points from each depth map
    // In production, this would use voxel-based fusion or ball pivoting
    for depth_map in depth_maps {
        let step = (settings.voxel_size * 100.0) as u32;
        let step = step.max(1);

        for y in (0..depth_map.height).step_by(step as usize) {
            for x in (0..depth_map.width).step_by(step as usize) {
                let idx = (y * depth_map.width + x) as usize;

                if idx >= depth_map.depth.len() {
                    continue;
                }

                let depth_value = depth_map.depth[idx];
                let conf_value = depth_map.confidence[idx];

                if depth_value > 0.0 && conf_value > 0.5 {
                    // Simplified 3D position: use depth as z-coordinate
                    let position = [x as f64 * 0.01, y as f64 * 0.01, depth_value as f64 * 10.0];

                    positions.push(position);
                    colors.push([0.5, 0.5, 0.5]); // Default gray
                    confidence.push(conf_value);
                }
            }
        }
    }

    let point_count = positions.len();

    Ok(DensePointCloud {
        positions,
        colors,
        normals: vec![[0.0, 0.0, 1.0]; point_count], // Default normals
        confidence,
        coordinate_frame: "world".to_string(),
    })
}

/// Estimate normals for the point cloud.
fn estimate_normals(mut point_cloud: DensePointCloud) -> Result<DensePointCloud, String> {
    // Simplified normal estimation: use local plane fitting
    // In production, this would use proper normal estimation algorithms
    let n = point_cloud.positions.len();

    if n < 3 {
        return Ok(point_cloud);
    }

    let mut normals = Vec::with_capacity(n);

    for i in 0..n {
        // Simplified: use cross product of neighboring points
        if i + 2 < n {
            let p1 = &point_cloud.positions[i];
            let p2 = &point_cloud.positions[i + 1];
            let p3 = &point_cloud.positions[i + 2];

            let v1 = [p2[0] - p1[0], p2[1] - p1[1], p2[2] - p1[2]];
            let v2 = [p3[0] - p1[0], p3[1] - p1[1], p3[2] - p1[2]];

            let normal = [
                v1[1] * v2[2] - v1[2] * v2[1],
                v1[2] * v2[0] - v1[0] * v2[2],
                v1[0] * v2[1] - v1[1] * v2[0],
            ];

            // Normalize
            let length = (normal[0].powi(2) + normal[1].powi(2) + normal[2].powi(2)).sqrt();
            if length > 0.0 {
                normals.push([
                    (normal[0] / length) as f32,
                    (normal[1] / length) as f32,
                    (normal[2] / length) as f32,
                ]);
            } else {
                normals.push([0.0, 0.0, 1.0]);
            }
        } else {
            normals.push([0.0, 0.0, 1.0]);
        }
    }

    point_cloud.normals = normals;
    Ok(point_cloud)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageBuffer, Luma};

    #[test]
    fn test_estimate_depth() {
        let settings = DenseReconstructionSettings::default();
        let img = ImageBuffer::from_fn(100, 100, |_, _| Luma([128]));
        let img = DynamicImage::ImageLuma8(img);

        let result = estimate_depth("test-image", &img, &settings).unwrap();
        assert_eq!(result.image_id, "test-image");
        assert_eq!(result.width, 100);
        assert_eq!(result.height, 100);
        assert_eq!(result.depth.len(), 10000);
    }

    #[test]
    fn test_run_dense_reconstruction() {
        let settings = DenseReconstructionSettings::default();
        let img = ImageBuffer::from_fn(50, 50, |_, _| Luma([128]));
        let img = DynamicImage::ImageLuma8(img);

        let depth_map = estimate_depth("test-image", &img, &settings).unwrap();
        let result = run_dense_reconstruction(&[depth_map], &settings).unwrap();

        assert!(!result.positions.is_empty());
        assert_eq!(result.positions.len(), result.colors.len());
        assert_eq!(result.positions.len(), result.normals.len());
    }
}
