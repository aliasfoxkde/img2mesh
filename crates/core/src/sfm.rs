//! Sparse Structure-from-Motion (SfM) module.
//!
//! This module implements the core SfM pipeline:
//! - Feature extraction (Harris corners with patch descriptors)
//! - Feature matching (descriptor nearest-neighbour with ratio test)
//! - Geometric verification (epipolar constraint)
//! - Camera pose estimation (two-view bootstrap + PnP registration)
//! - Sparse landmark triangulation (non-linear ray intersection)
//! - Bundle adjustment (Levenberg–Marquardt refinement)
//!
//! The numerical primitives live in [`crate::sfm_geometry`].

use crate::reconstruction::{
    CameraPose, FeatureExtractionResult, FeatureMatchResult, SfMResult, SfMSettings,
    SparseLandmark, VerifiedMatch,
};
use crate::sfm_geometry::{
    BaCamera, BaObservation, PinholeCamera, bundle_adjust, relative_pose_two_view, triangulate,
};

/// Default focal length used when no calibration is available (pixels).
const DEFAULT_FOCAL: f64 = 50.0;
/// Default principal point used when no calibration is available (pixels).
const DEFAULT_PRINCIPAL: [f64; 2] = [320.0, 240.0];
/// Patch half-size for the descriptor window (pixels).
const PATCH_RADIUS: i32 = 4;
/// Descriptor dimensionality (8×8 gradient orientation histogram).
const DESCRIPTOR_DIM: usize = 64;

