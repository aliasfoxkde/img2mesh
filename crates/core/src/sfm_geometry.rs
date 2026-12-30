//! Genuine sparse Structure-from-Motion numerical core.
//!
//! This module provides the geometric primitives used by [`crate::sfm`]:
//! - [`PinholeCamera`]: pinhole camera model with world→camera extrinsics.
//! - [`triangulate`]: non-linear ray-intersection triangulation of a point seen by
//!   two or more cameras.
//! - [`solve_pnp`]: perspective-n-point camera pose estimation (6-DoF).
//! - [`relative_pose_two_view`]: two-view relative pose from 2D–2D correspondences
//!   via symmetric (Sampson) epipolar error.
//! - [`bundle_adjust`]: bundle adjustment refining camera poses and landmark
//!   positions by Levenberg–Marquardt on reprojection error.
//!
//! Optimizers use central-difference Jacobians, which is exact enough for the
//! small problems SfM registration deals with and avoids error-prone hand-derived
//! rotation Jacobians. Sparse/Schur bundle adjustment and analytic Jacobians are
//! recorded as planned performance work.

use crate::geospatial::solve_linear_system;

/// A pinhole camera with world→camera extrinsics and intrinsics.
///
/// A world point `X` maps to the camera frame as `x_c = R * X + t` and projects to
/// the image as `u = f * x_c.x / x_c.z + cx`, `v = f * x_c.y / x_c.z + cy`. The
/// camera looks down the positive `z` axis of its frame, so a point is only
/// visible when `x_c.z > 0`.
#[derive(Debug, Clone, PartialEq)]
pub struct PinholeCamera {
    /// Rotation matrix (3×3, row-major), world→camera.
    pub rotation: [[f64; 3]; 3],
    /// Translation vector (world→camera).
    pub translation: [f64; 3],
    /// Focal length in pixels.
    pub focal: f64,
    /// Principal point `[cx, cy]` in pixels.
    pub principal: [f64; 2],
}

impl PinholeCamera {
    /// Build a camera from row-major rotation entries.
    pub fn new(rotation: [f64; 9], translation: [f64; 3], focal: f64, principal: [f64; 2]) -> Self {
        Self {
            rotation: [
                [rotation[0], rotation[1], rotation[2]],
                [rotation[3], rotation[4], rotation[5]],
                [rotation[6], rotation[7], rotation[8]],
            ],
            translation,
            focal,
            principal,
        }
    }

    /// Project a world point to image coordinates, or `None` if behind the camera.
    pub fn project(&self, point: &[f64; 3]) -> Option<[f64; 2]> {
        let r = &self.rotation;
        let t = &self.translation;
        let xc = [
            r[0][0] * point[0] + r[0][1] * point[1] + r[0][2] * point[2] + t[0],
            r[1][0] * point[0] + r[1][1] * point[1] + r[1][2] * point[2] + t[1],
            r[2][0] * point[0] + r[2][1] * point[1] + r[2][2] * point[2] + t[2],
        ];
        if xc[2] <= 1e-9 {
            return None;
        }
        Some([
            self.focal * xc[0] / xc[2] + self.principal[0],
            self.focal * xc[1] / xc[2] + self.principal[1],
        ])
    }

    /// Reprojection error (Euclidean distance) between projection and observation.
    pub fn reprojection_error(&self, point: &[f64; 3], observed: &[f64; 2]) -> f64 {
        match self.project(point) {
            Some(p) => {
                let du = p[0] - observed[0];
                let dv = p[1] - observed[1];
                (du * du + dv * dv).sqrt()
            }
            None => f64::INFINITY,
        }
    }
}

/// Convert an axis-angle vector (Rodrigues) to a rotation matrix.
pub fn axis_angle_to_matrix(angle: &[f64; 3]) -> [[f64; 3]; 3] {
    let theta = (angle[0] * angle[0] + angle[1] * angle[1] + angle[2] * angle[2]).sqrt();
    if theta < 1e-12 {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    }
    let (sx, sy, sz) = (angle[0] / theta, angle[1] / theta, angle[2] / theta);
    let c = theta.cos();
    let s = theta.sin();
    let t = 1.0 - c;
    [
        [c + sx * sx * t, sx * sy * t - sz * s, sx * sz * t + sy * s],
        [sy * sx * t + sz * s, c + sy * sy * t, sy * sz * t - sx * s],
        [sz * sx * t - sy * s, sz * sy * t + sx * s, c + sz * sz * t],
    ]
}

