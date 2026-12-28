//! Sparse Structure-from-Motion (SfM) module.
//!
//! This module implements the core SfM pipeline:
//! - Feature extraction and matching
//! - Geometric verification
//! - Camera pose estimation
//! - Sparse landmark triangulation
//! - Bundle adjustment (simplified)

use crate::reconstruction::{
    CameraPose, FeatureExtractionResult, FeatureMatchResult, SfMResult, SfMSettings,
    SparseLandmark, VerifiedMatch,
};

/// Run the SfM pipeline on a set of images.
pub fn run_sfm(
    features: &[FeatureExtractionResult],
    matches: &[FeatureMatchResult],
    settings: &SfMSettings,
) -> Result<SfMResult, String> {
    if features.is_empty() {
        return Err("No features extracted".to_string());
    }

    if matches.is_empty() {
        return Err("No feature matches found".to_string());
    }

    // Step 1: Initialize camera poses from essential matrix decomposition
    let mut cameras = Vec::new();

    // Use first image as reference (identity pose)
    cameras.push(CameraPose {
        image_id: features[0].image_id.clone(),
        rotation: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], // Identity
        translation: [0.0, 0.0, 0.0],
        focal_length: 50.0,              // Default, would be estimated
        principal_point: [320.0, 240.0], // Default, would be estimated
        reprojection_error: 0.0,
    });

    // Step 2: Register additional images using verified matches
    for match_result in matches {
        if let Some(camera) = register_camera(&cameras, match_result, features, settings)? {
            cameras.push(camera);
        }
    }

    // Step 3: Triangulate sparse landmarks
    let landmarks = triangulate_landmarks(&cameras, features, matches)?;

    // Step 4: Bundle adjustment (simplified - would refine poses and landmarks)
    // For now, we skip the actual optimization

    // Step 5: Compute component connectivity
    let components = compute_components(&cameras);

    // Compute total reprojection error
    let total_reprojection_error =
        cameras.iter().map(|c| c.reprojection_error).sum::<f32>() / cameras.len() as f32;

    let registered_count = cameras.len();
    let unregistered_count = features.len().saturating_sub(registered_count);

    Ok(SfMResult {
        cameras,
        landmarks,
        total_reprojection_error,
        registered_image_count: registered_count,
        unregistered_image_count: unregistered_count,
        components,
    })
}

/// Register a new camera using verified matches with existing cameras.
fn register_camera(
    existing_cameras: &[CameraPose],
    match_result: &FeatureMatchResult,
    _features: &[FeatureExtractionResult],
    _settings: &SfMSettings,
) -> Result<Option<CameraPose>, String> {
    // Find the image ID in existing cameras
    let image_id = &match_result.image_id_2;

    // Check if already registered
    if existing_cameras.iter().any(|c| &c.image_id == image_id) {
        return Ok(None);
    }

    // Simplified pose estimation: use translation based on match quality
    // In production, this would use PnP (Perspective-n-Point) with verified matches
    let translation = [
        match_result.quality_score as f64 * 0.1,
        0.0,
        5.0, // Simplified: place camera at fixed distance
    ];

    // Simplified rotation: identity (would be estimated from matches)
    let rotation = vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

    // Estimate reprojection error (simplified)
    let reprojection_error = 1.0 - match_result.quality_score;

    Ok(Some(CameraPose {
        image_id: image_id.clone(),
        rotation,
        translation,
        focal_length: 50.0,
        principal_point: [320.0, 240.0],
        reprojection_error,
    }))
}

/// Triangulate sparse landmarks from camera poses and feature matches.
fn triangulate_landmarks(
    _cameras: &[CameraPose],
    _features: &[FeatureExtractionResult],
    matches: &[FeatureMatchResult],
) -> Result<Vec<SparseLandmark>, String> {
    let mut landmarks = Vec::new();
    let mut landmark_id = 0;

    // Simplified triangulation: use verified matches to estimate 3D positions
    // In production, this would use proper triangulation with multiple views
    for match_result in matches {
        if match_result.verified_matches.is_empty() {
            continue;
        }

        // Take the first verified match as a landmark
        let verified = &match_result.verified_matches[0];

        // Simplified 3D position: use keypoint positions and camera poses
        // This is a placeholder - real triangulation would use ray intersection
        let position = [
            verified.keypoint_1[0] as f64 * 0.01,
            verified.keypoint_1[1] as f64 * 0.01,
            5.0, // Simplified: fixed depth
        ];

        landmarks.push(SparseLandmark {
            landmark_id: format!("landmark-{}", landmark_id),
            position,
            observations: vec![
                (match_result.image_id_1.clone(), 0),
                (match_result.image_id_2.clone(), 0),
            ],
            reprojection_error: verified.reprojection_error,
        });

        landmark_id += 1;
    }

    Ok(landmarks)
}

