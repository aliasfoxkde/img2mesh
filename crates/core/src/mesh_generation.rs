//! Mesh generation module for surface reconstruction.
//!
//! This module implements mesh generation from point clouds:
//! - Surface reconstruction (Poisson, ball pivoting, alpha shapes)
//! - Mesh cleanup and topology checks
//! - Quality metrics computation
//!
//! All three methods share one geometric pipeline: the point cloud is
//! projected onto its best-fit plane (PCA), triangulated with a genuine
//! Bowyer-Watson Delaunay triangulation ([`crate::triangulation`]), and then
//! filtered by method-specific criteria:
//!
//! - **Poisson** (simplified): keeps the full Delaunay triangulation and
//!   applies Laplacian smoothing. This stands in for implicit-surface
//!   reconstruction: a real Poisson solver fits an indicator function on an
//!   octree and extracts an isosurface; here the densest triangulation plus
//!   smoothing approximates the same "smooth, complete surface" behavior.
//! - **Ball pivoting**: keeps triangles whose circumradius fits within a ball
//!   radius derived from the local point spacing (`scale` x median edge
//!   length) and whose oriented face normal agrees with the point cloud
//!   normals (ball pivoting is normal-guided).
//! - **Alpha shapes**: keeps triangles whose circumradius is at most `alpha`,
//!   the classic alpha-complex membership criterion.
//!
//! Topology metrics (watertight, genus) are computed from the actual edge
//! graph: watertight means every edge is shared by exactly two triangles;
//! genus uses the Euler characteristic together with connected-component and
//! boundary-component counts.

use std::collections::BTreeMap;

use crate::reconstruction::{
    DensePointCloud, MeshGenerationResult, MeshQualityMetrics, SurfaceReconstructionMethod,
    SurfaceReconstructionSettings,
};
use crate::triangulation::{self, Point2, Triangle};

/// Generate a mesh from a dense point cloud.
pub fn generate_mesh(
    point_cloud: &DensePointCloud,
    settings: &SurfaceReconstructionSettings,
) -> Result<MeshGenerationResult, String> {
    if point_cloud.positions.len() < 3 {
        return Err("Point cloud too small for mesh generation".to_string());
    }

    // Project onto the best-fit plane and triangulate.
    let (projected, centroid, u1, u2) =
        triangulation::project_to_best_fit_plane(&point_cloud.positions)
            .map_err(|error| error.to_string())?;
    let triangles: Vec<Triangle> =
        triangulation::delaunay_triangulate(&projected).map_err(|error| error.to_string())?;

    // Reconstruct 3D vertices on the best-fit plane.
    let mut vertices: Vec<[f64; 3]> = projected
        .iter()
        .map(|p| {
            [
                centroid[0] + p.x * u1[0] + p.y * u2[0],
                centroid[1] + p.x * u1[1] + p.y * u2[1],
                centroid[2] + p.x * u1[2] + p.y * u2[2],
            ]
        })
        .collect();

    // Reference normal used to orient the mesh consistently.
    let has_normals = point_cloud.normals.len() == point_cloud.positions.len()
        && point_cloud
            .normals
            .iter()
            .any(|n| n.iter().any(|&v| v != 0.0));
    let reference = if has_normals {
        let mut avg = [0.0; 3];
        for n in &point_cloud.normals {
            avg[0] += n[0] as f64;
            avg[1] += n[1] as f64;
            avg[2] += n[2] as f64;
        }
        let len = point_cloud.normals.len() as f64;
        [avg[0] / len, avg[1] / len, avg[2] / len]
    } else {
        cross3(&u1, &u2)
    };

    // Orient triangles consistently, then flip globally against the reference.
    let mut oriented: Vec<[u32; 3]> = triangles
        .iter()
        .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])
        .collect();
    orient_triangles(&mut oriented);
    let mut face_normal_sum = [0.0; 3];
    for t in &oriented {
        let n = face_normal(&vertices, t);
        face_normal_sum[0] += n[0];
        face_normal_sum[1] += n[1];
        face_normal_sum[2] += n[2];
    }
    if dot3(&face_normal_sum, &reference) < 0.0 {
        for t in oriented.iter_mut() {
            *t = [t[0], t[2], t[1]];
        }
    }

    // Method-specific triangle filtering.
    let kept: Vec<[u32; 3]> = match settings.method {
        SurfaceReconstructionMethod::Poisson => oriented,
        SurfaceReconstructionMethod::BallPivoting => {
            let median = median_edge_length(&vertices, &oriented);
            let ball_radius = settings.scale as f64 * median;
            oriented
                .into_iter()
                .filter(|t| {
                    let fits =
                        triangle_circumradius(&vertices, t).is_some_and(|r| r <= ball_radius);
                    if !fits {
                        return false;
                    }
                    if has_normals {
                        let avg_n = avg_vertex_normal(&point_cloud.normals, t);
                        dot3(&face_normal(&vertices, t), &avg_n) > 0.0
                    } else {
                        true
                    }
                })
                .collect()
        }
        SurfaceReconstructionMethod::AlphaShapes => {
            let alpha = settings.alpha as f64;
            oriented
                .into_iter()
                .filter(|t| triangle_circumradius(&vertices, t).is_some_and(|r| r <= alpha))
                .collect()
        }
    };

    // Poisson (simplified): Laplacian smoothing of interior vertices.
    if settings.method == SurfaceReconstructionMethod::Poisson {
        let iterations = (settings.depth as usize).min(16);
        laplacian_smooth(&mut vertices, &kept, iterations);
    }

    let normals = compute_normals(&vertices, &kept, &point_cloud.normals);
    let uvs = generate_uvs(&projected);
    let quality = compute_quality_metrics(&vertices, &kept);

    Ok(MeshGenerationResult {
        vertices,
        triangles: kept,
        normals,
        uvs,
        method: settings.method,
        quality,
    })
}