/// Estimate a second camera pose from 2D–2D correspondences observed against
/// a reference camera, then triangulate them.
///
/// The essential matrix `E = [t]ₓ R` is invariant under `t → −t`, so the
/// two-view solver cannot distinguish the two translation signs by Sampson
/// cost alone. Both signs are therefore triangulated and the sign whose
/// points lie in front of both cameras and reproject tightly wins.
///
/// Returns the target camera pose and, per correspondence, the triangulated
/// point (`None` when triangulation failed or verification rejected it).
fn two_view_pose(
    reference: &PinholeCamera,
    correspondences: &[([f64; 2], [f64; 2])],
    focal: f64,
    principal: [f64; 2],
    max_iterations: usize,
) -> Option<(PinholeCamera, Vec<Option<[f64; 3]>>)> {
    /// Candidate target pose with its triangulation score: number of points
    /// that triangulated successfully and the mean reprojection error over them.
    type PoseCandidate = (usize, f64, PinholeCamera, Vec<Option<[f64; 3]>>);

    let (rel_rotation, rel_translation) =
        relative_pose_two_view(correspondences, focal, principal, max_iterations)?;
    let mut best: Option<PoseCandidate> = None;
    for sign in [1.0, -1.0] {
        let t_rel = [
            sign * rel_translation[0],
            sign * rel_translation[1],
            sign * rel_translation[2],
        ];
        // Compose poses: the relative pose maps the reference camera frame
        // into the target camera frame, so
        //   x_target = R_rel (R_ref x_world + t_ref) + t_rel.
        let mut rotation = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                rotation[i][j] = rel_rotation[i][0] * reference.rotation[0][j]
                    + rel_rotation[i][1] * reference.rotation[1][j]
                    + rel_rotation[i][2] * reference.rotation[2][j];
            }
        }
        let mut translation = [0.0; 3];
        for i in 0..3 {
            translation[i] = rel_rotation[i][0] * reference.translation[0]
                + rel_rotation[i][1] * reference.translation[1]
                + rel_rotation[i][2] * reference.translation[2]
                + t_rel[i];
        }
        let target = PinholeCamera {
            rotation,
            translation,
            focal,
            principal,
        };
        let mut points: Vec<Option<[f64; 3]>> = Vec::with_capacity(correspondences.len());
        let mut err = 0.0;
        for (o_ref, o_target) in correspondences {
            match triangulate(&[(reference.clone(), *o_ref), (target.clone(), *o_target)]) {
                Some(p) => {
                    err += reference.reprojection_error(&p, o_ref)
                        + target.reprojection_error(&p, o_target);
                    points.push(Some(p));
                }
                None => points.push(None),
            }
        }
        let succeeded = points.iter().filter(|p| p.is_some()).count();
        let mean = if succeeded == 0 {
            f64::MAX
        } else {
            err / succeeded as f64
        };
        let better = match &best {
            None => true,
            Some((n, e, _, _)) => succeeded > *n || (succeeded == *n && mean < *e),
        };
        if better {
            best = Some((succeeded, mean, target, points));
        }
    }
    best.map(|(_, _, cam, points)| (cam, points))
}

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

    let by_id: std::collections::HashMap<&str, &FeatureExtractionResult> =
        features.iter().map(|f| (f.image_id.as_str(), f)).collect();

    // Step 1: Initialize the reference camera (identity pose) from the first image.
    let focal = DEFAULT_FOCAL;
    let principal = DEFAULT_PRINCIPAL;
    let mut cameras: Vec<PinholeCamera> = vec![PinholeCamera {
        rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [0.0, 0.0, 0.0],
        focal,
        principal,
    }];
    let mut registered: Vec<String> = vec![features[0].image_id.clone()];

    // Step 2: Two-view bootstrap. Find the first match with enough verified
    // correspondences to estimate a relative pose, then triangulate the
    // correspondences to seed landmarks.
    let mut landmarks: Vec<[f64; 3]> = Vec::new();
    let mut observations: Vec<BaObservation> = Vec::new();
    let mut landmark_index: std::collections::HashMap<(String, String, usize), usize> =
        std::collections::HashMap::new();

    let mut bootstrapped = false;
    for m in matches {
        if bootstrapped || m.verified_matches.len() < 5 {
            continue;
        }
        // Map verified matches to correspondences.
        let correspondences: Vec<([f64; 2], [f64; 2])> = m
            .verified_matches
            .iter()
            .map(|vm| {
                (
                    [vm.keypoint_1[0] as f64, vm.keypoint_1[1] as f64],
                    [vm.keypoint_2[0] as f64, vm.keypoint_2[1] as f64],
                )
            })
            .collect();
        if correspondences.len() < 5 {
            continue;
        }
        let Some((cam2, tri)) = two_view_pose(
            &cameras[0],
            &correspondences,
            focal,
            principal,
            settings.max_iterations,
        ) else {
            continue;
        };
        // Seed landmarks from the triangulated correspondences.
        let mut seeded = 0;
        for (idx, corr) in correspondences.iter().enumerate() {
            if let Some(point) = tri[idx] {
                let key = (m.image_id_1.clone(), m.image_id_2.clone(), idx);
                let li = match landmark_index.entry(key) {
                    std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        let len = landmarks.len();
                        landmarks.push(point);
                        seeded += 1;
                        *entry.insert(len)
                    }
                };
                observations.push(BaObservation {
                    camera: 0,
                    landmark: li,
                    point: corr.0,
                });
                observations.push(BaObservation {
                    camera: 1,
                    landmark: li,
                    point: corr.1,
                });
            }
        }
        if seeded == 0 {
            continue;
        }
        cameras.push(cam2);
        registered.push(m.image_id_2.clone());
        bootstrapped = true;
    }

    // Step 3: Incremental registration of remaining images.
    // For each pending image, find its best match with a registered image,
    // estimate the relative pose via two-view geometry, triangulate new
    // landmarks from the correspondences, verify, and register.
    let mut pending: Vec<String> = features
        .iter()
        .map(|f| f.image_id.clone())
        .filter(|id| !registered.contains(id))
        .collect();
    let mut progress = true;
    while progress && !pending.is_empty() {
        progress = false;
        let mut still_pending = Vec::new();
        for target_id in &pending {
            if !by_id.contains_key(target_id.as_str()) {
                continue;
            }
            // Find the best match between the target and a registered image.
            let mut best_source: Option<(usize, &FeatureMatchResult)> = None;
            for (ci, cam_id) in registered.iter().enumerate() {
                for m2 in matches {
                    let connects = (m2.image_id_1 == *cam_id && m2.image_id_2 == *target_id)
                        || (m2.image_id_2 == *cam_id && m2.image_id_1 == *target_id);
                    if !connects || m2.verified_matches.len() < 5 {
                        continue;
                    }
                    if best_source.as_ref().is_none_or(|(_, best)| {
                        m2.verified_matches.len() > best.verified_matches.len()
                    }) {
                        best_source = Some((ci, m2));
                    }
                }
            }
            let Some((source_idx, source_match)) = best_source else {
                still_pending.push(target_id.clone());
                continue;
            };
            let source_id = registered[source_idx].clone();
            // Build correspondences between the source and target images.
            let mut correspondences: Vec<([f64; 2], [f64; 2])> = Vec::new();
            for vm in &source_match.verified_matches {
                let (source_kp, target_kp) = if source_match.image_id_1 == source_id {
                    (vm.keypoint_1, vm.keypoint_2)
                } else {
                    (vm.keypoint_2, vm.keypoint_1)
                };
                correspondences.push((
                    [source_kp[0] as f64, source_kp[1] as f64],
                    [target_kp[0] as f64, target_kp[1] as f64],
                ));
            }
            if correspondences.len() < 5 {
                still_pending.push(target_id.clone());
                continue;
            }
            // Estimate the target pose from the source camera and triangulate.
            let source_cam = cameras[source_idx].clone();
            let Some((target_cam, tri)) = two_view_pose(
                &source_cam,
                &correspondences,
                focal,
                principal,
                settings.max_iterations,
            ) else {
                still_pending.push(target_id.clone());
                continue;
            };
            // Add the new landmarks and observations; roll back on failure.
            let new_landmark_start = landmarks.len();
            let new_obs_start = observations.len();
            let mut new_landmarks = 0;
            for (corr, point) in correspondences.iter().zip(tri.iter()) {
                if let Some(p) = point {
                    let li = landmarks.len();
                    landmarks.push(*p);
                    observations.push(BaObservation {
                        camera: source_idx,
                        landmark: li,
                        point: corr.0,
                    });
                    observations.push(BaObservation {
                        camera: cameras.len(),
                        landmark: li,
                        point: corr.1,
                    });
                    new_landmarks += 1;
                }
            }
            if new_landmarks < 4 {
                landmarks.truncate(new_landmark_start);
                observations.truncate(new_obs_start);
                still_pending.push(target_id.clone());
                continue;
            }
            // Verify: mean reprojection error of the new landmarks in both views.
            let mut total_error = 0.0;
            let mut count = 0;
            for li in new_landmark_start..landmarks.len() {
                let point = &landmarks[li];
                let (o_source, o_target) = correspondences[li - new_landmark_start];
                total_error += source_cam.reprojection_error(point, &o_source);
                total_error += target_cam.reprojection_error(point, &o_target);
                count += 2;
            }
            let mean_error = total_error / count as f64;
            if mean_error > settings.reprojection_threshold as f64 * 4.0 {
                landmarks.truncate(new_landmark_start);
                observations.truncate(new_obs_start);
                still_pending.push(target_id.clone());
                continue;
            }
            // Register the new camera.
            cameras.push(target_cam);
            registered.push(target_id.clone());
            progress = true;
        }
        pending = still_pending;
    }

    // Step 4: Convert to CameraPose for the result.
    let mut camera_poses: Vec<CameraPose> = Vec::with_capacity(cameras.len());
    for (i, cam) in cameras.iter().enumerate() {
        let image_id = registered[i].clone();
        let rotation = vec![
            cam.rotation[0][0],
            cam.rotation[0][1],
            cam.rotation[0][2],
            cam.rotation[1][0],
            cam.rotation[1][1],
            cam.rotation[1][2],
            cam.rotation[2][0],
            cam.rotation[2][1],
            cam.rotation[2][2],
        ];
        // Compute reprojection error for this camera.
        let mut total_error = 0.0;
        let mut count = 0;
        for obs in observations.iter().filter(|obs| obs.camera == i) {
            if let Some(point) = landmarks.get(obs.landmark) {
                total_error += cam.reprojection_error(point, &obs.point);
                count += 1;
            }
        }
        let reprojection_error = if count > 0 {
            (total_error / count as f64) as f32
        } else {
            0.0
        };
        camera_poses.push(CameraPose {
            image_id,
            rotation,
            translation: cam.translation,
            focal_length: cam.focal,
            principal_point: cam.principal,
            reprojection_error,
        });
    }

    // Step 5: Bundle adjustment to refine poses and landmarks.
    let ba_cameras: Vec<BaCamera> = cameras
        .iter()
        .map(|c| BaCamera {
            rotation: c.rotation,
            translation: c.translation,
            focal: c.focal,
            principal: c.principal,
        })
        .collect();
    let ba_result = if !observations.is_empty() {
        bundle_adjust(
            &ba_cameras,
            &landmarks,
            &observations,
            settings.max_iterations,
        )
        .ok()
    } else {
        None
    };

    let (final_cameras, final_landmarks) = if let Some(ba) = ba_result {
        (ba.cameras, ba.landmarks)
    } else {
        (ba_cameras, landmarks)
    };

    // Step 6: Build SparseLandmark results.
    let mut sparse_landmarks: Vec<SparseLandmark> = Vec::with_capacity(final_landmarks.len());
    for (li, position) in final_landmarks.iter().enumerate() {
        let mut obs_list: Vec<(String, usize)> = Vec::new();
        let mut total_error = 0.0;
        let mut count = 0;
        for obs in &observations {
            if obs.landmark == li {
                let image_id = registered[obs.camera].clone();
                // Find the keypoint index in that image.
                let kp_index = by_id
                    .get(image_id.as_str())
                    .and_then(|f| {
                        f.keypoints.iter().position(|k| {
                            (k[0] as f64 - obs.point[0]).abs() < 0.5
                                && (k[1] as f64 - obs.point[1]).abs() < 0.5
                        })
                    })
                    .unwrap_or(0);
                obs_list.push((image_id, kp_index));
                total_error += final_cameras[obs.camera]
                    .project(position)
                    .map(|p| {
                        let du = p[0] - obs.point[0];
                        let dv = p[1] - obs.point[1];
                        (du * du + dv * dv).sqrt()
                    })
                    .unwrap_or(f64::INFINITY);
                count += 1;
            }
        }
        let reprojection_error = if count > 0 {
            (total_error / count as f64) as f32
        } else {
            0.0
        };
        sparse_landmarks.push(SparseLandmark {
            landmark_id: format!("landmark-{}", li),
            position: *position,
            observations: obs_list,
            reprojection_error,
        });
    }

    // Step 7: Compute connected components from the observation graph.
    let components = compute_components(&registered, &observations);

    // Compute total reprojection error.
    let total_reprojection_error = if !camera_poses.is_empty() {
        camera_poses
            .iter()
            .map(|c| c.reprojection_error)
            .sum::<f32>()
            / camera_poses.len() as f32
    } else {
        0.0
    };

    let registered_count = camera_poses.len();
    let unregistered_count = features.len().saturating_sub(registered_count);

    Ok(SfMResult {
        cameras: camera_poses,
        landmarks: sparse_landmarks,
        total_reprojection_error,
        registered_image_count: registered_count,
        unregistered_image_count: unregistered_count,
        components,
    })
}
/// Compute connected components from the camera observation graph.
fn compute_components(registered: &[String], observations: &[BaObservation]) -> Vec<Vec<String>> {
    if registered.is_empty() {
        return vec![];
    }
    let n = registered.len();
    let mut adjacency = vec![vec![] as Vec<usize>; n];
    // Cameras are connected if they share a landmark observation.
    let mut landmark_cameras: std::collections::HashMap<usize, Vec<usize>> =
        std::collections::HashMap::new();
    for obs in observations {
        landmark_cameras
            .entry(obs.landmark)
            .or_default()
            .push(obs.camera);
    }
    for cameras in landmark_cameras.values() {
        for &a in cameras {
            for &b in cameras {
                if a != b && !adjacency[a].contains(&b) {
                    adjacency[a].push(b);
                    adjacency[b].push(a);
                }
            }
        }
    }
    let mut visited = vec![false; n];
    let mut components = Vec::new();
    for start in 0..n {
        if visited[start] {
            continue;
        }
        let mut component = Vec::new();
        let mut stack = vec![start];
        visited[start] = true;
        while let Some(node) = stack.pop() {
            component.push(registered[node].clone());
            for &neighbor in &adjacency[node] {
                if !visited[neighbor] {
                    visited[neighbor] = true;
                    stack.push(neighbor);
                }
            }
        }
        components.push(component);
    }
    components
}