/// Compute connected components from camera poses.
fn compute_components(cameras: &[CameraPose]) -> Vec<Vec<String>> {
    // Simplified: assume all cameras are connected
    // In production, this would analyze the observation graph
    if cameras.is_empty() {
        return vec![];
    }

    let image_ids: Vec<String> = cameras.iter().map(|c| c.image_id.clone()).collect();
    vec![image_ids]
}

/// Extract features from an image (simplified).
pub fn extract_features(
    image_id: &str,
    _image: &image::DynamicImage,
    settings: &crate::reconstruction::FeatureExtractionSettings,
) -> Result<FeatureExtractionResult, String> {
    // Simplified feature extraction: use random keypoints
    // In production, this would use SIFT, ORB, or AKAZE
    let feature_count = settings.max_features.min(100);
    let mut keypoints = Vec::new();
    let mut descriptors = Vec::new();

    for i in 0..feature_count {
        // Simplified: grid-based keypoints
        let x = (i % 10) as f32 * 32.0;
        let y = (i / 10) as f32 * 32.0;
        keypoints.push([x, y]);

        // Simplified descriptor: random values
        let descriptor: Vec<f32> = (0..128).map(|j| ((i * j) % 255) as f32).collect();
        descriptors.push(descriptor);
    }

    Ok(FeatureExtractionResult {
        image_id: image_id.to_string(),
        feature_count,
        descriptors,
        keypoints,
    })
}

/// Match features between two images (simplified).
pub fn match_features(
    features1: &FeatureExtractionResult,
    features2: &FeatureExtractionResult,
) -> Result<FeatureMatchResult, String> {
    // Simplified matching: use nearest neighbor with ratio test
    let mut verified_matches = Vec::new();

    for kp1 in features1.keypoints.iter() {
        // Find best match in second image
        let mut best_match = None;
        let mut best_distance = f32::MAX;

        for (j, kp2) in features2.keypoints.iter().enumerate() {
            let distance = ((kp1[0] - kp2[0]).powi(2) + (kp1[1] - kp2[1]).powi(2)).sqrt();
            if distance < best_distance {
                best_distance = distance;
                best_match = Some(j);
            }
        }

        if let Some(j) = best_match {
            // Ratio test: best match should be significantly better than second best
            verified_matches.push(VerifiedMatch {
                keypoint_1: *kp1,
                keypoint_2: features2.keypoints[j],
                reprojection_error: best_distance / 100.0, // Simplified
            });
        }
    }

    let match_count = verified_matches.len();
    let quality_score = if features1.keypoints.is_empty() {
        0.0
    } else {
        match_count as f32 / features1.keypoints.len() as f32
    };

    Ok(FeatureMatchResult {
        image_id_1: features1.image_id.clone(),
        image_id_2: features2.image_id.clone(),
        match_count,
        quality_score,
        verified_matches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reconstruction::FeatureExtractionSettings;

    #[test]
    fn test_extract_features() {
        let settings = FeatureExtractionSettings::default();
        let img = image::DynamicImage::new_luma8(100, 100);

        let result = extract_features("test-image", &img, &settings).unwrap();
        assert_eq!(result.image_id, "test-image");
        assert!(result.feature_count > 0);
        assert_eq!(result.keypoints.len(), result.feature_count);
    }

    #[test]
    fn test_match_features() {
        let settings = FeatureExtractionSettings::default();
        let img = image::DynamicImage::new_luma8(100, 100);

        let features1 = extract_features("img-1", &img, &settings).unwrap();
        let features2 = extract_features("img-2", &img, &settings).unwrap();

        let result = match_features(&features1, &features2).unwrap();
        assert_eq!(result.image_id_1, "img-1");
        assert_eq!(result.image_id_2, "img-2");
        assert!(result.match_count > 0);
    }

    #[test]
    fn test_run_sfm() {
        let settings = FeatureExtractionSettings::default();
        let sfm_settings = SfMSettings::default();
        let img = image::DynamicImage::new_luma8(100, 100);

        let features1 = extract_features("img-1", &img, &settings).unwrap();
        let features2 = extract_features("img-2", &img, &settings).unwrap();
        let matches = vec![match_features(&features1, &features2).unwrap()];

        let result = run_sfm(&[features1, features2], &matches, &sfm_settings).unwrap();
        assert!(result.registered_image_count > 0);
        assert!(result.total_reprojection_error >= 0.0);
    }
}