/// Convert a rotation matrix to an axis-angle vector (Rodrigues inverse).
pub fn matrix_to_axis_angle(matrix: &[[f64; 3]; 3]) -> [f64; 3] {
    let trace = matrix[0][0] + matrix[1][1] + matrix[2][2];
    let cos_theta = ((trace - 1.0) / 2.0).clamp(-1.0, 1.0);
    let theta = cos_theta.acos();
    if theta < 1e-9 {
        return [0.0, 0.0, 0.0];
    }
    if theta > std::f64::consts::PI - 1e-6 {
        // Near π: recover the axis from the symmetric part.
        let xx = ((matrix[0][0] + 1.0) / 2.0).max(0.0).sqrt();
        let yy = ((matrix[1][1] + 1.0) / 2.0).max(0.0).sqrt();
        let zz = ((matrix[2][2] + 1.0) / 2.0).max(0.0).sqrt();
        let norm = (xx * xx + yy * yy + zz * zz).sqrt();
        if norm < 1e-12 {
            return [0.0, 0.0, theta];
        }
        return [theta * xx / norm, theta * yy / norm, theta * zz / norm];
    }
    let scale = theta / (2.0 * theta.sin());
    [
        scale * (matrix[2][1] - matrix[1][2]),
        scale * (matrix[0][2] - matrix[2][0]),
        scale * (matrix[1][0] - matrix[0][1]),
    ]
}

/// Central-difference Jacobian of a residual vector w.r.t. a parameter vector.
///
/// Returns `J[i][k] = ∂r_i / ∂x_k`.
pub fn numerical_jacobian(
    residual: &dyn Fn(&[f64]) -> Vec<f64>,
    params: &[f64],
    step: f64,
) -> Vec<Vec<f64>> {
    let base = residual(params);
    let mut jacobian = vec![vec![0.0; params.len()]; base.len()];
    for k in 0..params.len() {
        let mut plus = params.to_vec();
        let mut minus = params.to_vec();
        plus[k] += step;
        minus[k] -= step;
        let rp = residual(&plus);
        let rm = residual(&minus);
        for i in 0..base.len() {
            jacobian[i][k] = (rp[i] - rm[i]) / (2.0 * step);
        }
    }
    jacobian
}

/// Solve the damped normal equations `(JᵀJ + λ·diag(JᵀJ)) δ = -Jᵀr`.
fn gauss_newton_step(
    jacobian: &[Vec<f64>],
    residual: &[f64],
    damping: f64,
) -> Result<Vec<f64>, String> {
    let num_params = jacobian[0].len();
    let mut jtj = vec![vec![0.0; num_params]; num_params];
    let mut jtr = vec![0.0; num_params];
    for i in 0..num_params {
        for j in i..num_params {
            let mut sum = 0.0;
            for row in jacobian.iter() {
                sum += row[i] * row[j];
            }
            jtj[i][j] = sum;
            jtj[j][i] = sum;
        }
        let mut sum = 0.0;
        for (row, r) in jacobian.iter().zip(residual) {
            sum += row[i] * r;
        }
        jtr[i] = -sum;
    }
    for (i, row) in jtj.iter_mut().enumerate() {
        let scale = row[i].abs().max(1e-9);
        row[i] += damping * scale;
    }
    solve_linear_system(jtj, jtr)
}

/// Triangulate a 3D point observed by two or more cameras by non-linear
/// ray intersection (minimizing reprojection error).
///
/// Returns `None` when fewer than two views are provided, when the rays are
/// (near-)parallel, or when the optimization fails to converge to a point in
/// front of every camera.
pub fn triangulate(views: &[(PinholeCamera, [f64; 2])]) -> Option<[f64; 3]> {
    if views.len() < 2 {
        return None;
    }

    // Initial guess: midpoint of the closest points on the viewing rays.
    let mut origin_sum = [0.0; 3];
    let mut dir_sum = [0.0; 3];
    for (camera, obs) in views {
        let (origin, dir) = ray(camera, obs)?;
        for k in 0..3 {
            origin_sum[k] += origin[k];
            dir_sum[k] += dir[k];
        }
    }
    let n = views.len() as f64;
    let avg_origin = [origin_sum[0] / n, origin_sum[1] / n, origin_sum[2] / n];
    let avg_dir = [dir_sum[0] / n, dir_sum[1] / n, dir_sum[2] / n];
    let dir_norm =
        (avg_dir[0] * avg_dir[0] + avg_dir[1] * avg_dir[1] + avg_dir[2] * avg_dir[2]).sqrt();
    if dir_norm < 1e-9 {
        return None;
    }
    let mut point = [
        avg_origin[0] + avg_dir[0] / dir_norm,
        avg_origin[1] + avg_dir[1] / dir_norm,
        avg_origin[2] + avg_dir[2] / dir_norm,
    ];

    let residual = |p: &[f64]| -> Vec<f64> {
        let mut out = Vec::with_capacity(views.len() * 2);
        for (camera, obs) in views {
            match camera.project(&[p[0], p[1], p[2]]) {
                Some(proj) => {
                    out.push(proj[0] - obs[0]);
                    out.push(proj[1] - obs[1]);
                }
                None => {
                    out.push(f64::MAX);
                    out.push(f64::MAX);
                }
            }
        }
        out
    };

    let mut lambda = 1e-3;
    for _ in 0..50 {
        let r = residual(&point);
        if r.iter().any(|v| v.is_infinite() || v.is_nan()) {
            return None;
        }
        let cost: f64 = r.iter().map(|v| v * v).sum();
        let jacobian = numerical_jacobian(&residual, &point, 1e-6);
        let Ok(delta) = gauss_newton_step(&jacobian, &r, lambda) else {
            lambda *= 10.0;
            if lambda > 1e6 {
                return None;
            }
            continue;
        };
        let mut candidate = [
            point[0] + delta[0],
            point[1] + delta[1],
            point[2] + delta[2],
        ];
        // Keep the point in front of every camera.
        for (camera, _) in views {
            let r = &camera.rotation;
            let t = &camera.translation;
            let z = r[2][0] * candidate[0] + r[2][1] * candidate[1] + r[2][2] * candidate[2] + t[2];
            if z <= 1e-6 {
                candidate[2] += (1e-6 - z).max(0.0);
            }
        }
        let rc = residual(&candidate);
        if rc.iter().any(|v| v.is_infinite() || v.is_nan()) {
            lambda *= 10.0;
            if lambda > 1e6 {
                return None;
            }
            continue;
        }
        let cost_c: f64 = rc.iter().map(|v| v * v).sum();
        if cost_c < cost {
            let moved = (cost - cost_c).max(cost * 1e-12);
            point = candidate;
            lambda = (lambda * 0.5).max(1e-9);
            if moved < 1e-12 {
                break;
            }
        } else {
            lambda *= 10.0;
            if lambda > 1e6 {
                return None;
            }
        }
    }

    // Accept only if the point is in front of every camera and reprojection is tight.
    for (camera, obs) in views {
        camera.project(&point)?;
        if camera.reprojection_error(&point, obs) > 1.0 {
            return None;
        }
    }
    Some(point)
}