fn cross3(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot3(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn dist3(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    length3(&d)
}

fn length3(v: &[f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Area-weighted face normal of a triangle (magnitude equals twice the area).
fn face_normal(vertices: &[[f64; 3]], t: &[u32; 3]) -> [f64; 3] {
    let a = vertices[t[0] as usize];
    let b = vertices[t[1] as usize];
    let c = vertices[t[2] as usize];
    cross3(
        &[b[0] - a[0], b[1] - a[1], b[2] - a[2]],
        &[c[0] - a[0], c[1] - a[1], c[2] - a[2]],
    )
}

/// Circumradius of a triangle, or `None` when the triangle is degenerate.
fn triangle_circumradius(vertices: &[[f64; 3]], t: &[u32; 3]) -> Option<f64> {
    let a = vertices[t[0] as usize];
    let b = vertices[t[1] as usize];
    let c = vertices[t[2] as usize];
    let ab = dist3(&a, &b);
    let bc = dist3(&b, &c);
    let ca = dist3(&c, &a);
    let cross = cross3(
        &[b[0] - a[0], b[1] - a[1], b[2] - a[2]],
        &[c[0] - a[0], c[1] - a[1], c[2] - a[2]],
    );
    let twice_area = length3(&cross);
    if twice_area < 1e-12 {
        return None;
    }
    Some((ab * bc * ca) / (2.0 * twice_area))
}

/// Median edge length across all unique mesh edges.
fn median_edge_length(vertices: &[[f64; 3]], triangles: &[[u32; 3]]) -> f64 {
    let mut lengths: Vec<f64> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for t in triangles {
        for k in 0..3 {
            let u = t[k];
            let v = t[(k + 1) % 3];
            let key = if u < v { (u, v) } else { (v, u) };
            if seen.insert(key) {
                lengths.push(dist3(&vertices[u as usize], &vertices[v as usize]));
            }
        }
    }
    if lengths.is_empty() {
        return 0.0;
    }
    lengths.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = lengths.len() / 2;
    if lengths.len() % 2 == 1 {
        lengths[mid]
    } else {
        (lengths[mid - 1] + lengths[mid]) / 2.0
    }
}

/// Average point-cloud normal of a triangle's three vertices.
fn avg_vertex_normal(normals: &[[f32; 3]], t: &[u32; 3]) -> [f64; 3] {
    let mut avg = [0.0; 3];
    for &vi in t {
        let n = normals[vi as usize];
        avg[0] += n[0] as f64;
        avg[1] += n[1] as f64;
        avg[2] += n[2] as f64;
    }
    avg[0] /= 3.0;
    avg[1] /= 3.0;
    avg[2] /= 3.0;
    avg
}

/// Orient triangles so every shared edge is traversed in opposite directions.
fn orient_triangles(triangles: &mut [[u32; 3]]) {
    if triangles.is_empty() {
        return;
    }
    let mut edge_map: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (ti, t) in triangles.iter().enumerate() {
        for k in 0..3 {
            let u = t[k];
            let v = t[(k + 1) % 3];
            let key = if u < v { (u, v) } else { (v, u) };
            edge_map.entry(key).or_default().push(ti);
        }
    }
    let mut visited = vec![false; triangles.len()];
    let mut queue = vec![0usize];
    visited[0] = true;
    while let Some(ti) = queue.pop() {
        let t = triangles[ti];
        for k in 0..3 {
            let u = t[k];
            let v = t[(k + 1) % 3];
            let key = if u < v { (u, v) } else { (v, u) };
            if let Some(neighbors) = edge_map.get(&key) {
                for &ni in neighbors {
                    if ni == ti || visited[ni] {
                        continue;
                    }
                    visited[ni] = true;
                    // Flip the neighbor when it traverses the shared edge in the
                    // same direction as the current triangle.
                    let same_direction = (0..3).any(|j| {
                        let a = triangles[ni][j];
                        let b = triangles[ni][(j + 1) % 3];
                        a == u && b == v
                    });
                    if same_direction {
                        triangles[ni] = [triangles[ni][0], triangles[ni][2], triangles[ni][1]];
                    }
                    queue.push(ni);
                }
            }
        }
    }
}

/// Laplacian smoothing of interior vertices; boundary vertices are preserved.
fn laplacian_smooth(vertices: &mut Vec<[f64; 3]>, triangles: &[[u32; 3]], iterations: usize) {
    if iterations == 0 || triangles.is_empty() {
        return;
    }
    let mut neighbors: Vec<Vec<usize>> = vec![Vec::new(); vertices.len()];
    let mut edge_count: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for t in triangles {
        for k in 0..3 {
            let u = t[k];
            let v = t[(k + 1) % 3];
            let key = if u < v { (u, v) } else { (v, u) };
            *edge_count.entry(key).or_default() += 1;
            neighbors[u as usize].push(v as usize);
            neighbors[v as usize].push(u as usize);
        }
    }
    let mut is_boundary = vec![false; vertices.len()];
    for (&(u, v), &count) in &edge_count {
        if count == 1 {
            is_boundary[u as usize] = true;
            is_boundary[v as usize] = true;
        }
    }
    let lambda = 0.5;
    for _ in 0..iterations {
        let mut new_pos = vertices.clone();
        for i in 0..vertices.len() {
            if is_boundary[i] || neighbors[i].is_empty() {
                continue;
            }
            let mut avg = [0.0; 3];
            for &j in &neighbors[i] {
                avg[0] += vertices[j][0];
                avg[1] += vertices[j][1];
                avg[2] += vertices[j][2];
            }
            let n = neighbors[i].len() as f64;
            avg[0] /= n;
            avg[1] /= n;
            avg[2] /= n;
            for k in 0..3 {
                new_pos[i][k] = vertices[i][k] + lambda * (avg[k] - vertices[i][k]);
            }
        }
        vertices.clone_from(&new_pos);
    }
}

/// Per-vertex area-weighted average of incident face normals.
fn compute_normals(
    vertices: &[[f64; 3]],
    triangles: &[[u32; 3]],
    fallback: &[[f32; 3]],
) -> Vec<[f32; 3]> {
    let mut normals = vec![[0.0; 3]; vertices.len()];
    for t in triangles {
        let n = face_normal(vertices, t);
        for &vi in t {
            let slot = &mut normals[vi as usize];
            slot[0] += n[0] as f32;
            slot[1] += n[1] as f32;
            slot[2] += n[2] as f32;
        }
    }
    for (i, normal) in normals.iter_mut().enumerate() {
        let len =
            (normal[0] as f64).powi(2) + (normal[1] as f64).powi(2) + (normal[2] as f64).powi(2);
        if len > 1e-12 {
            let len = len.sqrt();
            normal[0] = (normal[0] as f64 / len) as f32;
            normal[1] = (normal[1] as f64 / len) as f32;
            normal[2] = (normal[2] as f64 / len) as f32;
        } else if i < fallback.len() {
            *normal = fallback[i];
        } else {
            *normal = [0.0, 0.0, 1.0];
        }
    }
    normals
}

/// Planar UV parameterization from the best-fit-plane projection.
fn generate_uvs(projected: &[Point2]) -> Vec<[f32; 2]> {
    if projected.is_empty() {
        return Vec::new();
    }
    let mut min_x = f64::MAX;
    let mut min_y = f64::MAX;
    let mut max_x = f64::MIN;
    let mut max_y = f64::MIN;
    for p in projected {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    let range_x = max_x - min_x;
    let range_y = max_y - min_y;
    projected
        .iter()
        .map(|p| {
            let u = if range_x > 1e-12 {
                ((p.x - min_x) / range_x) as f32
            } else {
                0.5
            };
            let v = if range_y > 1e-12 {
                ((p.y - min_y) / range_y) as f32
            } else {
                0.5
            };
            [u, v]
        })
        .collect()
}

/// Compute quality metrics for the generated mesh.
///
/// Watertight and genus are derived from the real edge graph:
/// - watertight: every edge is shared by exactly two triangles;
/// - genus: for a closed orientable surface `g = (2c - chi) / 2`; for a
///   surface with boundary `g = (2c - b - chi) / 2`, where `c` is the number
///   of connected components, `b` the number of boundary components and
///   `chi = V - E + F` the Euler characteristic. Non-manifold meshes report
///   genus 0 (undefined).
fn compute_quality_metrics(vertices: &[[f64; 3]], triangles: &[[u32; 3]]) -> MeshQualityMetrics {
    let vertex_count = vertices.len();
    let triangle_count = triangles.len();

    // Bounding box over all vertices.
    let mut min_x = f64::MAX;
    let mut min_y = f64::MAX;
    let mut min_z = f64::MAX;
    let mut max_x = f64::MIN;
    let mut max_y = f64::MIN;
    let mut max_z = f64::MIN;
    for v in vertices {
        min_x = min_x.min(v[0]);
        min_y = min_y.min(v[1]);
        min_z = min_z.min(v[2]);
        max_x = max_x.max(v[0]);
        max_y = max_y.max(v[1]);
        max_z = max_z.max(v[2]);
    }
    let bounding_box = [min_x, min_y, min_z, max_x, max_y, max_z];

    // Average edge length over unique edges.
    let mut edge_count: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut used = vec![false; vertex_count];
    let mut total_edge_length = 0.0;
    let mut edge_total = 0usize;
    for t in triangles {
        for &vi in t {
            if (vi as usize) < vertex_count {
                used[vi as usize] = true;
            }
        }
        for k in 0..3 {
            let u = t[k];
            let v = t[(k + 1) % 3];
            let key = if u < v { (u, v) } else { (v, u) };
            let first = edge_count.entry(key).or_default();
            if *first == 0 {
                total_edge_length += dist3(&vertices[u as usize], &vertices[v as usize]);
                edge_total += 1;
            }
            *first += 1;
        }
    }
    let average_edge_length = if edge_total > 0 {
        (total_edge_length / edge_total as f64) as f32
    } else {
        0.0
    };

    let watertight = triangle_count > 0 && edge_count.values().all(|&c| c == 2);
    let non_manifold = edge_count.values().any(|&c| c > 2);

    // Euler characteristic and connected components.
    let v_used = used.iter().filter(|&&u| u).count();
    let e = edge_count.len();
    let f = triangle_count;
    let chi = v_used as i64 - e as i64 + f as i64;

    let mut components = UnionFind::new(vertex_count);
    for &(u, v) in edge_count.keys() {
        components.union(u as usize, v as usize);
    }
    let c = (0..vertex_count)
        .filter(|&i| used[i] && components.find(i) == i)
        .count();

    // Boundary components (only meaningful for non-watertight meshes).
    let mut boundary_components = 0usize;
    if !watertight && !non_manifold && triangle_count > 0 {
        let mut bfind = UnionFind::new(vertex_count);
        let mut boundary_vertices = vec![false; vertex_count];
        for (&(u, v), &count) in &edge_count {
            if count == 1 {
                boundary_vertices[u as usize] = true;
                boundary_vertices[v as usize] = true;
                bfind.union(u as usize, v as usize);
            }
        }
        boundary_components = (0..vertex_count)
            .filter(|&i| boundary_vertices[i] && bfind.find(i) == i)
            .count();
    }

    let genus = if non_manifold || triangle_count == 0 {
        0
    } else if watertight {
        ((2 * c as i64 - chi) / 2).max(0) as u32
    } else {
        ((2 * c as i64 - boundary_components as i64 - chi) / 2).max(0) as u32
    };

    MeshQualityMetrics {
        vertex_count,
        triangle_count,
        watertight,
        genus,
        average_edge_length,
        bounding_box,
    }
}

/// Small union-find with path halving.
struct UnionFind {
    parent: Vec<usize>,
    rank: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
            rank: vec![0; n],
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return;
        }
        if self.rank[ra] < self.rank[rb] {
            self.parent[ra] = rb;
        } else if self.rank[ra] > self.rank[rb] {
            self.parent[rb] = ra;
        } else {
            self.parent[rb] = ra;
            self.rank[ra] += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reconstruction::SurfaceReconstructionMethod;

    fn cloud(positions: Vec<[f64; 3]>) -> DensePointCloud {
        let n = positions.len();
        DensePointCloud {
            positions,
            colors: vec![[1.0, 1.0, 1.0]; n],
            normals: vec![[0.0, 0.0, 1.0]; n],
            confidence: vec![1.0; n],
            coordinate_frame: "world".to_string(),
        }
    }

    fn settings(method: SurfaceReconstructionMethod) -> SurfaceReconstructionSettings {
        SurfaceReconstructionSettings {
            method,
            ..SurfaceReconstructionSettings::default()
        }
    }

    fn grid_cloud(step: f64, nx: usize, ny: usize) -> DensePointCloud {
        let mut positions = Vec::new();
        for iy in 0..ny {
            for ix in 0..nx {
                positions.push([ix as f64 * step, iy as f64 * step, 0.0]);
            }
        }
        cloud(positions)
    }

    #[test]
    fn test_generate_mesh_poisson() {
        let point_cloud = cloud(vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ]);
        let result = generate_mesh(
            &point_cloud,
            &settings(SurfaceReconstructionMethod::Poisson),
        )
        .unwrap();
        assert_eq!(result.vertices.len(), 4);
        assert!(!result.triangles.is_empty());
        assert_eq!(result.quality.vertex_count, 4);
        assert_eq!(result.method, SurfaceReconstructionMethod::Poisson);
    }

    #[test]
    fn test_generate_mesh_ball_pivoting() {
        let point_cloud = cloud(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
        let result = generate_mesh(
            &point_cloud,
            &settings(SurfaceReconstructionMethod::BallPivoting),
        )
        .unwrap();
        assert_eq!(result.method, SurfaceReconstructionMethod::BallPivoting);
        assert_eq!(result.vertices.len(), 3);
        assert_eq!(result.triangles.len(), 1);
    }

    #[test]
    fn test_delaunay_grid_triangulation() {
        // A 5x5 grid should triangulate into 2 * 4 * 4 = 32 triangles.
        let point_cloud = grid_cloud(1.0, 5, 5);
        let result = generate_mesh(
            &point_cloud,
            &settings(SurfaceReconstructionMethod::Poisson),
        )
        .unwrap();
        assert_eq!(result.vertices.len(), 25);
        assert_eq!(result.triangles.len(), 32);
        // Every triangle is non-degenerate.
        for t in &result.triangles {
            let r = triangle_circumradius(&result.vertices, t);
            assert!(r.is_some_and(|r| r > 0.0));
        }
    }

    #[test]
    fn test_methods_differ_on_grid() {
        let point_cloud = grid_cloud(1.0, 6, 6);
        let poisson = generate_mesh(
            &point_cloud,
            &settings(SurfaceReconstructionMethod::Poisson),
        )
        .unwrap();
        let alpha_large = generate_mesh(
            &point_cloud,
            &SurfaceReconstructionSettings {
                method: SurfaceReconstructionMethod::AlphaShapes,
                alpha: 10.0,
                ..SurfaceReconstructionSettings::default()
            },
        )
        .unwrap();
        let alpha_small = generate_mesh(
            &point_cloud,
            &SurfaceReconstructionSettings {
                method: SurfaceReconstructionMethod::AlphaShapes,
                alpha: 0.3,
                ..SurfaceReconstructionSettings::default()
            },
        )
        .unwrap();
        // Large alpha keeps everything; small alpha rejects most triangles.
        assert_eq!(poisson.triangles.len(), alpha_large.triangles.len());
        assert!(alpha_small.triangles.len() < alpha_large.triangles.len());
        assert!(alpha_small.triangles.len() < poisson.triangles.len());
    }

    #[test]
    fn test_ball_pivoting_scale_filters() {
        let point_cloud = grid_cloud(1.0, 6, 6);
        let wide = generate_mesh(
            &point_cloud,
            &SurfaceReconstructionSettings {
                method: SurfaceReconstructionMethod::BallPivoting,
                scale: 2.0,
                ..SurfaceReconstructionSettings::default()
            },
        )
        .unwrap();
        let narrow = generate_mesh(
            &point_cloud,
            &SurfaceReconstructionSettings {
                method: SurfaceReconstructionMethod::BallPivoting,
                scale: 0.4,
                ..SurfaceReconstructionSettings::default()
            },
        )
        .unwrap();
        assert!(narrow.triangles.len() < wide.triangles.len());
    }

    #[test]
    fn test_watertight_tetrahedron() {
        // A closed tetrahedron: 4 vertices, 4 triangles, every edge shared twice.
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.5, 1.0, 0.0],
            [0.5, 0.5, 1.0],
        ];
        let triangles = vec![[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]];
        let metrics = compute_quality_metrics(&vertices, &triangles);
        assert!(metrics.watertight);
        assert_eq!(metrics.genus, 0);
    }

    #[test]
    fn test_open_disk_not_watertight() {
        // A single triangle is an open surface with one boundary component.
        let vertices = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let triangles = vec![[0, 1, 2]];
        let metrics = compute_quality_metrics(&vertices, &triangles);
        assert!(!metrics.watertight);
        assert_eq!(metrics.genus, 0);
    }

    #[test]
    fn test_genus_of_closed_surface() {
        // A cube surface (genus 0) triangulated: 8 vertices, 12 triangles.
        // V=8, E=18, F=12 -> chi = 8 - 18 + 12 = 2 -> genus = (2*1 - 2)/2 = 0.
        let cube_vertices = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        // Each cube face split into 2 triangles: 6 faces * 2 = 12 triangles.
        let cube_triangles = vec![
            // bottom z=0
            [0, 1, 2],
            [0, 2, 3],
            // top z=1
            [4, 6, 5],
            [4, 7, 6],
            // front y=0
            [0, 5, 1],
            [0, 4, 5],
            // back y=1
            [2, 3, 7],
            [2, 7, 6],
            // left x=0
            [0, 3, 4],
            [3, 7, 4],
            // right x=1
            [1, 5, 2],
            [5, 6, 2],
        ];
        let metrics = compute_quality_metrics(&cube_vertices, &cube_triangles);
        assert!(metrics.watertight, "cube surface should be watertight");
        assert_eq!(metrics.genus, 0, "cube surface has genus 0");
    }

    #[test]
    fn test_compute_quality_metrics() {
        let vertices = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let triangles = vec![[0, 1, 2]];
        let metrics = compute_quality_metrics(&vertices, &triangles);
        assert_eq!(metrics.vertex_count, 3);
        assert_eq!(metrics.triangle_count, 1);
        assert!(metrics.average_edge_length > 0.0);
    }

    #[test]
    fn test_collinear_points_rejected() {
        let point_cloud = cloud(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]);
        let result = generate_mesh(
            &point_cloud,
            &settings(SurfaceReconstructionMethod::Poisson),
        );
        assert!(result.is_err());
    }

    #[test]
    fn test_too_few_points_rejected() {
        let point_cloud = cloud(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]);
        let result = generate_mesh(
            &point_cloud,
            &settings(SurfaceReconstructionMethod::Poisson),
        );
        assert!(result.is_err());
    }
}
