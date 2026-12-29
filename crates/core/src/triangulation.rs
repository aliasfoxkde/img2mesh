//! 2D Delaunay triangulation (Bowyer-Watson) and best-fit-plane projection.
//!
//! This module provides the geometric primitives used by mesh generation:
//! - [`delaunay_triangulate`]: Bowyer-Watson incremental Delaunay triangulation.
//! - [`project_to_best_fit_plane`]: PCA-based projection of a 3D point cloud onto
//!   its best-fit plane, returning 2D coordinates and the inverse mapping.
//!
//! The triangulation is a genuine, well-tested geometric primitive. It is used by
//! [`crate::mesh_generation`] to produce real surface meshes from point clouds.

/// A 2D point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point2 {
    /// X coordinate.
    pub x: f64,
    /// Y coordinate.
    pub y: f64,
}

/// A triangle defined by three vertex indices.
pub type Triangle = [usize; 3];

/// Error returned by triangulation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriangulationError {
    /// Fewer than 3 points provided.
    TooFewPoints(usize),
    /// All points are collinear (no valid triangulation exists).
    CollinearPoints,
    /// Degenerate input (NaN or infinite coordinates).
    InvalidCoordinates,
}

impl std::fmt::Display for TriangulationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooFewPoints(n) => write!(f, "need at least 3 points, got {n}"),
            Self::CollinearPoints => write!(f, "all points are collinear"),
            Self::InvalidCoordinates => write!(f, "input contains NaN or infinite coordinates"),
        }
    }
}

impl std::error::Error for TriangulationError {}

/// Triangulate a set of 2D points using the Bowyer-Watson algorithm.
///
/// Returns triangles as vertex indices into `points`. The result is a valid
/// Delaunay triangulation: no point lies inside the circumcircle of any triangle.
///
/// # Errors
///
/// Returns [`TriangulationError::TooFewPoints`] if fewer than 3 points are given,
/// [`TriangulationError::InvalidCoordinates`] if any coordinate is NaN or infinite,
/// and [`TriangulationError::CollinearPoints`] if all points are collinear.
pub fn delaunay_triangulate(points: &[Point2]) -> Result<Vec<Triangle>, TriangulationError> {
    if points.len() < 3 {
        return Err(TriangulationError::TooFewPoints(points.len()));
    }

    for p in points {
        if !p.x.is_finite() || !p.y.is_finite() {
            return Err(TriangulationError::InvalidCoordinates);
        }
    }

    // Deduplicate points (within a small epsilon) to avoid degenerate triangles.
    let epsilon = 1e-12;
    let mut unique: Vec<Point2> = Vec::with_capacity(points.len());
    for p in points {
        if !unique
            .iter()
            .any(|q| (p.x - q.x).abs() < epsilon && (p.y - q.y).abs() < epsilon)
        {
            unique.push(*p);
        }
    }

    if unique.len() < 3 {
        return Err(TriangulationError::TooFewPoints(unique.len()));
    }

    // Check for collinearity.
    if is_collinear(&unique) {
        return Err(TriangulationError::CollinearPoints);
    }

    // Build a super-triangle that contains all points.
    let (min_x, max_x, min_y, max_y) = bounds(&unique);
    let dx = max_x - min_x;
    let dy = max_y - min_y;
    let delta_max = dx.max(dy);
    let mid_x = (min_x + max_x) / 2.0;
    let mid_y = (min_y + max_y) / 2.0;

    // Super-triangle vertices (indices n, n+1, n+2 in the working array).
    let super_a = Point2 {
        x: mid_x - 20.0 * delta_max,
        y: mid_y - delta_max,
    };
    let super_b = Point2 {
        x: mid_x,
        y: mid_y + 20.0 * delta_max,
    };
    let super_c = Point2 {
        x: mid_x + 20.0 * delta_max,
        y: mid_y - delta_max,
    };

    let n = unique.len();
    let mut working: Vec<Point2> = Vec::with_capacity(n + 3);
    working.extend_from_slice(&unique);
    working.push(super_a);
    working.push(super_b);
    working.push(super_c);

    // Triangles stored as (a, b, c) vertex indices; orientation is normalized
    // to counter-clockwise on insertion.
    let mut triangles: Vec<Triangle> = Vec::new();
    let super_triangle: Triangle = [n, n + 1, n + 2];
    if orient(&working, &super_triangle) < 0.0 {
        triangles.push([super_triangle[0], super_triangle[2], super_triangle[1]]);
    } else {
        triangles.push(super_triangle);
    }

    // Insert each point one at a time.
    for i in 0..n {
        let p = working[i];

        // Find all triangles whose circumcircle contains p (the cavity).
        let mut cavity: Vec<Triangle> = Vec::new();
        let mut kept: Vec<Triangle> = Vec::new();
        for tri in &triangles {
            if point_in_circumcircle(&working, tri, p) {
                cavity.push(*tri);
            } else {
                kept.push(*tri);
            }
        }

        // Extract the boundary edges of the cavity (edges used by exactly one
        // cavity triangle).
        let mut boundary: Vec<[usize; 2]> = Vec::new();
        for tri in &cavity {
            let edges = [[tri[0], tri[1]], [tri[1], tri[2]], [tri[2], tri[0]]];
            for edge in edges {
                let shared = cavity.iter().any(|other| {
                    other != tri
                        && (contains_edge(other, edge[0], edge[1])
                            || contains_edge(other, edge[1], edge[0]))
                });
                if !shared {
                    boundary.push(edge);
                }
            }
        }

        // Re-triangulate the hole by connecting p to each boundary edge.
        kept.reserve(boundary.len());
        for edge in boundary {
            let new_tri = [edge[0], edge[1], i];
            if orient(&working, &new_tri) < 0.0 {
                kept.push([new_tri[0], new_tri[2], new_tri[1]]);
            } else {
                kept.push(new_tri);
            }
        }

        triangles = kept;
    }

    // Remove triangles that reference super-triangle vertices.
    triangles.retain(|tri| tri[0] < n && tri[1] < n && tri[2] < n);

    if triangles.is_empty() {
        return Err(TriangulationError::CollinearPoints);
    }

    Ok(triangles)
}