/// Compute the camera-center origin and unit viewing direction of a ray through
/// an observed image point.
fn ray(camera: &PinholeCamera, obs: &[f64; 2]) -> Option<([f64; 3], [f64; 3])> {
    // Camera center in world coordinates: C = -Rᵀ t.
    let r = &camera.rotation;
    let t = &camera.translation;
    let origin = [
        -(r[0][0] * t[0] + r[1][0] * t[1] + r[2][0] * t[2]),
        -(r[0][1] * t[0] + r[1][1] * t[1] + r[2][1] * t[2]),
        -(r[0][2] * t[0] + r[1][2] * t[1] + r[2][2] * t[2]),
    ];
    // Direction in camera frame for the observed pixel, then back to world.
    let x = (obs[0] - camera.principal[0]) / camera.focal;
    let y = (obs[1] - camera.principal[1]) / camera.focal;
    let dir_cam = [x, y, 1.0];
    let dir = [
        r[0][0] * dir_cam[0] + r[1][0] * dir_cam[1] + r[2][0] * dir_cam[2],
        r[0][1] * dir_cam[0] + r[1][1] * dir_cam[1] + r[2][1] * dir_cam[2],
        r[0][2] * dir_cam[0] + r[1][2] * dir_cam[1] + r[2][2] * dir_cam[2],
    ];
    let norm = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if norm < 1e-12 {
        return None;
    }
    Some((origin, [dir[0] / norm, dir[1] / norm, dir[2] / norm]))
}

/// Estimate a camera pose (rotation + translation) from 3D–2D correspondences
/// using iterative non-linear least squares (perspective-n-point).
///
/// `init_rotation` and `init_translation` seed the optimization; for incremental
/// SfM these come from the pose of a matched, already-registered camera.
pub fn solve_pnp(
    points_3d: &[[f64; 3]],
    points_2d: &[[f64; 2]],
    focal: f64,
    principal: [f64; 2],
    init_rotation: &[[f64; 3]; 3],
    init_translation: &[f64; 3],
    max_iterations: usize,
) -> Result<PinholeCamera, String> {
    if points_3d.len() < 3 || points_3d.len() != points_2d.len() {
        return Err("PnP needs at least three 3D–2D correspondences".to_string());
    }

    let mut params = matrix_to_axis_angle(init_rotation).to_vec();
    params.extend_from_slice(init_translation);

    let residual = |p: &[f64]| -> Vec<f64> {
        let rotation = axis_angle_to_matrix(&[p[0], p[1], p[2]]);
        let translation = [p[3], p[4], p[5]];
        let mut out = Vec::with_capacity(points_3d.len() * 2);
        for (x3, x2) in points_3d.iter().zip(points_2d) {
            let r = &rotation;
            let t = &translation;
            let xc = [
                r[0][0] * x3[0] + r[0][1] * x3[1] + r[0][2] * x3[2] + t[0],
                r[1][0] * x3[0] + r[1][1] * x3[1] + r[1][2] * x3[2] + t[1],
                r[2][0] * x3[0] + r[2][1] * x3[1] + r[2][2] * x3[2] + t[2],
            ];
            if xc[2] <= 1e-9 {
                out.push(f64::MAX);
                out.push(f64::MAX);
            } else {
                out.push(focal * xc[0] / xc[2] + principal[0] - x2[0]);
                out.push(focal * xc[1] / xc[2] + principal[1] - x2[1]);
            }
        }
        out
    };

    let mut lambda = 1e-3;
    let mut best_cost = f64::INFINITY;
    let mut best_params = params.clone();
    for _ in 0..max_iterations.max(1) {
        let r = residual(&params);
        if r.iter().any(|v| v.is_infinite() || v.is_nan()) {
            lambda *= 10.0;
            if lambda > 1e8 {
                break;
            }
            continue;
        }
        let cost: f64 = r.iter().map(|v| v * v).sum();
        if cost < best_cost {
            best_cost = cost;
            best_params = params.clone();
        }
        let jacobian = numerical_jacobian(&residual, &params, 1e-6);
        let Ok(delta) = gauss_newton_step(&jacobian, &r, lambda) else {
            lambda *= 10.0;
            if lambda > 1e8 {
                break;
            }
            continue;
        };
        let mut candidate = params.clone();
        for k in 0..6 {
            candidate[k] += delta[k];
        }
        let rc = residual(&candidate);
        if rc.iter().any(|v| v.is_infinite() || v.is_nan()) {
            lambda *= 10.0;
            if lambda > 1e8 {
                break;
            }
            continue;
        }
        let cost_c: f64 = rc.iter().map(|v| v * v).sum();
        if cost_c < cost {
            params = candidate;
            lambda = (lambda * 0.5).max(1e-9);
            if (cost - cost_c).max(cost * 1e-12) < 1e-10 {
                break;
            }
        } else {
            lambda *= 10.0;
            if lambda > 1e8 {
                break;
            }
        }
    }

    let rotation = axis_angle_to_matrix(&[best_params[0], best_params[1], best_params[2]]);
    let translation = [best_params[3], best_params[4], best_params[5]];
    Ok(PinholeCamera {
        rotation,
        translation,
        focal,
        principal,
    })
}