/// Extract Harris corner features with patch descriptors from an image.
pub fn extract_features(
    image_id: &str,
    image: &image::DynamicImage,
    settings: &crate::reconstruction::FeatureExtractionSettings,
) -> Result<FeatureExtractionResult, String> {
    let gray = image.to_luma8();
    let (width, height) = (gray.width() as i32, gray.height() as i32);
    if width < 3 || height < 3 {
        return Err("Image too small for feature extraction".to_string());
    }

    // Step 1: Compute image gradients.
    let mut gradient_x = vec![0.0f64; (width * height) as usize];
    let mut gradient_y = vec![0.0f64; (width * height) as usize];
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let idx = (y * width + x) as usize;
            let left = gray.get_pixel((x - 1) as u32, y as u32)[0] as f64;
            let right = gray.get_pixel((x + 1) as u32, y as u32)[0] as f64;
            let up = gray.get_pixel(x as u32, (y - 1) as u32)[0] as f64;
            let down = gray.get_pixel(x as u32, (y + 1) as u32)[0] as f64;
            gradient_x[idx] = (right - left) / 2.0;
            gradient_y[idx] = (down - up) / 2.0;
        }
    }

    // Step 2: Compute Harris corner response.
    let harris_sigma = 1.0;
    let harris_k = 0.04;
    let mut harris_response = vec![0.0f64; (width * height) as usize];
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let idx = (y * width + x) as usize;
            let mut sum_xx = 0.0;
            let mut sum_yy = 0.0;
            let mut sum_xy = 0.0;
            // Gaussian-weighted window.
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx < 0 || nx >= width || ny < 0 || ny >= height {
                        continue;
                    }
                    let nidx = (ny * width + nx) as usize;
                    let weight =
                        (-(dx * dx + dy * dy) as f64 / (2.0 * harris_sigma * harris_sigma)).exp();
                    sum_xx += weight * gradient_x[nidx] * gradient_x[nidx];
                    sum_yy += weight * gradient_y[nidx] * gradient_y[nidx];
                    sum_xy += weight * gradient_x[nidx] * gradient_y[nidx];
                }
            }
            let det = sum_xx * sum_yy - sum_xy * sum_xy;
            let trace = sum_xx + sum_yy;
            harris_response[idx] = det - harris_k * trace * trace;
        }
    }

    // Step 3: Non-maximum suppression and thresholding.
    let mut corners: Vec<(i32, i32, f64)> = Vec::new();
    let threshold = harris_response.iter().cloned().fold(0.0f64, f64::max) * 0.01;
    for y in 2..height - 2 {
        for x in 2..width - 2 {
            let idx = (y * width + x) as usize;
            let response = harris_response[idx];
            if response < threshold {
                continue;
            }
            // Non-maximum suppression in a 3×3 window.
            let mut is_max = true;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nidx = ((y + dy) * width + (x + dx)) as usize;
                    if harris_response[nidx] > response {
                        is_max = false;
                        break;
                    }
                }
                if !is_max {
                    break;
                }
            }
            if is_max {
                corners.push((x, y, response));
            }
        }
    }

    // Step 4: Sort by response and limit to max_features.
    corners.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    corners.truncate(settings.max_features);

    // Step 5: Compute patch descriptors.
    let mut keypoints = Vec::with_capacity(corners.len());
    let mut descriptors = Vec::with_capacity(corners.len());
    for &(x, y, _) in &corners {
        keypoints.push([x as f32, y as f32]);
        descriptors.push(compute_patch_descriptor(&gray, x, y));
    }

    Ok(FeatureExtractionResult {
        image_id: image_id.to_string(),
        feature_count: keypoints.len(),
        descriptors,
        keypoints,
    })
}