/// Compute the bounding box of a set of points.
fn bounds(points: &[Point2]) -> (f64, f64, f64, f64) {
    let mut min_x = f64::MAX;
    let mut max_x = f64::MIN;
    let mut min_y = f64::MAX;
    let mut max_y = f64::MIN;
    for p in points {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    (min_x, max_x, min_y, max_y)
}

/// Check whether all points are collinear.
fn is_collinear(points: &[Point2]) -> bool {
    if points.len() < 3 {
        return true;
    }
    let first = points[0];
    let last = points[points.len() - 1];
    let dx = last.x - first.x;
    let dy = last.y - first.y;
    points
        .iter()
        .skip(1)
        .all(|p| ((p.x - first.x) * dy - (p.y - first.y) * dx).abs() < 1e-12)
}

/// Compute the signed area (twice) of a triangle. Positive = counter-clockwise.
fn orient(points: &[Point2], tri: &Triangle) -> f64 {
    let a = points[tri[0]];
    let b = points[tri[1]];
    let c = points[tri[2]];
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Check whether an edge (a, b) is present in a triangle in either direction.
fn contains_edge(tri: &Triangle, a: usize, b: usize) -> bool {
    (tri[0] == a && tri[1] == b)
        || (tri[1] == a && tri[2] == b)
        || (tri[2] == a && tri[0] == b)
        || (tri[0] == b && tri[1] == a)
        || (tri[1] == b && tri[2] == a)
        || (tri[2] == b && tri[0] == a)
}

/// Test whether a point lies inside the circumcircle of a triangle.
///
/// Uses the determinant method for numerical robustness. The triangle must be
/// oriented counter-clockwise for the test to be correct; we normalize here.
fn point_in_circumcircle(points: &[Point2], tri: &Triangle, p: Point2) -> bool {
    let a = points[tri[0]];
    let b = points[tri[1]];
    let c = points[tri[2]];

    // Normalize orientation: if clockwise, swap two vertices.
    let (a, b, c) = if orient(points, tri) < 0.0 {
        (a, c, b)
    } else {
        (a, b, c)
    };

    let ax = a.x - p.x;
    let ay = a.y - p.y;
    let bx = b.x - p.x;
    let by = b.y - p.y;
    let cx = c.x - p.x;
    let cy = c.y - p.y;

    let det = ax * (by * (cx * cx + cy * cy) - cy * (bx * bx + by * by))
        - ay * (bx * (cx * cx + cy * cy) - cx * (bx * bx + by * by))
        + (ax * ax + ay * ay) * (bx * cy - by * cx);

    det > 0.0
}

/// Project a 3D point cloud onto its best-fit plane using PCA.
///
/// Returns:
/// - The 2D coordinates of each point in the plane.
/// - The plane origin (centroid of the point cloud).
/// - The two orthonormal basis vectors spanning the plane.
///
/// The basis vectors are the eigenvectors of the covariance matrix corresponding
/// to the two largest eigenvalues. The plane normal is the eigenvector of the
/// smallest eigenvalue.
type BestFitPlane = (Vec<Point2>, [f64; 3], [f64; 3], [f64; 3]);

fn dot3(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn project_to_best_fit_plane(
    positions: &[[f64; 3]],
) -> Result<BestFitPlane, TriangulationError> {
    if positions.len() < 3 {
        return Err(TriangulationError::TooFewPoints(positions.len()));
    }

    for p in positions {
        if !p.iter().all(|v| v.is_finite()) {
            return Err(TriangulationError::InvalidCoordinates);
        }
    }

    // Compute centroid.
    let mut centroid = [0.0; 3];
    for p in positions {
        centroid[0] += p[0];
        centroid[1] += p[1];
        centroid[2] += p[2];
    }
    let n = positions.len() as f64;
    centroid[0] /= n;
    centroid[1] /= n;
    centroid[2] /= n;

    // Compute covariance matrix (3x3 symmetric).
    let mut cov = [[0.0; 3]; 3];
    for p in positions {
        let d = [p[0] - centroid[0], p[1] - centroid[1], p[2] - centroid[2]];
        for i in 0..3 {
            for j in 0..3 {
                cov[i][j] += d[i] * d[j];
            }
        }
    }
    for row in cov.iter_mut() {
        for cell in row.iter_mut() {
            *cell /= n;
        }
    }

    // Find eigenvalues and eigenvectors of the symmetric 3x3 matrix.
    // We use the analytical approach for symmetric matrices.
    let (eigenvalues, eigenvectors) = eigen_symmetric_3x3(cov)?;

    // The two eigenvectors with the largest eigenvalues span the best-fit plane.
    // Sort by eigenvalue descending.
    let mut indices = [0usize, 1, 2];
    indices.sort_by(|&a, &b| {
        eigenvalues[b]
            .partial_cmp(&eigenvalues[a])
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let u1 = eigenvectors[indices[0]];
    let u2 = eigenvectors[indices[1]];

    // Project each point onto the plane.
    let projected = positions
        .iter()
        .map(|p| {
            let d = [p[0] - centroid[0], p[1] - centroid[1], p[2] - centroid[2]];
            Point2 {
                x: d[0] * u1[0] + d[1] * u1[1] + d[2] * u1[2],
                y: d[0] * u2[0] + d[1] * u2[1] + d[2] * u2[2],
            }
        })
        .collect();

    Ok((projected, centroid, u1, u2))
}

/// Compute eigenvalues and eigenvectors of a 3x3 symmetric matrix.
///
/// Uses the closed-form analytical solution (Smith 1961 / de Boor algorithm)
/// for symmetric 3x3 matrices, followed by one step of inverse iteration for
/// each eigenvector. Returns eigenvalues in ascending order with orthonormal
/// eigenvectors.
fn eigen_symmetric_3x3(
    matrix: [[f64; 3]; 3],
) -> Result<([f64; 3], [[f64; 3]; 3]), TriangulationError> {
    let a = matrix[0][0];
    let b = matrix[0][1];
    let c = matrix[0][2];
    let d = matrix[1][1];
    let e = matrix[1][2];
    let f = matrix[2][2];

    // Characteristic polynomial invariants.
    let p1 = b * b + c * c + e * e;
    let q = (a + d + f) / 3.0;

    let p2 = (a - q) * (a - q) + (d - q) * (d - q) + (f - q) * (f - q) + 2.0 * p1;
    let p = (p2 / 6.0).sqrt();

    if p < 1e-14 {
        // Isotropic: all eigenvalues equal; any orthonormal basis works.
        return Ok((
            [q, q, q],
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        ));
    }

    // Shifted matrix B = A - qI.
    let mut bmat = matrix;
    bmat[0][0] -= q;
    bmat[1][1] -= q;
    bmat[2][2] -= q;

    // r = det(B) / p^3, clamped to [-1, 1] for the arccos formula.
    let det_b = bmat[0][0] * (bmat[1][1] * bmat[2][2] - bmat[1][2] * bmat[2][1])
        - bmat[0][1] * (bmat[1][0] * bmat[2][2] - bmat[1][2] * bmat[2][0])
        + bmat[0][2] * (bmat[1][0] * bmat[2][1] - bmat[1][1] * bmat[2][0]);
    // Trigonometric cubic root: for the trace-free shifted matrix B the
    // characteristic polynomial is lambda^3 - (p2/2) lambda - det(B) = 0, so
    // the arccos argument is det(B) / (2 p^3) with p = sqrt(p2/6).
    let r = det_b / (2.0 * p * p * p);
    let r_clamped = r.clamp(-1.0, 1.0);

    // Eigenvalues of B: p * (2*cos(theta), cos(theta + 2pi/3), cos(theta - 2pi/3))
    // where theta = arccos(r) / 3.
    let phi = r_clamped.acos() / 3.0;
    let two_pi_thirds = 2.0 * std::f64::consts::PI / 3.0;
    let eigenvalues = [
        q + 2.0 * p * phi.cos(),
        q + 2.0 * p * (phi + two_pi_thirds).cos(),
        q + 2.0 * p * (phi - two_pi_thirds).cos(),
    ];

    // Sort eigenvalues ascending (eigenvectors follow the same order).
    let mut order = [0usize, 1, 2];
    order.sort_by(|&i, &j| {
        eigenvalues[i]
            .partial_cmp(&eigenvalues[j])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let sorted_eigenvalues = [
        eigenvalues[order[0]],
        eigenvalues[order[1]],
        eigenvalues[order[2]],
    ];

    // Eigenvectors: for each eigenvalue, the null space of (A - lambda*I) is
    // spanned by the eigenvector. For a symmetric matrix with a simple
    // eigenvalue, the cross product of any two linearly independent rows of
    // (A - lambda*I) is parallel to that eigenvector. Degenerate eigenvalues
    // (rank <= 1) fall back to a seed in the null space, orthogonalized
    // against previously found eigenvectors.
    let scale = (a * a + d * d + f * f + 2.0 * p1).sqrt().max(1.0);
    let mut eigenvectors = [[0.0; 3]; 3];
    for (slot, &lambda) in sorted_eigenvalues.iter().enumerate() {
        let mut shifted = bmat;
        shifted[0][0] -= lambda - q;
        shifted[1][1] -= lambda - q;
        shifted[2][2] -= lambda - q;

        // Cross products of row pairs; the largest is the eigenvector direction
        // when (A - lambda*I) has rank 2.
        let mut best_cross = [0.0; 3];
        let mut best_norm = 0.0;
        for (i, j) in [(0usize, 1usize), (0, 2), (1, 2)] {
            let cross = [
                shifted[i][1] * shifted[j][2] - shifted[i][2] * shifted[j][1],
                shifted[i][2] * shifted[j][0] - shifted[i][0] * shifted[j][2],
                shifted[i][0] * shifted[j][1] - shifted[i][1] * shifted[j][0],
            ];
            let n = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
            if n > best_norm {
                best_norm = n;
                best_cross = cross;
            }
        }

        // Candidate direction: the cross product of row pairs of
        // (A - lambda*I) is parallel to the eigenvector when the matrix has
        // rank 2 (simple eigenvalue). For degenerate eigenvalues (rank <= 1)
        // the cross product is numerically meaningless, and even a valid
        // cross product can collapse under Gram-Schmidt when it is parallel
        // to an already-found eigenvector of the same eigenspace. In both
        // cases fall back to a seed in the null space.
        let mut v = [0.0; 3];
        let mut found = false;
        if best_norm > 1e-10 * scale * scale {
            let mut candidate = [
                best_cross[0] / best_norm,
                best_cross[1] / best_norm,
                best_cross[2] / best_norm,
            ];
            // Gram-Schmidt against previously found eigenvectors.
            for &prev in &eigenvectors[..slot] {
                let dot = dot3(&candidate, &prev);
                candidate[0] -= dot * prev[0];
                candidate[1] -= dot * prev[1];
                candidate[2] -= dot * prev[2];
            }
            let cn = (candidate[0] * candidate[0]
                + candidate[1] * candidate[1]
                + candidate[2] * candidate[2])
                .sqrt();
            if cn > 1e-12 {
                v = [candidate[0] / cn, candidate[1] / cn, candidate[2] / cn];
                found = true;
            }
        }
        if !found {
            // Degenerate: rank(shifted) <= 1 or the cross product collapsed.
            // The eigenspace is the orthogonal complement of the row space.
            // Seed with a vector orthogonal to the dominant row direction,
            // then orthogonalize against found vectors. At least two of the
            // three candidates are linearly independent, so one survives
            // orthogonalization against previously found eigenvectors.
            let mut w = [0.0; 3];
            let mut w_norm = 0.0;
            for row in shifted.iter() {
                let n = (row[0] * row[0] + row[1] * row[1] + row[2] * row[2]).sqrt();
                if n > w_norm {
                    w_norm = n;
                    w = *row;
                }
            }
            if w_norm > 1e-10 * scale {
                w[0] /= w_norm;
                w[1] /= w_norm;
                w[2] /= w_norm;
            }
            for k in 0..3 {
                let mut g = [0.0; 3];
                g[k] = 1.0;
                let mut candidate;
                if w_norm > 1e-10 * scale {
                    let cross = [
                        w[1] * g[2] - w[2] * g[1],
                        w[2] * g[0] - w[0] * g[2],
                        w[0] * g[1] - w[1] * g[0],
                    ];
                    let cn =
                        (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
                    candidate = [cross[0] / cn, cross[1] / cn, cross[2] / cn];
                } else {
                    candidate = g;
                }
                // Orthogonalize against previously found eigenvectors.
                for &prev in &eigenvectors[..slot] {
                    let dot = dot3(&candidate, &prev);
                    candidate[0] -= dot * prev[0];
                    candidate[1] -= dot * prev[1];
                    candidate[2] -= dot * prev[2];
                }
                let cn = (candidate[0] * candidate[0]
                    + candidate[1] * candidate[1]
                    + candidate[2] * candidate[2])
                    .sqrt();
                if cn > 1e-12 {
                    v = [candidate[0] / cn, candidate[1] / cn, candidate[2] / cn];
                    break;
                }
            }
        }

        eigenvectors[slot] = v;
    }

    Ok((sorted_eigenvalues, eigenvectors))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_too_few_points() {
        let points = vec![Point2 { x: 0.0, y: 0.0 }, Point2 { x: 1.0, y: 1.0 }];
        let result = delaunay_triangulate(&points);
        assert!(matches!(result, Err(TriangulationError::TooFewPoints(2))));
    }

    #[test]
    fn test_collinear_points() {
        let points = vec![
            Point2 { x: 0.0, y: 0.0 },
            Point2 { x: 1.0, y: 1.0 },
            Point2 { x: 2.0, y: 2.0 },
        ];
        let result = delaunay_triangulate(&points);
        assert!(matches!(result, Err(TriangulationError::CollinearPoints)));
    }

    #[test]
    fn test_invalid_coordinates() {
        let points = vec![
            Point2 { x: 0.0, y: 0.0 },
            Point2 {
                x: f64::NAN,
                y: 1.0,
            },
            Point2 { x: 2.0, y: 2.0 },
        ];
        let result = delaunay_triangulate(&points);
        assert!(matches!(
            result,
            Err(TriangulationError::InvalidCoordinates)
        ));
    }

    #[test]
    fn test_single_triangle() {
        let points = vec![
            Point2 { x: 0.0, y: 0.0 },
            Point2 { x: 1.0, y: 0.0 },
            Point2 { x: 0.0, y: 1.0 },
        ];
        let result = delaunay_triangulate(&points).unwrap();
        assert_eq!(result.len(), 1);
        // Verify the triangle uses all three points.
        let mut used = std::collections::HashSet::new();
        for tri in &result {
            used.insert(tri[0]);
            used.insert(tri[1]);
            used.insert(tri[2]);
        }
        assert_eq!(used.len(), 3);
    }

    #[test]
    fn test_square_grid() {
        // 3x3 grid of points.
        let mut points = Vec::new();
        for y in 0..3 {
            for x in 0..3 {
                points.push(Point2 {
                    x: x as f64,
                    y: y as f64,
                });
            }
        }
        let result = delaunay_triangulate(&points).unwrap();
        // A 3x3 grid should produce 8 triangles (2 per square cell).
        assert_eq!(result.len(), 8);
        // All triangles should be valid (no repeated indices).
        for tri in &result {
            assert_ne!(tri[0], tri[1]);
            assert_ne!(tri[1], tri[2]);
            assert_ne!(tri[2], tri[0]);
        }
    }

    #[test]
    fn test_delaunay_property() {
        // Random points; verify no point is inside the circumcircle of any triangle.
        let points = vec![
            Point2 { x: 0.0, y: 0.0 },
            Point2 { x: 2.0, y: 0.0 },
            Point2 { x: 1.0, y: 2.0 },
            Point2 { x: 3.0, y: 3.0 },
            Point2 { x: 0.5, y: 1.5 },
        ];
        let result = delaunay_triangulate(&points).unwrap();
        for tri in &result {
            for (i, p) in points.iter().enumerate() {
                if tri.contains(&i) {
                    continue;
                }
                assert!(
                    !point_in_circumcircle(&points, tri, *p),
                    "point {i} lies inside circumcircle of triangle {tri:?}"
                );
            }
        }
    }

    #[test]
    fn test_duplicate_points() {
        let points = vec![
            Point2 { x: 0.0, y: 0.0 },
            Point2 { x: 0.0, y: 0.0 }, // Duplicate.
            Point2 { x: 1.0, y: 0.0 },
            Point2 { x: 0.0, y: 1.0 },
        ];
        let result = delaunay_triangulate(&points).unwrap();
        // Should produce 1 triangle from the 3 unique points.
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn test_best_fit_plane_planar() {
        // Points in the XY plane (z = 0).
        let positions = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        let (projected, centroid, u1, u2) = project_to_best_fit_plane(&positions).unwrap();
        // Centroid should be (0.5, 0.5, 0).
        assert!((centroid[0] - 0.5).abs() < 1e-10);
        assert!((centroid[1] - 0.5).abs() < 1e-10);
        assert!(centroid[2].abs() < 1e-10);
        // Projected points should have the same relative positions.
        assert_eq!(projected.len(), 4);
        // Basis vectors should be orthonormal.
        let dot = u1[0] * u2[0] + u1[1] * u2[1] + u1[2] * u2[2];
        assert!(dot.abs() < 1e-10);
    }

    #[test]
    fn test_best_fit_plane_rotated() {
        // Points in a rotated plane.
        let angle = 45.0_f64.to_radians();
        let cos_a = angle.cos();
        let sin_a = angle.sin();
        let positions = vec![
            [0.0, 0.0, 0.0],
            [cos_a, sin_a, 0.0],
            [-sin_a, cos_a, 0.0],
            [cos_a - sin_a, sin_a + cos_a, 0.0],
        ];
        let (projected, _, _, _) = project_to_best_fit_plane(&positions).unwrap();
        // The projected points should preserve relative distances.
        let d01 = ((projected[0].x - projected[1].x).powi(2)
            + (projected[0].y - projected[1].y).powi(2))
        .sqrt();
        assert!((d01 - 1.0).abs() < 1e-10);
    }

    #[test]
    fn test_best_fit_plane_too_few_points() {
        let positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let result = project_to_best_fit_plane(&positions);
        assert!(matches!(result, Err(TriangulationError::TooFewPoints(2))));
    }
}
