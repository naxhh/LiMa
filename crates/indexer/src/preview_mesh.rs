//! A compact, decimated preview mesh for the browser viewer.
//!
//! Full slicer 3MFs can have millions of triangles and a model part bigger than 100 MB of XML.
//! The browser can't parse that without freezing, so the server reduces it with vertex
//! clustering and serves a few MB of positions, normals and indices instead.
//!
//! Coloured models keep their colours: vertices only merge with others of the same colour, so
//! the edge between two colours stays sharp.

use rustc_hash::{FxHashMap, FxHashSet};

use crate::model_thumbs::Tri;

/// `LMP1`: LiMa preview, version 1.
pub const MAGIC: [u8; 4] = *b"LMP1";
/// `LMP2`: like `LMP1`, with a colour per vertex between the normals and the indices.
pub const MAGIC_COLOUR: [u8; 4] = *b"LMP2";
/// Triangle budget for one preview.
pub const TARGET_TRIANGLES: usize = 200_000;

#[derive(Debug, Clone, Default)]
pub struct PreviewMesh {
    /// `x, y, z` per vertex.
    pub positions: Vec<f32>,
    /// Unit normals, one per vertex.
    pub normals: Vec<f32>,
    /// Triangle indices into the vertices above.
    pub indices: Vec<u32>,
    /// `r, g, b, 255` per vertex, or empty when the model has no colours.
    pub colours: Vec<u8>,
}

impl PreviewMesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len() / 3
    }
}

/// Reduces `tris` to about `max_triangles` with vertex clustering: nearby vertices become one,
/// then triangles that collapse are dropped. Fast, predictable, and good enough for an orbit preview.
///
/// `colours` has one colour per triangle, if the model has any.
pub fn build(tris: &[Tri], colours: Option<&[[u8; 3]]>, max_triangles: usize) -> PreviewMesh {
    let colours = colours.filter(|c| c.len() == tris.len());
    let Some((min, max)) = bounds(tris) else {
        return PreviewMesh::default();
    };
    let target = max_triangles.max(1_000);
    let span = (max[0] - min[0]).max(max[1] - min[1]).max(max[2] - min[2]);
    let mut cell = if span.is_finite() && span > 0.0 {
        span / 96.0
    } else {
        1.0
    };

    let mut best = cluster(tris, colours, min, cell);
    // Coarsen until it fits the budget.
    for _ in 0..16 {
        if best.triangle_count() <= target {
            break;
        }
        cell *= 1.6;
        best = cluster(tris, colours, min, cell);
    }
    // Spend the remaining budget on detail, but never cross the limit.
    for _ in 0..4 {
        if best.triangle_count() * 3 >= target {
            break;
        }
        let finer = cell / 1.5;
        let candidate = cluster(tris, colours, min, finer);
        if candidate.triangle_count() > target {
            break;
        }
        best = candidate;
        cell = finer;
    }
    best
}

