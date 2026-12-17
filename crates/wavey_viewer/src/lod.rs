//! wavey: level of detail. Each mesh gets lighter index lists, built where
//! it is decoded (on the loader's workers, never the render thread), that
//! reuse its own vertex buffer; the main pass draws an instance through the
//! list its size on screen earns, and skips one too small to see.
//!
//! The settings are process-wide, as the quality level effectively is: the
//! editor's viewport and every Local Run window share one renderer setup.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, LazyLock, RwLock};

use wavey_assets::AssetRef;

/// What the user set in Settings › Viewport › Level of detail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LodSettings {
    /// Lighter meshes for far objects.
    pub enabled: bool,
    /// How far detail is kept: 2.0 keeps each level twice as far.
    pub distance_scale: f32,
    /// Objects smaller than this on screen (radius, in pixels) are not
    /// drawn at all; 0 draws everything.
    pub detail_cull_px: f32,
    /// Studs past which nothing is drawn: 0 keeps the quality level's own,
    /// infinity draws the whole world.
    pub render_distance: f32,
}

impl Default for LodSettings {
    fn default() -> Self {
        LodSettings {
            enabled: true,
            distance_scale: 1.0,
            detail_cull_px: 1.0,
            render_distance: 0.0,
        }
    }
}

static SETTINGS: RwLock<LodSettings> = RwLock::new(LodSettings {
    enabled: true,
    distance_scale: 1.0,
    detail_cull_px: 1.0,
    render_distance: 0.0,
});

/// Applies `settings` from the next frame on.
pub fn set(settings: LodSettings) {
    *SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = settings;
}

pub(crate) fn current() -> LodSettings {
    *SETTINGS.read().unwrap_or_else(|e| e.into_inner())
}

/// A mesh's coarser levels: `indices` holds them back to back, `ranges`
/// says where each one is, finest first (level 1 onwards).
#[derive(Debug, Default)]
pub(crate) struct Lods {
    pub(crate) indices: Vec<u32>,
    pub(crate) ranges: Vec<Range<u32>>,
}

/// Below this many triangles a mesh is already cheap.
const MIN_TRIANGLES: usize = 256;
/// Each level's share of the full mesh's triangles, and the shape error
/// (relative to the mesh's size) it may cost.
const LEVELS: [(f32, f32); 3] = [(0.5, 0.01), (0.2, 0.03), (0.06, 0.1)];
/// On-screen radius (pixels) below which each level is drawn.
const LEVEL_PX: [f32; 3] = [90.0, 30.0, 10.0];

// shortcut: kept for the process's life, one entry per distinct mesh;
// evict with the asset cache if long sessions over many worlds need it.
static CACHE: LazyLock<RwLock<HashMap<AssetRef, Arc<Lods>>>> = LazyLock::new(Default::default);

/// Builds and keeps `reference`'s levels.
pub(crate) fn build(reference: &AssetRef, mesh: &wavey_mesh::Mesh) {
    if mesh.indices.len() / 3 < MIN_TRIANGLES {
        return;
    }
    let lods = simplify(mesh);
    if lods.ranges.is_empty() {
        return;
    }
    CACHE
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(reference.clone(), Arc::new(lods));
}

pub(crate) fn of(reference: &AssetRef) -> Option<Arc<Lods>> {
    CACHE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(reference)
        .cloned()
}

fn simplify(mesh: &wavey_mesh::Mesh) -> Lods {
    let positions: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.position).collect();
    let full = mesh.indices.len();
    let mut lods = Lods::default();
    let mut previous = full;
    for (share, error) in LEVELS {
        let target = ((full as f32 * share) as usize / 3 * 3).max(3);
        let level = meshopt::simplify_decoder(
            &mesh.indices,
            &positions,
            target,
            error,
            meshopt::SimplifyOptions::None,
            None,
        );
        // A level that barely shrinks is not worth a draw of its own, and
        // the shape will not give more past it either.
        if level.is_empty() || level.len() * 10 > previous * 9 {
            break;
        }
        let start = lods.indices.len() as u32;
        lods.indices.extend_from_slice(&level);
        lods.ranges.push(start..lods.indices.len() as u32);
        previous = level.len();
    }
    lods
}

/// The level an object `pixels` in radius on screen is drawn at, out of
/// `levels` (the full mesh being level 0).
pub(crate) fn level(pixels: f32, levels: usize, settings: &LodSettings) -> usize {
    if !settings.enabled || levels <= 1 {
        return 0;
    }
    let pixels = pixels * settings.distance_scale.max(0.01);
    LEVEL_PX
        .iter()
        .take_while(|&&below| pixels < below)
        .count()
        .min(levels - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sphere(segments: u32, rings: u32) -> wavey_mesh::Mesh {
        let mut vertices = Vec::new();
        for r in 0..=rings {
            let theta = std::f32::consts::PI * r as f32 / rings as f32;
            for s in 0..=segments {
                let phi = std::f32::consts::TAU * s as f32 / segments as f32;
                let p = [
                    theta.sin() * phi.cos(),
                    theta.cos(),
                    theta.sin() * phi.sin(),
                ];
                vertices.push(wavey_mesh::Vertex {
                    position: p,
                    normal: p,
                    uv: [0.0; 2],
                    color: [255; 4],
                });
            }
        }
        let mut indices = Vec::new();
        for r in 0..rings {
            for s in 0..segments {
                let a = r * (segments + 1) + s;
                let b = a + segments + 1;
                indices.extend([a, b, a + 1, a + 1, b, b + 1]);
            }
        }
        wavey_mesh::Mesh {
            version: (2, 0),
            bounds: wavey_mesh::Aabb {
                min: [-1.0; 3],
                max: [1.0; 3],
            },
            vertices,
            indices,
            lods: Vec::new(),
        }
    }

    #[test]
    fn each_level_is_lighter_and_indexes_the_same_vertices() {
        let mesh = sphere(64, 32);
        let lods = simplify(&mesh);
        assert!(!lods.ranges.is_empty());
        let mut previous = mesh.indices.len() as u32;
        for range in &lods.ranges {
            let len = range.end - range.start;
            assert!(len < previous && len % 3 == 0, "{len} after {previous}");
            previous = len;
        }
        let count = mesh.vertices.len() as u32;
        assert!(lods.indices.iter().all(|&i| i < count));
    }

    #[test]
    fn small_on_screen_picks_a_coarser_level() {
        let on = LodSettings::default();
        assert_eq!(level(500.0, 4, &on), 0);
        assert_eq!(level(50.0, 4, &on), 1);
        assert_eq!(level(5.0, 4, &on), 3);
        // Kept further: the same size reads as twice as big.
        let far = LodSettings {
            distance_scale: 2.0,
            ..on
        };
        assert_eq!(level(50.0, 4, &far), 0);
        let off = LodSettings {
            enabled: false,
            ..on
        };
        assert_eq!(level(5.0, 4, &off), 0);
        assert_eq!(level(5.0, 2, &on), 1);
    }
}