/// Estimate the relative pose (rotation + unit translation direction) between two
/// views from 2D–2D correspondences by minimizing the symmetric (Sampson)
/// epipolar error.
///
/// The translation is only recoverable up to scale in monocular two-view
/// geometry, so the result is a unit direction. Returns `None` when fewer than
/// five correspondences are given or no initialization converges.
pub fn relative_pose_two_view(
    correspondences: &[([f64; 2], [f64; 2])],
    focal: f64,
    principal: [f64; 2],
    max_iterations: usize,
) -> Option<([[f64; 3]; 3], [f64; 3])> {
    if correspondences.len() < 5 {
        return None;
    }

    // Normalized image coordinates.
    let normalize = |obs: &[f64; 2]| -> [f64; 3] {
        [
            (obs[0] - principal[0]) / focal,
            (obs[1] - principal[1]) / focal,
            1.0,
        ]
    };
    let normalized: Vec<([f64; 3], [f64; 3])> = correspondences
        .iter()
        .map(|(a, b)| (normalize(a), normalize(b)))
        .collect();

    // Sampson residual for one correspondence given E = [t]ₓ R.
    let sampson = |params: &[f64]| -> Vec<f64> {
        let rotation = axis_angle_to_matrix(&[params[0], params[1], params[2]]);
        let theta = params[3];
        let phi = params[4];
        let t = [
            theta.sin() * phi.cos(),
            theta.sin() * phi.sin(),
            theta.cos(),
        ];
        // Skew-symmetric [t]ₓ.
        let tx = [[0.0, -t[2], t[1]], [t[2], 0.0, -t[0]], [-t[1], t[0], 0.0]];
        // E = tx * rotation.
        let mut e = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                let mut sum = 0.0;
                for k in 0..3 {
                    sum += tx[i][k] * rotation[k][j];
                }
                e[i][j] = sum;
            }
        }
        let mut out = Vec::with_capacity(normalized.len());
        for (x, xp) in &normalized {
            // l' = E x, l = Eᵀ x'.
            let lp = [
                e[0][0] * x[0] + e[0][1] * x[1] + e[0][2] * x[2],
                e[1][0] * x[0] + e[1][1] * x[1] + e[1][2] * x[2],
                e[2][0] * x[0] + e[2][1] * x[1] + e[2][2] * x[2],
            ];
            let l = [
                e[0][0] * xp[0] + e[1][0] * xp[1] + e[2][0] * xp[2],
                e[0][1] * xp[0] + e[1][1] * xp[1] + e[2][1] * xp[2],
                e[0][2] * xp[0] + e[1][2] * xp[1] + e[2][2] * xp[2],
            ];
            let num = xp[0] * lp[0] + xp[1] * lp[1] + xp[2] * lp[2];
            let denom = (lp[0] * lp[0] + lp[1] * lp[1] + l[0] * l[0] + l[1] * l[1]).max(1e-12);
            out.push(num / denom.sqrt());
        }
        out
    };

    // Try several translation-direction initializations and keep the best.
    let inits: [[f64; 5]; 6] = [
        [0.0, 0.0, 0.0, std::f64::consts::FRAC_PI_2, 0.0],
        [
            0.0,
            0.0,
            0.0,
            std::f64::consts::FRAC_PI_2,
            std::f64::consts::PI,
        ],
        [
            0.0,
            0.0,
            0.0,
            std::f64::consts::FRAC_PI_2,
            std::f64::consts::FRAC_PI_2,
        ],
        [
            0.0,
            0.0,
            0.0,
            std::f64::consts::FRAC_PI_2,
            -std::f64::consts::FRAC_PI_2,
        ],
        [0.0, 0.0, 0.0, 0.3, 0.0],
        [0.0, 0.0, 0.0, std::f64::consts::PI - 0.3, 0.0],
    ];

    let mut best: Option<([[f64; 3]; 3], [f64; 3], f64)> = None;
    for init in inits {
        let mut params = init;
        let mut lambda = 1e-2;
        for _ in 0..max_iterations.max(1) {
            let r = sampson(&params);
            if r.iter().any(|v| v.is_nan() || v.is_infinite()) {
                break;
            }
            let cost: f64 = r.iter().map(|v| v * v).sum();
            let jacobian = numerical_jacobian(&sampson, &params, 1e-6);
            let Ok(delta) = gauss_newton_step(&jacobian, &r, lambda) else {
                break;
            };
            let mut candidate = params;
            for k in 0..5 {
                candidate[k] += delta[k];
            }
            // Keep the polar angle in a valid range.
            candidate[3] = candidate[3].clamp(1e-3, std::f64::consts::PI - 1e-3);
            let rc = sampson(&candidate);
            if rc.iter().any(|v| v.is_nan() || v.is_infinite()) {
                lambda *= 10.0;
                if lambda > 1e8 {
                    break;
                }
                continue;
            }
            let cost_c: f64 = rc.iter().map(|v| v * v).sum();
            if cost_c < cost {
                params = candidate;
                lambda = (lambda * 0.5).max(1e-9);
                if (cost - cost_c).max(cost * 1e-12) < 1e-12 {
                    break;
                }
            } else {
                lambda *= 10.0;
                if lambda > 1e8 {
                    break;
                }
            }
        }
        let r = sampson(&params);
        let cost: f64 = r.iter().map(|v| v * v).sum();
        if best.as_ref().is_none_or(|(_, _, b)| cost < *b) {
            let rotation = axis_angle_to_matrix(&[params[0], params[1], params[2]]);
            let t = [
                params[3].sin() * params[4].cos(),
                params[3].sin() * params[4].sin(),
                params[3].cos(),
            ];
            best = Some((rotation, t, cost));
        }
    }

    best.map(|(rotation, t, _)| (rotation, t))
}