/// Compute a rotation-invariant gradient-orientation histogram descriptor
/// for a patch.
///
/// The histogram is aligned to the patch's dominant gradient orientation
/// (smoothed peak of a coarse histogram) so in-plane rotation between views
/// does not change the descriptor. Gradient contributions are weighted by a
/// Gaussian centred on the keypoint to limit sensitivity to small
/// localisation shifts, and the result is L2-normalised.
fn compute_patch_descriptor(gray: &image::GrayImage, cx: i32, cy: i32) -> Vec<f32> {
    let width = gray.width() as i32;
    let height = gray.height() as i32;
    let radius = PATCH_RADIUS;
    let sigma = radius as f32 / 1.5;

    // First pass: collect weighted gradient samples and a coarse orientation
    // histogram used to find the dominant orientation.
    const COARSE_BINS: usize = 72;
    let mut coarse = vec![0.0f32; COARSE_BINS];
    let mut samples: Vec<(f32, f32)> = Vec::new();
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let x = cx + dx;
            let y = cy + dy;
            if x < 1 || x >= width - 1 || y < 1 || y >= height - 1 {
                continue;
            }
            let left = gray.get_pixel((x - 1) as u32, y as u32)[0] as f32;
            let right = gray.get_pixel((x + 1) as u32, y as u32)[0] as f32;
            let up = gray.get_pixel(x as u32, (y - 1) as u32)[0] as f32;
            let down = gray.get_pixel(x as u32, (y + 1) as u32)[0] as f32;
            let gx = (right - left) / 2.0;
            let gy = (down - up) / 2.0;
            let magnitude = (gx * gx + gy * gy).sqrt();
            if magnitude < 1e-6 {
                continue;
            }
            let weight = (-((dx * dx + dy * dy) as f32) / (2.0 * sigma * sigma)).exp();
            let angle = gy.atan2(gx).to_degrees();
            let angle = if angle < 0.0 { angle + 360.0 } else { angle };
            let bin = ((angle / 360.0) * COARSE_BINS as f32) as usize % COARSE_BINS;
            coarse[bin] += magnitude * weight;
            samples.push((angle, magnitude * weight));
        }
    }

    // Dominant orientation: peak of a [1, 2, 3, 2, 1]-smoothed coarse histogram.
    let mut dominant = 0.0f32;
    let mut best = -1.0f32;
    for i in 0..COARSE_BINS {
        let smoothed = (coarse[(COARSE_BINS + i - 2) % COARSE_BINS]
            + 2.0 * coarse[(COARSE_BINS + i - 1) % COARSE_BINS]
            + 3.0 * coarse[i]
            + 2.0 * coarse[(i + 1) % COARSE_BINS]
            + coarse[(i + 2) % COARSE_BINS])
            / 9.0;
        if smoothed > best {
            best = smoothed;
            dominant = (i as f32 / COARSE_BINS as f32) * 360.0;
        }
    }

    // Second pass: histogram rotated into the dominant-orientation frame.
    let mut histogram = vec![0.0f32; DESCRIPTOR_DIM];
    for &(angle, weight) in &samples {
        let rotated = (angle - dominant + 360.0) % 360.0;
        let bin = ((rotated / 360.0) * DESCRIPTOR_DIM as f32) as usize % DESCRIPTOR_DIM;
        histogram[bin] += weight;
    }

    // L2 normalise.
    let norm = histogram.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 1e-6 {
        for value in histogram.iter_mut() {
            *value /= norm;
        }
    }
    histogram
}

