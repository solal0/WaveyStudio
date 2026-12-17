//! wavey: Smart UV unwrap, after Blender's Smart UV Project. Faces are
//! grouped into islands that stay within an angle of their seed face, each
//! island is projected flat along that face's normal, and the islands are
//! packed into the unit square, largest first.

use std::collections::HashMap;

/// A mesh's new UV layout. Vertices on a seam are split, so each new vertex
/// names the original one it copies.
#[derive(Debug, Clone, PartialEq)]
pub struct Unwrapped {
    /// The original vertex each new vertex copies.
    pub source: Vec<u32>,
    /// Each new vertex's UV, inside `0..=1`.
    pub uvs: Vec<[f32; 2]>,
    /// The triangles, over the new vertices.
    pub triangles: Vec<[u32; 3]>,
    /// How many flat pieces the surface was cut into.
    pub islands: usize,
}

type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn normalized(a: V3) -> V3 {
    let len = dot(a, a).sqrt();
    if len > 0.0 {
        [a[0] / len, a[1] / len, a[2] / len]
    } else {
        [0.0; 3]
    }
}

/// Unwraps `triangles` over `positions`. Faces join an island while their
/// normal is within `angle_limit` degrees of its seed's; `margin` is the gap
/// between islands, as a share of the square's side.
pub fn smart_unwrap(
    positions: &[V3],
    triangles: &[[u32; 3]],
    angle_limit: f32,
    margin: f32,
) -> Unwrapped {
    let cos_limit = angle_limit.to_radians().cos();
    // Weld by position, so a mesh already split along its old seams still
    // grows islands across them.
    let (min, max) = positions.iter().fold(
        ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]),
        |(lo, hi), p| {
            (
                std::array::from_fn(|a| lo[a].min(p[a])),
                std::array::from_fn(|a| hi[a].max(p[a])),
            )
        },
    );
    let quantum = (dot(sub(max, min), sub(max, min)).sqrt() * 1e-5).max(f32::MIN_POSITIVE);
    let mut welds: HashMap<[i64; 3], u32> = HashMap::new();
    let welded: Vec<u32> = positions
        .iter()
        .map(|p| {
            let key = std::array::from_fn(|a| (p[a] / quantum).round() as i64);
            let next = welds.len() as u32;
            *welds.entry(key).or_insert(next)
        })
        .collect();

    let area_normals: Vec<V3> = triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| positions[i as usize]);
            cross(sub(b, a), sub(c, a))
        })
        .collect();
    let normals: Vec<V3> = area_normals.iter().map(|n| normalized(*n)).collect();
    let mut by_edge: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for (f, t) in triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (welded[t[k] as usize], welded[t[(k + 1) % 3] as usize]);
            by_edge
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push(f as u32);
        }
    }

    // Islands, seeded from the biggest faces first.
    let mut order: Vec<usize> = (0..triangles.len()).collect();
    order.sort_by(|&a, &b| {
        dot(area_normals[b], area_normals[b]).total_cmp(&dot(area_normals[a], area_normals[a]))
    });
    let mut island_of = vec![usize::MAX; triangles.len()];
    let mut islands: Vec<(V3, Vec<usize>)> = Vec::new();
    for seed in order {
        if island_of[seed] != usize::MAX {
            continue;
        }
        let id = islands.len();
        let axis = normals[seed];
        let mut faces = vec![seed];
        island_of[seed] = id;
        let mut i = 0;
        while i < faces.len() {
            let t = triangles[faces[i]];
            i += 1;
            for k in 0..3 {
                let (a, b) = (welded[t[k] as usize], welded[t[(k + 1) % 3] as usize]);
                for &next in &by_edge[&(a.min(b), a.max(b))] {
                    let next = next as usize;
                    if island_of[next] == usize::MAX && dot(normals[next], axis) >= cos_limit {
                        island_of[next] = id;
                        faces.push(next);
                    }
                }
            }
        }
        islands.push((axis, faces));
    }

    // Project each island flat, then shelf-pack the rectangles.
    struct Flat {
        corners: HashMap<u32, [f32; 2]>,
        lo: [f32; 2],
        size: [f32; 2],
    }
    let flats: Vec<Flat> = islands
        .iter()
        .map(|(axis, faces)| {
            let axis = if dot(*axis, *axis) > 0.0 {
                *axis
            } else {
                [0.0, 0.0, 1.0]
            };
            let helper = if axis[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let u = normalized(cross(helper, axis));
            let v = cross(axis, u);
            let mut corners = HashMap::new();
            for &f in faces {
                for i in triangles[f] {
                    let p = positions[i as usize];
                    corners.entry(i).or_insert([dot(p, u), dot(p, v)]);
                }
            }
            let mut lo = [f32::INFINITY; 2];
            let mut hi = [f32::NEG_INFINITY; 2];
            for c in corners.values() {
                for a in 0..2 {
                    lo[a] = lo[a].min(c[a]);
                    hi[a] = hi[a].max(c[a]);
                }
            }
            Flat {
                corners,
                lo,
                size: [hi[0] - lo[0], hi[1] - lo[1]],
            }
        })
        .collect();
    let total: f32 = flats.iter().map(|f| f.size[0] * f.size[1]).sum();
    let gap = margin * total.sqrt().max(f32::MIN_POSITIVE);
    let mut by_height: Vec<usize> = (0..flats.len()).collect();
    by_height.sort_by(|&a, &b| flats[b].size[1].total_cmp(&flats[a].size[1]));
    let widest = flats.iter().map(|f| f.size[0]).fold(0.0, f32::max);
    let row = (total.sqrt() * 1.1).max(widest) + 2.0 * gap;
    let mut at = vec![[0.0f32; 2]; flats.len()];
    let (mut x, mut y, mut shelf, mut used_width) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for &i in &by_height {
        let [w, h] = flats[i].size.map(|s| s + 2.0 * gap);
        if x > 0.0 && x + w > row {
            x = 0.0;
            y += shelf;
            shelf = 0.0;
        }
        at[i] = [x + gap, y + gap];
        x += w;
        used_width = used_width.max(x);
        shelf = shelf.max(h);
    }
    let side = used_width.max(y + shelf).max(f32::MIN_POSITIVE);

    let mut out = Unwrapped {
        source: Vec::new(),
        uvs: Vec::new(),
        triangles: Vec::new(),
        islands: islands.len(),
    };
    for (id, (_, faces)) in islands.iter().enumerate() {
        let flat = &flats[id];
        let mut index: HashMap<u32, u32> = HashMap::new();
        for &f in faces {
            let corner = triangles[f].map(|i| {
                *index.entry(i).or_insert_with(|| {
                    let c = flat.corners[&i];
                    out.source.push(i);
                    out.uvs.push(std::array::from_fn(|a| {
                        ((c[a] - flat.lo[a] + at[id][a]) / side).clamp(0.0, 1.0)
                    }));
                    out.uvs.len() as u32 - 1
                })
            });
            out.triangles.push(corner);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit cube with one vertex per corner, as a welded export has it.
    fn cube() -> (Vec<V3>, Vec<[u32; 3]>) {
        let positions = (0..8)
            .map(|i| [(i & 1) as f32, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32])
            .collect();
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let triangles = quads
            .iter()
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .collect();
        (positions, triangles)
    }

    #[test]
    fn a_cube_unwraps_to_six_separate_square_islands_inside_the_unit_square() {
        let (positions, triangles) = cube();
        let out = smart_unwrap(&positions, &triangles, 66.0, 0.02);
        assert_eq!(out.triangles.len(), 12);
        assert_eq!(out.islands, 6);
        // Each face keeps its four corners: 6 islands of 4 vertices.
        assert_eq!(out.uvs.len(), 24);
        assert!(out
            .uvs
            .iter()
            .all(|uv| uv.iter().all(|c| (0.0..=1.0).contains(c))));
        // The islands' boxes do not overlap.
        let boxes: Vec<[f32; 4]> = out
            .triangles
            .chunks(2)
            .map(|quad| {
                let uvs: Vec<[f32; 2]> = quad
                    .iter()
                    .flatten()
                    .map(|&i| out.uvs[i as usize])
                    .collect();
                let lo = |a: usize| uvs.iter().map(|u| u[a]).fold(f32::INFINITY, f32::min);
                let hi = |a: usize| uvs.iter().map(|u| u[a]).fold(f32::NEG_INFINITY, f32::max);
                [lo(0), lo(1), hi(0), hi(1)]
            })
            .collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(
                (a[2] - a[0] - (a[3] - a[1])).abs() < 1e-4,
                "a cube face stays square"
            );
            for b in &boxes[i + 1..] {
                let apart = a[2] <= b[0] + 1e-5
                    || b[2] <= a[0] + 1e-5
                    || a[3] <= b[1] + 1e-5
                    || b[3] <= a[1] + 1e-5;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
        // Every new vertex copies an original one at the same corner.
        assert!(out.source.iter().all(|&s| (s as usize) < positions.len()));
    }

    #[test]
    fn a_gently_bent_strip_stays_one_island() {
        let positions = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 2.0, 0.3],
            [1.0, 2.0, 0.3],
        ];
        let triangles = vec![[0, 1, 3], [0, 3, 2], [2, 3, 5], [2, 5, 4]];
        let out = smart_unwrap(&positions, &triangles, 66.0, 0.0);
        assert_eq!(out.uvs.len(), 6, "no seam: no vertex split");
    }
}
