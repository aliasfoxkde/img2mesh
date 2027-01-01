//! Mesh decimation via quadric edge collapse.
//!
//! Reduces triangle count while preserving mesh shape by iteratively collapsing
//! edges with the lowest quadric error cost. Each vertex carries a quadric
//! (4×4 symmetric matrix) representing the sum of plane equations of its
//! adjacent faces; the optimal collapse position minimizes the combined quadric
//! error of the two endpoint vertices.
//!
//! Reference: Garland & Heckbert, "Surface Simplification Using Quadric Error
//! Metrics" (SIGGRAPH 1997).

use crate::reconstruction::MeshGenerationResult;

/// Errors produced by mesh decimation.
#[derive(Debug, thiserror::Error)]
pub enum DecimationError {
    /// The mesh already has at most the target triangle count.
    #[error("mesh already has {current} triangles, target is {target}")]
    AlreadyBelowTarget { current: usize, target: usize },
    /// The mesh is too small to decimate.
    #[error("mesh too small for decimation: {0} triangles")]
    TooSmall(usize),
    /// Decimation stalled before reaching the target.
    #[error("decimation stalled at {current} triangles (target {target})")]
    Stalled { current: usize, target: usize },
}

/// A 4×4 symmetric quadric matrix stored as 10 unique elements.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Quadric {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
    g: f64,
    h: f64,
    i: f64,
    j: f64,
}

impl Quadric {
    fn zero() -> Self {
        Self {
            a: 0.0,
            b: 0.0,
            c: 0.0,
            d: 0.0,
            e: 0.0,
            f: 0.0,
            g: 0.0,
            h: 0.0,
            i: 0.0,
            j: 0.0,
        }
    }

    /// Add the plane equation `n·x + d = 0` to this quadric (outer product n·nᵀ).
    fn add_plane(&mut self, nx: f64, ny: f64, nz: f64, d: f64) {
        self.a += nx * nx;
        self.b += nx * ny;
        self.c += nx * nz;
        self.d += nx * d;
        self.e += ny * ny;
        self.f += ny * nz;
        self.g += ny * d;
        self.h += nz * nz;
        self.i += nz * d;
        self.j += d * d;
    }

    /// Evaluate the quadric error at point (x, y, z, 1).
    fn error(&self, x: f64, y: f64, z: f64) -> f64 {
        self.a * x * x
            + 2.0 * self.b * x * y
            + 2.0 * self.c * x * z
            + 2.0 * self.d * x
            + self.e * y * y
            + 2.0 * self.f * y * z
            + 2.0 * self.g * y
            + self.h * z * z
            + 2.0 * self.i * z
            + self.j
    }

    /// Solve for the optimal point minimizing this quadric (Cramer's rule on the 3×3 upper-left).
    fn optimal_point(&self) -> Option<[f64; 3]> {
        let det = self.a * (self.e * self.h - self.f * self.f)
            - self.b * (self.b * self.h - self.f * self.c)
            + self.c * (self.b * self.f - self.e * self.c);
        if det.abs() < 1e-12 {
            return None;
        }
        let inv_det = 1.0 / det;
        let x = inv_det
            * (-(self.d * (self.e * self.h - self.f * self.f)
                - self.b * (self.g * self.h - self.f * self.i)
                + self.c * (self.g * self.f - self.e * self.i)));
        let y = inv_det
            * (self.a * (self.g * self.h - self.f * self.i)
                - self.d * (self.b * self.h - self.f * self.c)
                + self.c * (self.b * self.i - self.g * self.c));
        let z = inv_det
            * (-(self.a * (self.g * self.f - self.e * self.i)
                - self.b * (self.g * self.h - self.f * self.i)
                - self.d * (self.a * self.h - self.f * self.f)));
        Some([x, y, z])
    }
}

/// An edge in the mesh with its collapse cost.
#[derive(Debug, Clone)]
struct Edge {
    v1: usize,
    v2: usize,
    cost: f64,
    position: [f64; 3],
}