/// Match features between two images using descriptor nearest-neighbour with
/// ratio test and epipolar geometric verification.
pub fn match_features(
    features1: &FeatureExtractionResult,
    features2: &FeatureExtractionResult,
) -> Result<FeatureMatchResult, String> {
    if features1.descriptors.is_empty() || features2.descriptors.is_empty() {
        return Ok(FeatureMatchResult {
            image_id_1: features1.image_id.clone(),
            image_id_2: features2.image_id.clone(),
            match_count: 0,
            quality_score: 0.0,
            verified_matches: Vec::new(),
        });
    }

    // Step 1: For each descriptor in image 1, find the two nearest in image 2.
    let mut candidates: Vec<(usize, usize, f32, f32)> = Vec::new();
    for (i, d1) in features1.descriptors.iter().enumerate() {
        let mut distances: Vec<(usize, f32)> = features2
            .descriptors
            .iter()
            .enumerate()
            .map(|(j, d2)| (j, descriptor_distance(d1, d2)))
            .collect();
        distances.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        if distances.len() >= 2 {
            let (best_idx, best_dist) = distances[0];
            let (_, second_dist) = distances[1];
            // Ratio test: best should be significantly better than second best.
            if best_dist < 0.9 * second_dist {
                candidates.push((i, best_idx, best_dist, second_dist));
            }
        }
    }

    // Step 2: Geometric verification using the fundamental matrix (8-point).
    let verified_matches = if candidates.len() >= 8 {
        verify_matches_geometrically(&features1.keypoints, &features2.keypoints, &candidates)
    } else {
        // Not enough matches for fundamental matrix; use all candidates.
        candidates
            .iter()
            .map(|&(i, j, _, _)| VerifiedMatch {
                keypoint_1: features1.keypoints[i],
                keypoint_2: features2.keypoints[j],
                reprojection_error: 0.0,
            })
            .collect()
    };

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

/// Compute the L2 distance between two descriptors.
fn descriptor_distance(d1: &[f32], d2: &[f32]) -> f32 {
    if d1.len() != d2.len() {
        return f32::MAX;
    }
    let mut sum = 0.0;
    for (&a, &b) in d1.iter().zip(d2) {
        let diff = a - b;
        sum += diff * diff;
    }
    sum.sqrt()
}

/// Deterministic 64-bit PRNG (splitmix64) for reproducible RANSAC sampling.
struct Splitmix64(u64);

impl Splitmix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() % n as u64) as usize
        }
    }
}