fn bounds(tris: &[Tri]) -> Option<([f32; 3], [f32; 3])> {
    let mut min = [f32::MAX; 3];
    let mut max = [f32::MIN; 3];
    let mut any = false;
    for t in tris {
        for p in t {
            if !p.iter().all(|v| v.is_finite()) {
                continue;
            }
            any = true;
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
    }
    any.then_some((min, max))
}

fn cluster(tris: &[Tri], colours: Option<&[[u8; 3]]>, min: [f32; 3], cell: f32) -> PreviewMesh {
    let cell = cell.max(f32::EPSILON);
    let key_of = |p: [f32; 3], colour: u32| {
        (
            ((p[0] - min[0]) / cell).floor() as i64,
            ((p[1] - min[1]) / cell).floor() as i64,
            ((p[2] - min[2]) / cell).floor() as i64,
            colour,
        )
    };

    // A cell and, in a coloured model, the colour: vertices never merge across colours.
    let mut cells: FxHashMap<(i64, i64, i64, u32), u32> = FxHashMap::default();
    let mut vertex_colours: Vec<[u8; 3]> = Vec::new();
    let mut sum: Vec<[f64; 3]> = Vec::new();
    let mut normal_sum: Vec<[f64; 3]> = Vec::new();
    let mut count: Vec<u32> = Vec::new();
    let mut index: Vec<u32> = Vec::with_capacity(tris.len() * 3);
    let mut seen: FxHashSet<[u32; 3]> = FxHashSet::default();

    for (n, t) in tris.iter().enumerate() {
        if !t.iter().flatten().all(|v| v.is_finite()) {
            continue;
        }
        let colour = colours.map_or([0; 3], |c| c[n]);
        let packed = u32::from_be_bytes([0, colour[0], colour[1], colour[2]]);
        let face = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let ids = t.map(|p| {
            *cells.entry(key_of(p, packed)).or_insert_with(|| {
                let id = sum.len() as u32;
                vertex_colours.push(colour);
                sum.push([0.0; 3]);
                normal_sum.push([0.0; 3]);
                count.push(0);
                id
            })
        });
        if ids[0] == ids[1] || ids[0] == ids[2] || ids[1] == ids[2] {
            continue;
        }
        for (i, id) in ids.iter().enumerate() {
            let id = *id as usize;
            for axis in 0..3 {
                sum[id][axis] += t[i][axis] as f64;
                normal_sum[id][axis] += face[axis] as f64;
            }
            count[id] += 1;
        }
        let mut dedupe = ids;
        dedupe.sort_unstable();
        if seen.insert(dedupe) {
            index.extend_from_slice(&ids);
        }
    }

    // Triangles that collapsed left their corner cells with no triangle at all: drop those
    // vertices, or they would sit at the origin and stretch the model's bounds.
    let mut renumber = vec![u32::MAX; count.len()];
    let mut kept = 0u32;
    let mut positions = Vec::with_capacity(sum.len() * 3);
    let mut normals = Vec::with_capacity(sum.len() * 3);
    let mut colour_bytes = Vec::new();
    for (i, &c) in count.iter().enumerate() {
        if c == 0 {
            continue;
        }
        renumber[i] = kept;
        kept += 1;
        for &axis in &sum[i] {
            positions.push((axis / f64::from(c)) as f32);
        }
        let normal = &normal_sum[i];
        let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        if len > 1e-12 {
            for &axis in normal {
                normals.push((axis / len) as f32);
            }
        } else {
            normals.extend_from_slice(&[0.0, 0.0, 1.0]);
        }
        if colours.is_some() {
            let c = vertex_colours[i];
            colour_bytes.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    for id in &mut index {
        *id = renumber[*id as usize];
    }

    PreviewMesh {
        positions,
        normals,
        indices: index,
        colours: colour_bytes,
    }
}

/// Binary layout, little-endian: `LMP1`, vertex count `u32`, index count `u32`,
/// positions (`f32 × 3`), normals (`f32 × 3`), indices (`u32`).
/// A coloured mesh is `LMP2`, with the colours (`u8 × 4`, RGBA) between normals and indices.
pub fn encode(mesh: &PreviewMesh) -> Vec<u8> {
    let vertex_count = mesh.vertex_count() as u32;
    let index_count = mesh.indices.len() as u32;
    let mut out = Vec::with_capacity(
        12 + mesh.positions.len() * 8 + mesh.colours.len() + mesh.indices.len() * 4,
    );
    out.extend_from_slice(if mesh.colours.is_empty() {
        &MAGIC
    } else {
        &MAGIC_COLOUR
    });
    out.extend_from_slice(&vertex_count.to_le_bytes());
    out.extend_from_slice(&index_count.to_le_bytes());
    for value in &mesh.positions {
        out.extend_from_slice(&value.to_le_bytes());
    }
    for value in &mesh.normals {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&mesh.colours);
    for value in &mesh.indices {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Vec<Tri> {
        let v = |x: f32, y: f32, z: f32| [x * 10.0, y * 10.0, z * 10.0];
        let q = |a, b, c, d| [[a, b, c], [a, c, d]];
        [
            q(v(0., 0., 0.), v(1., 0., 0.), v(1., 1., 0.), v(0., 1., 0.)),
            q(v(0., 0., 1.), v(1., 0., 1.), v(1., 1., 1.), v(0., 1., 1.)),
            q(v(0., 0., 0.), v(1., 0., 0.), v(1., 0., 1.), v(0., 0., 1.)),
            q(v(0., 1., 0.), v(1., 1., 0.), v(1., 1., 1.), v(0., 1., 1.)),
            q(v(0., 0., 0.), v(0., 1., 0.), v(0., 1., 1.), v(0., 0., 1.)),
            q(v(1., 0., 0.), v(1., 1., 0.), v(1., 1., 1.), v(1., 0., 1.)),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn grid(n: usize) -> Vec<Tri> {
        let mut tris = Vec::new();
        let p = |x: usize, y: usize| [x as f32, y as f32, ((x * 7 + y * 13) % 5) as f32];
        for y in 0..n {
            for x in 0..n {
                let (a, b, c, d) = (p(x, y), p(x + 1, y), p(x + 1, y + 1), p(x, y + 1));
                tris.push([a, b, c]);
                tris.push([a, c, d]);
            }
        }
        tris
    }

    #[test]
    fn keeps_a_small_mesh() {
        let mesh = build(&cube(), None, TARGET_TRIANGLES);
        assert_eq!(mesh.triangle_count(), 12);
        assert_eq!(mesh.vertex_count(), 8);
        for n in mesh.normals.chunks(3) {
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-4, "normal length {len}");
        }
    }

    #[test]
    fn decimates_to_the_budget() {
        let mesh = build(&grid(150), None, 2_000);
        assert!(
            mesh.triangle_count() <= 2_000,
            "{} triangles",
            mesh.triangle_count()
        );
        assert!(mesh.triangle_count() > 100);
        assert_eq!(mesh.indices.len() % 3, 0);
        assert_eq!(mesh.positions.len(), mesh.normals.len());
        assert!(mesh.positions.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn encodes_a_readable_header() {
        let mesh = build(&cube(), None, TARGET_TRIANGLES);
        let bytes = encode(&mesh);
        assert_eq!(&bytes[..4], &MAGIC);
        assert_eq!(
            u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize,
            mesh.vertex_count()
        );
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize,
            mesh.indices.len()
        );
        assert_eq!(
            bytes.len(),
            12 + mesh.positions.len() * 4 + mesh.normals.len() * 4 + mesh.indices.len() * 4
        );
    }

    #[test]
    fn colours_stay_sharp_and_are_encoded() {
        // Two cube faces' worth of triangles, half red, half blue, sharing edges.
        let tris = cube();
        let colours: Vec<[u8; 3]> = (0..tris.len())
            .map(|i| if i < 6 { [255, 0, 0] } else { [0, 0, 255] })
            .collect();
        let mesh = build(&tris, Some(&colours), TARGET_TRIANGLES);
        assert_eq!(mesh.triangle_count(), 12);
        assert_eq!(mesh.colours.len(), mesh.vertex_count() * 4);
        // Every triangle's vertices carry that triangle's colour.
        for (t, want) in mesh.indices.chunks(3).zip(&colours) {
            for &v in t {
                let at = v as usize * 4;
                assert_eq!(&mesh.colours[at..at + 4], &[want[0], want[1], want[2], 255]);
            }
        }
        // Shared edges were split between the two colours.
        assert!(mesh.vertex_count() > 8);

        let bytes = encode(&mesh);
        assert_eq!(&bytes[..4], &MAGIC_COLOUR);
        assert_eq!(
            bytes.len(),
            12 + mesh.positions.len() * 8 + mesh.colours.len() + mesh.indices.len() * 4
        );
    }

    #[test]
    fn ignores_colours_that_do_not_match_the_triangles() {
        let mesh = build(&cube(), Some(&[[1, 2, 3]]), TARGET_TRIANGLES);
        assert!(mesh.colours.is_empty());
        assert_eq!(&encode(&mesh)[..4], &MAGIC);
    }

    #[test]
    fn drops_vertices_that_no_triangle_uses() {
        // Cells of 10: a sliver whose first two corners share a cell and whose far corner
        // sits in a cell of its own collapses, which would leave that corner as a vertex
        // nothing uses, at the origin.
        let mut tris = grid(20);
        for t in &mut tris {
            for p in t.iter_mut() {
                p[0] += 1000.0;
                p[1] += 1000.0;
            }
        }
        tris.push([
            [1100.4, 1000.0, 0.0],
            [1100.4001, 1000.0, 0.0],
            [1100.4, 1090.0, 0.0],
        ]);
        let mesh = cluster(&tris, None, [1000.0, 1000.0, 0.0], 10.0);
        let mut used = vec![false; mesh.vertex_count()];
        for &i in &mesh.indices {
            used[i as usize] = true;
        }
        assert!(
            used.iter().all(|&u| u),
            "every vertex is part of a triangle"
        );
        assert!(
            mesh.positions
                .chunks(3)
                .all(|p| p[0] >= 1000.0 && p[1] >= 1000.0)
        );
    }
}