/// Decimate a mesh to the target triangle count using quadric edge collapse.
///
/// `mesh` is the input mesh; `target_triangles` is the desired triangle count
/// after decimation. The function returns a new mesh with at most the target
/// triangle count. If the mesh cannot be reduced further without creating
/// degenerate faces, a [`DecimationError::Stalled`] error is returned.
pub fn decimate_mesh(
    mesh: &MeshGenerationResult,
    target_triangles: usize,
) -> Result<MeshGenerationResult, DecimationError> {
    let current = mesh.triangles.len();
    if current <= target_triangles {
        return Err(DecimationError::AlreadyBelowTarget {
            current,
            target: target_triangles,
        });
    }
    if current < 4 {
        return Err(DecimationError::TooSmall(current));
    }

    let mut vertices = mesh.vertices.clone();
    let mut triangles = mesh.triangles.clone();
    let mut n = vertices.len();

    // Weld coincident vertices so the mesh is topologically connected.
    // Imported meshes (OBJ/STL/GLB) commonly store one vertex per triangle
    // corner; quadric edge collapse requires shared vertices to be meaningful.
    // This is a no-op for meshes that already share vertices.
    {
        let mut min = [f64::MAX; 3];
        let mut max = [f64::MIN; 3];
        for p in &vertices {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let diag =
            ((max[0] - min[0]).powi(2) + (max[1] - min[1]).powi(2) + (max[2] - min[2]).powi(2))
                .sqrt();
        let eps = if diag > 0.0 { diag * 1e-6 } else { 1e-9 };
        let mut weld_keys: std::collections::HashMap<(i64, i64, i64), usize> =
            std::collections::HashMap::new();
        let mut weld_map = vec![0usize; n];
        let mut welded: Vec<[f64; 3]> = Vec::new();
        for (i, p) in vertices.iter().enumerate() {
            let key = (
                ((p[0] - min[0]) / eps).round() as i64,
                ((p[1] - min[1]) / eps).round() as i64,
                ((p[2] - min[2]) / eps).round() as i64,
            );
            match weld_keys.entry(key) {
                std::collections::hash_map::Entry::Occupied(e) => {
                    weld_map[i] = *e.get();
                }
                std::collections::hash_map::Entry::Vacant(e) => {
                    weld_map[i] = welded.len();
                    welded.push(*p);
                    e.insert(welded.len() - 1);
                }
            }
        }
        vertices = welded;
        for tri in &mut triangles {
            tri[0] = weld_map[tri[0] as usize] as u32;
            tri[1] = weld_map[tri[1] as usize] as u32;
            tri[2] = weld_map[tri[2] as usize] as u32;
        }
        triangles.retain(|tri| tri[0] != tri[1] && tri[1] != tri[2] && tri[0] != tri[2]);
        n = vertices.len();
    }

    // Build vertex-to-quadric mapping.
    let mut quadrics = vec![Quadric::zero(); n];
    for tri in &triangles {
        let [i0, i1, i2] = *tri;
        let (i0, i1, i2) = (i0 as usize, i1 as usize, i2 as usize);
        let p0 = vertices[i0];
        let p1 = vertices[i1];
        let p2 = vertices[i2];
        // Plane equation: n·x + d = 0 where n is the unit normal.
        let u = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let v = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
        let nx = u[1] * v[2] - u[2] * v[1];
        let ny = u[2] * v[0] - u[0] * v[2];
        let nz = u[0] * v[1] - u[1] * v[0];
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        if len < 1e-12 {
            continue; // Degenerate face.
        }
        let (nx, ny, nz) = (nx / len, ny / len, nz / len);
        let d = -(nx * p0[0] + ny * p0[1] + nz * p0[2]);
        quadrics[i0].add_plane(nx, ny, nz, d);
        quadrics[i1].add_plane(nx, ny, nz, d);
        quadrics[i2].add_plane(nx, ny, nz, d);
    }

    // Build edge list with costs.
    let mut edges: Vec<Edge> = Vec::new();
    let mut edge_set = std::collections::HashSet::new();
    for tri in &triangles {
        for &(a, b) in &[(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            let (a, b) = (a as usize, b as usize);
            let key = if a < b { (a, b) } else { (b, a) };
            if edge_set.insert(key) {
                let cost = quadrics[key.0].error(
                    vertices[key.0][0],
                    vertices[key.0][1],
                    vertices[key.0][2],
                ) + quadrics[key.1].error(
                    vertices[key.1][0],
                    vertices[key.1][1],
                    vertices[key.1][2],
                );
                let position = [
                    (vertices[key.0][0] + vertices[key.1][0]) * 0.5,
                    (vertices[key.0][1] + vertices[key.1][1]) * 0.5,
                    (vertices[key.0][2] + vertices[key.1][2]) * 0.5,
                ];
                edges.push(Edge {
                    v1: key.0,
                    v2: key.1,
                    cost,
                    position,
                });
            }
        }
    }

    // Sort edges by cost (ascending).
    edges.sort_by(|a, b| {
        a.cost
            .partial_cmp(&b.cost)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Collapse edges until target is reached.
    // Union-find tracks which surviving vertex each original vertex merged into.
    let mut parent: Vec<usize> = (0..n).collect();
    let find = |x: usize, parent: &mut Vec<usize>| -> usize {
        let mut root = x;
        while parent[root] != root {
            root = parent[root];
        }
        let mut cur = x;
        while cur != root {
            let next = parent[cur];
            parent[cur] = root;
            cur = next;
        }
        root
    };
    let active_edges = edges;
    let mut edge_index = 0;

    while triangles.len() > target_triangles && edge_index < active_edges.len() {
        let edge = active_edges[edge_index].clone();
        edge_index += 1;

        let v1 = find(edge.v1, &mut parent);
        let v2 = find(edge.v2, &mut parent);
        if v1 == v2 {
            continue; // Already collapsed into the same vertex.
        }

        // Compute optimal position for the collapsed vertex.
        let combined = Quadric {
            a: quadrics[edge.v1].a + quadrics[edge.v2].a,
            b: quadrics[edge.v1].b + quadrics[edge.v2].b,
            c: quadrics[edge.v1].c + quadrics[edge.v2].c,
            d: quadrics[edge.v1].d + quadrics[edge.v2].d,
            e: quadrics[edge.v1].e + quadrics[edge.v2].e,
            f: quadrics[edge.v1].f + quadrics[edge.v2].f,
            g: quadrics[edge.v1].g + quadrics[edge.v2].g,
            h: quadrics[edge.v1].h + quadrics[edge.v2].h,
            i: quadrics[edge.v1].i + quadrics[edge.v2].i,
            j: quadrics[edge.v1].j + quadrics[edge.v2].j,
        };
        let new_pos = combined.optimal_point().unwrap_or(edge.position);

        // Collapse: remap v2 to v1 in every triangle, then drop degenerate faces.
        let v1_u32 = v1 as u32;
        let v2_u32 = v2 as u32;
        let mut new_triangles = Vec::with_capacity(triangles.len());
        for tri in &triangles {
            let mut new_tri = *tri;
            if new_tri[0] == v2_u32 {
                new_tri[0] = v1_u32;
            }
            if new_tri[1] == v2_u32 {
                new_tri[1] = v1_u32;
            }
            if new_tri[2] == v2_u32 {
                new_tri[2] = v1_u32;
            }
            if new_tri[0] == new_tri[1] || new_tri[1] == new_tri[2] || new_tri[0] == new_tri[2] {
                continue; // Degenerate after remap.
            }
            new_triangles.push(new_tri);
        }
        triangles = new_triangles;

        // Move v1 to the optimal position and merge v2 into v1.
        vertices[v1] = new_pos;
        parent[v2] = v1;
    }

    if triangles.len() > target_triangles {
        return Err(DecimationError::Stalled {
            current: triangles.len(),
            target: target_triangles,
        });
    }

    // Compact vertices: keep only vertices referenced by surviving triangles.
    let mut referenced = vec![false; n];
    for tri in &triangles {
        referenced[tri[0] as usize] = true;
        referenced[tri[1] as usize] = true;
        referenced[tri[2] as usize] = true;
    }
    let mut compact_map = vec![usize::MAX; n];
    let mut compact_vertices = Vec::new();
    for i in 0..n {
        if referenced[i] {
            compact_map[i] = compact_vertices.len();
            compact_vertices.push(vertices[i]);
        }
    }
    let compact_triangles: Vec<[u32; 3]> = triangles
        .iter()
        .map(|tri| {
            [
                compact_map[tri[0] as usize] as u32,
                compact_map[tri[1] as usize] as u32,
                compact_map[tri[2] as usize] as u32,
            ]
        })
        .collect();

    Ok(MeshGenerationResult {
        vertices: compact_vertices,
        triangles: compact_triangles,
        normals: Vec::new(),
        uvs: Vec::new(),
        method: mesh.method,
        quality: mesh.quality.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quadric_zero_error() {
        let q = Quadric::zero();
        assert_eq!(q.error(1.0, 2.0, 3.0), 0.0);
    }

    #[test]
    fn test_quadric_add_plane() {
        let mut q = Quadric::zero();
        // Plane: z = 0 (normal [0, 0, 1], d = 0)
        q.add_plane(0.0, 0.0, 1.0, 0.0);
        // Error at (1, 2, 0) should be 0 (point is on the plane)
        assert!(q.error(1.0, 2.0, 0.0).abs() < 1e-9);
        // Error at (1, 2, 1) should be 1 (distance from plane squared)
        assert!((q.error(1.0, 2.0, 1.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn test_quadric_optimal_point() {
        let mut q = Quadric::zero();
        // Two planes: z = 0 and z = 2 (parallel planes have singular 3×3 matrix)
        q.add_plane(0.0, 0.0, 1.0, 0.0);
        q.add_plane(0.0, 0.0, 1.0, -2.0);
        // Optimal point is undefined for parallel planes (singular matrix)
        assert!(q.optimal_point().is_none());

        // Non-parallel planes: x = 0 and y = 0 (still singular: z row/col is zero)
        let mut q2 = Quadric::zero();
        q2.add_plane(1.0, 0.0, 0.0, 0.0);
        q2.add_plane(0.0, 1.0, 0.0, 0.0);
        // Optimal point is undefined (singular matrix)
        assert!(q2.optimal_point().is_none());

        // Three non-parallel planes: x = 0, y = 0, z = 0
        let mut q3 = Quadric::zero();
        q3.add_plane(1.0, 0.0, 0.0, 0.0);
        q3.add_plane(0.0, 1.0, 0.0, 0.0);
        q3.add_plane(0.0, 0.0, 1.0, 0.0);
        // Optimal point should be at origin
        let opt = q3.optimal_point().unwrap();
        assert!(opt[0].abs() < 1e-6 && opt[1].abs() < 1e-6 && opt[2].abs() < 1e-6);
    }

    #[test]
    fn test_decimate_already_below_target() {
        let mesh = MeshGenerationResult {
            vertices: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
            normals: Vec::new(),
            uvs: Vec::new(),
            method: crate::reconstruction::SurfaceReconstructionMethod::AlphaShapes,
            quality: crate::reconstruction::MeshQualityMetrics {
                vertex_count: 3,
                triangle_count: 1,
                watertight: false,
                genus: 0,
                average_edge_length: 1.0,
                bounding_box: [0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
            },
        };
        let result = decimate_mesh(&mesh, 2);
        assert!(matches!(
            result,
            Err(DecimationError::AlreadyBelowTarget {
                current: 1,
                target: 2
            })
        ));
    }

    #[test]
    fn test_decimate_too_small() {
        let mesh = MeshGenerationResult {
            vertices: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
            normals: Vec::new(),
            uvs: Vec::new(),
            method: crate::reconstruction::SurfaceReconstructionMethod::AlphaShapes,
            quality: crate::reconstruction::MeshQualityMetrics {
                vertex_count: 3,
                triangle_count: 1,
                watertight: false,
                genus: 0,
                average_edge_length: 1.0,
                bounding_box: [0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
            },
        };
        let result = decimate_mesh(&mesh, 0);
        assert!(matches!(result, Err(DecimationError::TooSmall(1))));
    }

    #[test]
    fn test_decimate_simple_mesh() {
        // Build a simple mesh: a tetrahedron (4 triangles).
        let mesh = MeshGenerationResult {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.5, 1.0, 0.0],
                [0.5, 0.5, 1.0],
            ],
            triangles: vec![[0, 1, 2], [0, 1, 3], [1, 2, 3], [0, 2, 3]],
            normals: Vec::new(),
            uvs: Vec::new(),
            method: crate::reconstruction::SurfaceReconstructionMethod::AlphaShapes,
            quality: crate::reconstruction::MeshQualityMetrics {
                vertex_count: 4,
                triangle_count: 4,
                watertight: true,
                genus: 0,
                average_edge_length: 1.0,
                bounding_box: [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            },
        };
        // Decimate to 2 triangles.
        let result = decimate_mesh(&mesh, 2);
        // A tetrahedron has 4 triangles; decimating to 2 may stall if the mesh
        // cannot be reduced further without degenerate faces.
        match result {
            Ok(decimated) => {
                assert!(decimated.triangles.len() <= 2);
                assert!(decimated.vertices.len() <= 3);
            }
            Err(DecimationError::Stalled { current, target: 2 }) => {
                // Stalled is acceptable for small meshes.
                assert!(current >= 2);
            }
            Err(e) => panic!("unexpected error: {e}"),
        }
    }
}