/// Hartley normalization: centre on the centroid and scale so the mean
/// absolute deviation is sqrt(2). Returns the normalised points and the
/// scale factor. Eight-point estimation on raw pixel coordinates is
/// ill-conditioned; normalisation keeps AᵀA well conditioned.
fn hartley_normalize(points: &[[f32; 2]]) -> (Vec<[f64; 2]>, f64) {
    let n = points.len();
    if n == 0 {
        return (Vec::new(), 1.0);
    }
    let cx = points.iter().map(|p| p[0] as f64).sum::<f64>() / n as f64;
    let cy = points.iter().map(|p| p[1] as f64).sum::<f64>() / n as f64;
    let mean_dev = points
        .iter()
        .map(|p| ((p[0] as f64 - cx).abs() + (p[1] as f64 - cy).abs()) / 2.0)
        .sum::<f64>()
        / n as f64;
    let scale = if mean_dev > 1e-9 {
        std::f64::consts::SQRT_2 / mean_dev
    } else {
        1.0
    };
    let normalized = points
        .iter()
        .map(|p| [(p[0] as f64 - cx) * scale, (p[1] as f64 - cy) * scale])
        .collect();
    (normalized, scale)
}

/// Estimate the fundamental matrix from normalised correspondences via the
/// eight-point algorithm: the smallest eigenvector of AᵀA, found by power
/// iteration on (trace·I − AᵀA). Coordinates must be Hartley-normalised.
fn estimate_fundamental_matrix(rows: &[Vec<f64>]) -> Option<[[f64; 3]; 3]> {
    if rows.len() < 8 {
        return None;
    }
    let mut ata = [[0.0f64; 9]; 9];
    for row in rows {
        for i in 0..9 {
            for j in i..9 {
                ata[i][j] += row[i] * row[j];
            }
        }
    }
    for i in 0..9 {
        for j in 0..i {
            ata[i][j] = ata[j][i];
        }
    }
    let trace: f64 = (0..9).map(|i| ata[i][i]).sum();
    let shift = trace.max(1.0);
    let mut v = vec![1.0 / 9.0f64; 9];
    for _ in 0..80 {
        let mut new_v = [0.0f64; 9];
        for i in 0..9 {
            let mut sum = 0.0;
            for j in 0..9 {
                sum += (if i == j { shift } else { 0.0 } - ata[i][j]) * v[j];
            }
            new_v[i] = sum;
        }
        let norm = new_v.iter().map(|x| x * x).sum::<f64>().sqrt();
        if norm < 1e-14 {
            return None;
        }
        v = new_v.iter().map(|x| x / norm).collect();
    }
    Some([[v[0], v[1], v[2]], [v[3], v[4], v[5]], [v[6], v[7], v[8]]])
}