/// A camera in bundle-adjustment form (pose + intrinsics).
#[derive(Debug, Clone, PartialEq)]
pub struct BaCamera {
    /// World→camera rotation.
    pub rotation: [[f64; 3]; 3],
    /// World→camera translation.
    pub translation: [f64; 3],
    /// Focal length in pixels.
    pub focal: f64,
    /// Principal point `[cx, cy]`.
    pub principal: [f64; 2],
}

/// A 2D observation of a landmark in a camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BaObservation {
    /// Index of the observing camera.
    pub camera: usize,
    /// Index of the observed landmark.
    pub landmark: usize,
    /// Observed image coordinates.
    pub point: [f64; 2],
}

impl BaCamera {
    /// Project a world point to image coordinates, or `None` if behind the camera.
    pub fn project(&self, point: &[f64; 3]) -> Option<[f64; 2]> {
        let r = &self.rotation;
        let t = &self.translation;
        let xc = [
            r[0][0] * point[0] + r[0][1] * point[1] + r[0][2] * point[2] + t[0],
            r[1][0] * point[0] + r[1][1] * point[1] + r[1][2] * point[2] + t[1],
            r[2][0] * point[0] + r[2][1] * point[1] + r[2][2] * point[2] + t[2],
        ];
        if xc[2] <= 1e-9 {
            return None;
        }
        Some([
            self.focal * xc[0] / xc[2] + self.principal[0],
            self.focal * xc[1] / xc[2] + self.principal[1],
        ])
    }
}

/// Result of bundle adjustment.
#[derive(Debug, Clone, PartialEq)]
pub struct BundleAdjustmentResult {
    /// Refined cameras.
    pub cameras: Vec<BaCamera>,
    /// Refined landmark positions.
    pub landmarks: Vec<[f64; 3]>,
    /// Number of iterations performed.
    pub iterations: usize,
    /// Mean reprojection error after refinement (pixels).
    pub mean_reprojection_error: f64,
}

/// Refine camera poses and landmark positions by minimizing reprojection error
/// over all observations (bundle adjustment, Levenberg–Marquardt).
///
/// Cameras with no observations are left unchanged. Landmarks with no
/// observations are left unchanged. The parameter vector packs each camera as
/// axis-angle (3) + translation (3) and each landmark as (x, y, z).
pub fn bundle_adjust(
    cameras: &[BaCamera],
    landmarks: &[[f64; 3]],
    observations: &[BaObservation],
    max_iterations: usize,
) -> Result<BundleAdjustmentResult, String> {
    if cameras.is_empty() {
        return Err("Bundle adjustment needs at least one camera".to_string());
    }
    if observations.is_empty() {
        return Err("Bundle adjustment needs at least one observation".to_string());
    }

    let num_cameras = cameras.len();
    let num_landmarks = landmarks.len();
    let mut params: Vec<f64> = Vec::with_capacity(num_cameras * 6 + num_landmarks * 3);
    for camera in cameras {
        params.extend_from_slice(&matrix_to_axis_angle(&camera.rotation));
        params.extend_from_slice(&camera.translation);
    }
    for landmark in landmarks {
        params.extend_from_slice(landmark);
    }

    let residual = |p: &[f64]| -> Vec<f64> {
        let mut out = Vec::with_capacity(observations.len() * 2);
        for obs in observations {
            let cam_offset = obs.camera * 6;
            let rotation =
                axis_angle_to_matrix(&[p[cam_offset], p[cam_offset + 1], p[cam_offset + 2]]);
            let translation = [p[cam_offset + 3], p[cam_offset + 4], p[cam_offset + 5]];
            let lm_offset = num_cameras * 6 + obs.landmark * 3;
            let point = [p[lm_offset], p[lm_offset + 1], p[lm_offset + 2]];
            let r = &rotation;
            let t = &translation;
            let xc = [
                r[0][0] * point[0] + r[0][1] * point[1] + r[0][2] * point[2] + t[0],
                r[1][0] * point[0] + r[1][1] * point[1] + r[1][2] * point[2] + t[1],
                r[2][0] * point[0] + r[2][1] * point[1] + r[2][2] * point[2] + t[2],
            ];
            let focal = cameras[obs.camera].focal;
            let principal = cameras[obs.camera].principal;
            if xc[2] <= 1e-9 {
                out.push(f64::MAX);
                out.push(f64::MAX);
            } else {
                out.push(focal * xc[0] / xc[2] + principal[0] - obs.point[0]);
                out.push(focal * xc[1] / xc[2] + principal[1] - obs.point[1]);
            }
        }
        out
    };

    let initial_cost: f64 = {
        let r = residual(&params);
        r.iter().map(|v| v * v).sum()
    };
    let mut best_cost = initial_cost;
    let mut best_params = params.clone();
    let mut lambda = 1.0;
    let mut iterations = 0;
    for _ in 0..max_iterations.max(1) {
        iterations += 1;
        let r = residual(&params);
        if r.iter().any(|v| v.is_infinite() || v.is_nan()) {
            lambda *= 10.0;
            if lambda > 1e8 {
                break;
            }
            continue;
        }
        let cost: f64 = r.iter().map(|v| v * v).sum();
        if cost < best_cost {
            best_cost = cost;
            best_params = params.clone();
        }
        let jacobian = numerical_jacobian(&residual, &params, 1e-6);
        let Ok(delta) = gauss_newton_step(&jacobian, &r, lambda) else {
            lambda *= 10.0;
            if lambda > 1e8 {
                break;
            }
            continue;
        };
        let mut candidate = params.clone();
        for k in 0..candidate.len() {
            candidate[k] += delta[k];
        }
        let rc = residual(&candidate);
        if rc.iter().any(|v| v.is_infinite() || v.is_nan()) {
            lambda *= 10.0;
            if lambda > 1e8 {
                break;
            }
            continue;
        }
        let cost_c: f64 = rc.iter().map(|v| v * v).sum();
        if cost_c < cost {
            params = candidate;
            lambda = (lambda * 0.3).max(1e-9);
            if (cost - cost_c).max(cost * 1e-10) < 1e-10 {
                break;
            }
        } else {
            lambda *= 10.0;
            if lambda > 1e8 {
                break;
            }
        }
    }

    let mut refined_cameras = Vec::with_capacity(num_cameras);
    for (i, camera) in cameras.iter().enumerate() {
        let offset = i * 6;
        let rotation = axis_angle_to_matrix(&[
            best_params[offset],
            best_params[offset + 1],
            best_params[offset + 2],
        ]);
        let translation = [
            best_params[offset + 3],
            best_params[offset + 4],
            best_params[offset + 5],
        ];
        refined_cameras.push(BaCamera {
            rotation,
            translation,
            focal: camera.focal,
            principal: camera.principal,
        });
    }
    let mut refined_landmarks = Vec::with_capacity(num_landmarks);
    for j in 0..num_landmarks {
        let offset = num_cameras * 6 + j * 3;
        refined_landmarks.push([
            best_params[offset],
            best_params[offset + 1],
            best_params[offset + 2],
        ]);
    }

    // Mean reprojection error over observations using refined parameters.
    let mut total = 0.0;
    let mut count = 0;
    for obs in observations {
        let camera = &refined_cameras[obs.camera];
        let point = &refined_landmarks[obs.landmark];
        if let Some(proj) = camera.project(point) {
            let du = proj[0] - obs.point[0];
            let dv = proj[1] - obs.point[1];
            total += (du * du + dv * dv).sqrt();
            count += 1;
        }
    }
    let mean = if count > 0 { total / count as f64 } else { 0.0 };

    Ok(BundleAdjustmentResult {
        cameras: refined_cameras,
        landmarks: refined_landmarks,
        iterations,
        mean_reprojection_error: mean,
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Camera looking down +Z with rotation = identity, centered at `center`.
    fn camera_at(center: [f64; 3], focal: f64, principal: [f64; 2]) -> PinholeCamera {
        PinholeCamera {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [-center[0], -center[1], -center[2]],
            focal,
            principal,
        }
    }

    fn identity() -> [[f64; 3]; 3] {
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    }

    #[test]
    fn axis_angle_round_trip() {
        for angle in [
            [0.0, 0.0, 0.0],
            [0.1, 0.2, 0.3],
            [0.0, 0.0, std::f64::consts::FRAC_PI_2],
            [0.5, -0.3, 0.8],
        ] {
            let m = axis_angle_to_matrix(&angle);
            let back = matrix_to_axis_angle(&m);
            let m2 = axis_angle_to_matrix(&back);
            for i in 0..3 {
                for j in 0..3 {
                    assert!(
                        (m[i][j] - m2[i][j]).abs() < 1e-9,
                        "round trip failed for {angle:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn rotation_matrix_is_orthonormal() {
        let m = axis_angle_to_matrix(&[0.3, -0.7, 1.1]);
        // R Rᵀ = I.
        for i in 0..3 {
            for j in 0..3 {
                let mut dot = 0.0;
                for k in 0..3 {
                    dot += m[i][k] * m[j][k];
                }
                let expected = if i == j { 1.0 } else { 0.0 };
                assert!((dot - expected).abs() < 1e-12);
            }
        }
        // det = +1.
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        assert!((det - 1.0).abs() < 1e-12);
    }

    #[test]
    fn projection_matches_pinhole_model() {
        let cam = camera_at([0.0, 0.0, -5.0], 100.0, [32.0, 32.0]);
        // Point at origin: x_c = (0, 0, 5), projects to principal point.
        let p = cam.project(&[0.0, 0.0, 0.0]).unwrap();
        assert!((p[0] - 32.0).abs() < 1e-9);
        assert!((p[1] - 32.0).abs() < 1e-9);
        // Point offset by (1, 2, 0): x_c = (1, 2, 5).
        let p = cam.project(&[1.0, 2.0, 0.0]).unwrap();
        assert!((p[0] - (100.0 * 1.0 / 5.0 + 32.0)).abs() < 1e-9);
        assert!((p[1] - (100.0 * 2.0 / 5.0 + 32.0)).abs() < 1e-9);
        // Point behind the camera is not visible.
        assert!(cam.project(&[0.0, 0.0, -10.0]).is_none());
    }

    #[test]
    fn triangulation_recovers_known_point() {
        let focal = 100.0;
        let principal = [32.0, 32.0];
        let cam0 = camera_at([0.0, 0.0, -5.0], focal, principal);
        let cam1 = camera_at([2.0, 0.0, -5.0], focal, principal);
        let truth = [1.0, 0.5, 0.0];
        let obs0 = cam0.project(&truth).unwrap();
        let obs1 = cam1.project(&truth).unwrap();
        let recovered = triangulate(&[(cam0, obs0), (cam1, obs1)]).unwrap();
        for k in 0..3 {
            assert!(
                (recovered[k] - truth[k]).abs() < 1e-4,
                "triangulation off: {recovered:?} vs {truth:?}"
            );
        }
    }

    #[test]
    fn triangulation_rejects_parallel_rays() {
        let focal = 100.0;
        let principal = [32.0, 32.0];
        // Two cameras at the same center observing the same pixel: parallel rays.
        let cam0 = camera_at([0.0, 0.0, -5.0], focal, principal);
        let cam1 = camera_at([0.0, 0.0, -5.0], focal, principal);
        let obs = cam0.project(&[1.0, 1.0, 0.0]).unwrap();
        assert!(triangulate(&[(cam0, obs), (cam1, obs)]).is_none());
    }

    #[test]
    fn pnp_recovers_known_pose() {
        let focal = 100.0;
        let principal = [32.0, 32.0];
        // True camera: small rotation + translation from identity.
        let true_angle = [0.05, -0.03, 0.02];
        let true_rotation = axis_angle_to_matrix(&true_angle);
        let true_translation = [0.1, 0.05, 5.0];
        let true_cam = PinholeCamera {
            rotation: true_rotation,
            translation: true_translation,
            focal,
            principal,
        };
        let points_3d = [
            [0.5, 0.3, 0.0],
            [-0.4, 0.6, 0.2],
            [0.2, -0.5, -0.1],
            [0.7, 0.1, 0.3],
            [-0.1, -0.2, 0.4],
        ];
        let points_2d: Vec<[f64; 2]> = points_3d
            .iter()
            .map(|p| true_cam.project(p).unwrap())
            .collect();
        // Initialize from identity pose (close to truth).
        let solved = solve_pnp(
            &points_3d,
            &points_2d,
            focal,
            principal,
            &identity(),
            &[0.0, 0.0, 5.0],
            100,
        )
        .unwrap();
        for k in 0..3 {
            for j in 0..3 {
                assert!(
                    (solved.rotation[k][j] - true_rotation[k][j]).abs() < 1e-3,
                    "PnP rotation off"
                );
            }
            assert!(
                (solved.translation[k] - true_translation[k]).abs() < 1e-3,
                "PnP translation off: {:?} vs {:?}",
                solved.translation,
                true_translation
            );
        }
    }

    #[test]
    fn two_view_recovers_relative_pose() {
        let focal = 100.0;
        let principal = [32.0, 32.0];
        // Frontal-parallel cameras with a lateral (X) baseline.
        let cam0 = camera_at([0.0, 0.0, -5.0], focal, principal);
        let cam1 = camera_at([1.5, 0.0, -5.0], focal, principal);
        // Relative pose: R = I, t direction = cam1_center - cam0_center = (+1.5,0,0)
        // → world→camera translation direction is (-1, 0, 0) (up to sign).
        let points = [
            [0.5, 0.3, 0.0],
            [-0.4, 0.6, 0.2],
            [0.2, -0.5, -0.1],
            [0.7, 0.1, 0.3],
            [-0.1, -0.2, 0.4],
            [0.3, 0.4, -0.2],
            [-0.6, 0.1, 0.1],
        ];
        let correspondences: Vec<([f64; 2], [f64; 2])> = points
            .iter()
            .map(|p| (cam0.project(p).unwrap(), cam1.project(p).unwrap()))
            .collect();
        let (rotation, t) =
            relative_pose_two_view(&correspondences, focal, principal, 200).unwrap();
        // Rotation should be identity.
        for i in 0..3 {
            for j in 0..3 {
                let expected = if i == j { 1.0 } else { 0.0 };
                assert!(
                    (rotation[i][j] - expected).abs() < 1e-3,
                    "two-view rotation off: {rotation:?}"
                );
            }
        }
        // Translation direction should be ±X.
        assert!(
            (t[1].abs() < 1e-3) && (t[2].abs() < 1e-3) && t[0].abs() > 0.99,
            "two-view translation off: {t:?}"
        );
    }

    #[test]
    fn bundle_adjustment_refines_noisy_scene() {
        let focal = 100.0;
        let principal = [32.0, 32.0];
        let cameras = [
            camera_at([0.0, 0.0, -5.0], focal, principal),
            camera_at([1.5, 0.0, -5.0], focal, principal),
            camera_at([3.0, 0.0, -5.0], focal, principal),
        ];
        let landmarks = vec![
            [0.5, 0.3, 0.0],
            [-0.4, 0.6, 0.2],
            [0.2, -0.5, -0.1],
            [0.7, 0.1, 0.3],
        ];
        // Deterministic pseudo-noise.
        let noise = |i: usize, j: usize| -> f64 {
            let v = ((i * 73 + j * 151) % 100) as f64 / 100.0 - 0.5;
            v * 0.02
        };
        let mut observations = Vec::new();
        for (li, landmark) in landmarks.iter().enumerate() {
            for (ci, cam) in cameras.iter().enumerate() {
                let proj = cam.project(landmark).unwrap();
                observations.push(BaObservation {
                    camera: ci,
                    landmark: li,
                    point: [proj[0] + noise(li, ci), proj[1] + noise(li, ci + 1)],
                });
            }
        }
        let ba_cameras: Vec<BaCamera> = cameras
            .iter()
            .map(|c| BaCamera {
                rotation: c.rotation,
                translation: c.translation,
                focal: c.focal,
                principal: c.principal,
            })
            .collect();
        let result = bundle_adjust(&ba_cameras, &landmarks, &observations, 100).unwrap();
        // Mean reprojection error should be small (noise-limited).
        assert!(
            result.mean_reprojection_error < 0.1,
            "BA error too high: {}",
            result.mean_reprojection_error
        );
        // Landmarks should be recovered near truth.
        for (li, landmark) in landmarks.iter().enumerate() {
            for k in 0..3 {
                assert!(
                    (result.landmarks[li][k] - landmark[k]).abs() < 0.05,
                    "BA landmark {li} off: {:?} vs {:?}",
                    result.landmarks[li],
                    landmark
                );
            }
        }
    }

    #[test]
    fn bundle_adjustment_rejects_empty_input() {
        let cam = BaCamera {
            rotation: identity(),
            translation: [0.0, 0.0, 5.0],
            focal: 100.0,
            principal: [32.0, 32.0],
        };
        assert!(bundle_adjust(&[], &[], &[], 10).is_err());
        assert!(bundle_adjust(std::slice::from_ref(&cam), &[], &[], 10).is_err());
        assert!(bundle_adjust(&[cam], &[[0.0, 0.0, 0.0]], &[], 10).is_err());
    }
}