/// Squared Sampson error for a correspondence under fundamental matrix F.
/// This is the squared distance to the nearest epipolar line, in the same
/// coordinate frame as the input points.
fn sampson_error(f: &[[f64; 3]; 3], p1: &[f64; 2], p2: &[f64; 2]) -> f64 {
    let (x1, y1) = (p1[0], p1[1]);
    let (x2, y2) = (p2[0], p2[1]);
    let fx1 = [
        f[0][0] * x1 + f[0][1] * y1 + f[0][2],
        f[1][0] * x1 + f[1][1] * y1 + f[1][2],
        f[2][0] * x1 + f[2][1] * y1 + f[2][2],
    ];
    // Gradient of x2ᵀFx1 with respect to x2 is the first two entries of Fᵀx2.
    let ft_x2 = [
        f[0][0] * x2 + f[1][0] * y2 + f[2][0],
        f[0][1] * x2 + f[1][1] * y2 + f[2][1],
    ];
    let e = x2 * fx1[0] + y2 * fx1[1] + fx1[2];
    let denom = fx1[0] * fx1[0] + fx1[1] * fx1[1] + ft_x2[0] * ft_x2[0] + ft_x2[1] * ft_x2[1];
    if denom < 1e-12 {
        return f64::MAX;
    }
    e * e / denom
}
/// Verify matches with a RANSAC-estimated fundamental matrix and the
/// Sampson distance as the inlier criterion.
///
/// Coordinates are Hartley-normalised before the eight-point estimate for
/// numerical stability, and sampling is deterministic (fixed seed) so
/// results are reproducible. Fewer than eight surviving inliers means the
/// pair is unreliable and no matches are reported.
fn verify_matches_geometrically(
    keypoints1: &[[f32; 2]],
    keypoints2: &[[f32; 2]],
    candidates: &[(usize, usize, f32, f32)],
) -> Vec<VerifiedMatch> {
    if candidates.len() < 8 {
        return candidates
            .iter()
            .map(|&(i, j, _, _)| VerifiedMatch {
                keypoint_1: keypoints1[i],
                keypoint_2: keypoints2[j],
                reprojection_error: 0.0,
            })
            .collect();
    }

    let (norm1, scale1) = hartley_normalize(keypoints1);
    let (norm2, scale2) = hartley_normalize(keypoints2);
    let scale = 0.5 * (scale1 + scale2);
    // 2 px in original coordinates, expressed in normalised space.
    let threshold_sq = (2.0 * scale) * (2.0 * scale);

    // PROSAC-style ordering: candidates with the best descriptor ratio first.
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    order.sort_by(|&a, &b| {
        let ra = candidates[a].2 / candidates[a].3.max(1e-9);
        let rb = candidates[b].2 / candidates[b].3.max(1e-9);
        ra.partial_cmp(&rb).unwrap_or(std::cmp::Ordering::Equal)
    });
    let preferred = order.len() / 2;

    let mut rng = Splitmix64(0x1234_5678_9ABC_DEF0);
    let mut best_inliers: Vec<usize> = Vec::new();
    let mut best_f: Option<[[f64; 3]; 3]> = None;

    const ITERATIONS: usize = 4096;
    for _ in 0..ITERATIONS {
        // Sample 8 distinct candidates: 5 from the preferred (best-ratio)
        // half, 3 from the rest.
        let mut sample: Vec<usize> = Vec::with_capacity(8);
        let mut guard = 0;
        while sample.len() < 8 && guard < 64 {
            guard += 1;
            let idx = if sample.len() < 5 {
                order[rng.below(preferred.max(1))]
            } else {
                order[preferred + rng.below(order.len() - preferred)]
            };
            if !sample.contains(&idx) {
                sample.push(idx);
            }
        }
        if sample.len() < 8 {
            continue;
        }

        let rows: Vec<Vec<f64>> = sample
            .iter()
            .map(|&c| {
                let &(i, j, _, _) = &candidates[c];
                let (x1, y1) = (norm1[i][0], norm1[i][1]);
                let (x2, y2) = (norm2[j][0], norm2[j][1]);
                vec![x2 * x1, x2 * y1, x2, y2 * x1, y2 * y1, y2, x1, y1, 1.0]
            })
            .collect();
        let Some(f) = estimate_fundamental_matrix(&rows) else {
            continue;
        };

        let mut inliers: Vec<usize> = Vec::new();
        for (c, &(i, j, _, _)) in candidates.iter().enumerate() {
            if sampson_error(&f, &norm1[i], &norm2[j]) < threshold_sq {
                inliers.push(c);
            }
        }
        if inliers.len() > best_inliers.len() {
            best_inliers = inliers;
            best_f = Some(f);
        }
    }

    let Some(best_f) = best_f else {
        return Vec::new();
    };
    if best_inliers.len() < 8 {
        return Vec::new();
    }

    // Refine: least squares over all inliers of the best model.
    let rows: Vec<Vec<f64>> = best_inliers
        .iter()
        .map(|&c| {
            let &(i, j, _, _) = &candidates[c];
            let (x1, y1) = (norm1[i][0], norm1[i][1]);
            let (x2, y2) = (norm2[j][0], norm2[j][1]);
            vec![x2 * x1, x2 * y1, x2, y2 * x1, y2 * y1, y2, x1, y1, 1.0]
        })
        .collect();
    let f = estimate_fundamental_matrix(&rows).unwrap_or(best_f);

    // Final inlier pass with the refined matrix; report the Sampson error
    // converted back to pixel units.
    let mut verified = Vec::new();
    for &c in &best_inliers {
        let &(i, j, _, _) = &candidates[c];
        let e_norm = sampson_error(&f, &norm1[i], &norm2[j]);
        if e_norm < threshold_sq {
            verified.push(VerifiedMatch {
                keypoint_1: keypoints1[i],
                keypoint_2: keypoints2[j],
                reprojection_error: (e_norm.sqrt() / scale) as f32,
            });
        }
    }

    verified
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reconstruction::{
        FeatureExtractionResult, FeatureMatchResult, SfMSettings, VerifiedMatch,
    };

    /// Build a synthetic scene: 3 cameras observing 10 landmarks with known poses.
    fn synthetic_scene() -> (Vec<FeatureExtractionResult>, Vec<FeatureMatchResult>) {
        let focal = 50.0;
        let principal = [320.0, 240.0];
        // Camera 0: identity pose.
        let cam0 = PinholeCamera {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [0.0, 0.0, 0.0],
            focal,
            principal,
        };
        // Camera 1: translated 10 units along X.
        let cam1 = PinholeCamera {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [10.0, 0.0, 0.0],
            focal,
            principal,
        };
        // Camera 2: translated 5 units along X, 5 along Z.
        let cam2 = PinholeCamera {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [5.0, 0.0, 5.0],
            focal,
            principal,
        };
        let cameras = [cam0, cam1, cam2];
        let image_ids = ["img0", "img1", "img2"];

        // Generate 10 landmarks in front of all cameras.
        let mut landmarks: Vec<[f64; 3]> = Vec::new();
        for i in 0..10 {
            let x = 2.0 + (i as f64) * 0.5;
            let y = 1.0 + (i as f64) * 0.3;
            let z = 15.0 + (i as f64) * 0.2;
            landmarks.push([x, y, z]);
        }

        // Project landmarks into each camera and build feature results.
        let mut features: Vec<FeatureExtractionResult> = Vec::new();
        for (ci, cam) in cameras.iter().enumerate() {
            let mut keypoints = Vec::new();
            for lm in &landmarks {
                if let Some(proj) = cam.project(lm) {
                    keypoints.push([proj[0] as f32, proj[1] as f32]);
                }
            }
            // Create simple descriptors from keypoint positions.
            let descriptors: Vec<Vec<f32>> = keypoints
                .iter()
                .map(|kp| vec![kp[0], kp[1], 1.0, 0.0, 0.0, 0.0, 0.0, 0.0])
                .collect();
            features.push(FeatureExtractionResult {
                image_id: image_ids[ci].to_string(),
                feature_count: keypoints.len(),
                descriptors,
                keypoints,
            });
        }

        // Build matches between consecutive cameras.
        let mut matches: Vec<FeatureMatchResult> = Vec::new();
        for pair in [(0, 1), (1, 2), (0, 2)] {
            let (i, j) = pair;
            let mut verified = Vec::new();
            for landmark in &landmarks {
                if let (Some(p1), Some(p2)) =
                    (cameras[i].project(landmark), cameras[j].project(landmark))
                {
                    verified.push(VerifiedMatch {
                        keypoint_1: [p1[0] as f32, p1[1] as f32],
                        keypoint_2: [p2[0] as f32, p2[1] as f32],
                        reprojection_error: 0.0,
                    });
                }
            }
            matches.push(FeatureMatchResult {
                image_id_1: image_ids[i].to_string(),
                image_id_2: image_ids[j].to_string(),
                match_count: verified.len(),
                quality_score: verified.len() as f32 / landmarks.len() as f32,
                verified_matches: verified,
            });
        }

        (features, matches)
    }

    #[test]
    fn run_sfm_registers_all_cameras() {
        let (features, matches) = synthetic_scene();
        let settings = SfMSettings::default();
        let result = run_sfm(&features, &matches, &settings).unwrap();
        assert_eq!(result.registered_image_count, 3);
        assert_eq!(result.unregistered_image_count, 0);
        assert!(!result.landmarks.is_empty());
        assert!(result.total_reprojection_error >= 0.0);
    }

    #[test]
    fn run_sfm_rejects_empty_features() {
        let result = run_sfm(&[], &[], &SfMSettings::default());
        assert!(result.is_err());
    }

    #[test]
    fn run_sfm_rejects_empty_matches() {
        let (features, _) = synthetic_scene();
        let result = run_sfm(&features, &[], &SfMSettings::default());
        assert!(result.is_err());
    }

    #[test]
    fn run_sfm_components_are_connected() {
        let (features, matches) = synthetic_scene();
        let result = run_sfm(&features, &matches, &SfMSettings::default()).unwrap();
        // All 3 cameras should be in one component since they share landmarks.
        assert_eq!(result.components.len(), 1);
        assert_eq!(result.components[0].len(), 3);
    }
}
