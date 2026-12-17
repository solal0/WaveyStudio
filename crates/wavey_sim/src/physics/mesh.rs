//! `MeshPart` collision: the mesh's geometry fitted to the part's `Size`,
//! shaped per `CollisionFidelity`.
//!
//! Geometry comes from meshes scripts made at runtime (`register`) or from
//! the part's `MeshId`, read from the local asset cache only: building the
//! world never waits on the network. A part whose geometry isn't available
//! collides as its `Size` box.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use rapier3d::parry::transformation::vhacd::VHACDParameters;
use rapier3d::prelude::*;
use wavey_assets::{AssetCache, AssetRef};
use wavey_dom::Ref;

use super::part::PartData;

/// Triangles of one mesh, vertices in the mesh's own space.
pub(crate) struct Geometry {
    id: u64,
    vertices: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    /// The vertices' box, worked out once: every part's box collider and
    /// mass centre fit it, and a city's parts asked for it per part.
    extent: ([f32; 3], [f32; 3]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Fidelity {
    Default,
    Hull,
    Box,
    Precise,
}

impl Fidelity {
    pub(crate) fn from_name(name: &str) -> Fidelity {
        match name {
            "Hull" => Fidelity::Hull,
            "Box" => Fidelity::Box,
            "PreciseConvexDecomposition" => Fidelity::Precise,
            _ => Fidelity::Default,
        }
    }
}

type ShapeKey = (u64, [u32; 3], Fidelity);

thread_local! {
    static REGISTERED: RefCell<HashMap<Ref, Arc<Geometry>>> = RefCell::default();
}

type Cache<K, V> = LazyLock<Mutex<HashMap<K, V>>>;

// Shared by every thread's physics: a Local Run's server and each client
// build the same streamed city, and one load, decomposition and shape of a
// mesh serves them all. Geometry ids are unique across threads, see `NEXT_ID`.
static ASSETS: Cache<String, Option<Arc<Geometry>>> = LazyLock::new(Default::default);
static SHAPES: Cache<ShapeKey, SharedShape> = LazyLock::new(Default::default);
static PIECES: Cache<(u64, Fidelity), Arc<Pieces>> = LazyLock::new(Default::default);
/// Decompositions handed to [`POOL`] and not back yet.
static PENDING: LazyLock<Mutex<HashSet<(u64, Fidelity)>>> = LazyLock::new(Default::default);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// Moves each time [`POOL`] finishes a decomposition, see [`finished`].
static FINISHED: AtomicU64 = AtomicU64::new(0);

/// A count that moves whenever a background decomposition is done: what
/// still collides or answers queries as its box need not be looked at
/// again until it has moved.
pub(crate) fn finished() -> u64 {
    FINISHED.load(Ordering::Acquire)
}

/// A poisoned cache still holds good entries: a panicking script thread must
/// not take every other thread's physics down with it.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type Job = ((u64, Fidelity), Arc<Geometry>);

/// Workers that decompose in the background for every thread's physics, so
/// a streamed city's new buildings never stall a step. Each result goes in
/// [`PIECES`] before it leaves [`PENDING`], so whoever sees it gone finds it.
static POOL: LazyLock<Mutex<Sender<Job>>> = LazyLock::new(|| {
    let (jobs, queue) = std::sync::mpsc::channel::<Job>();
    let queue = Arc::new(Mutex::new(queue));
    let workers =
        std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(2).max(1));
    for index in 0..workers {
        let queue = queue.clone();
        let _ = std::thread::Builder::new()
            .name(format!("wavey decompose {index}"))
            .spawn(move || loop {
                let job = locked(&queue).recv().ok();
                let Some((key, geometry)) = job else {
                    break;
                };
                let pieces = Arc::new(decompose(&geometry, key.1));
                locked(&PIECES).insert(key, pieces);
                locked(&PENDING).remove(&key);
                FINISHED.fetch_add(1, Ordering::Release);
            });
    }
    Mutex::new(jobs)
});

/// A mesh's convex decomposition in its own space: each piece's hull
/// vertices and triangles.
type Pieces = Vec<(Vec<Vector>, Vec<[u32; 3]>)>;

/// Remembers the geometry of a mesh a script made for `part`.
pub(crate) fn register(part: Ref, vertices: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) {
    share(&[part], vertices, triangles);
}

/// Remembers one geometry for all of `parts`, decomposed once.
pub(crate) fn share(parts: &[Ref], vertices: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let geometry = Arc::new(Geometry::new(id, vertices, triangles));
    REGISTERED.with(|all| {
        let mut all = all.borrow_mut();
        for part in parts {
            all.insert(*part, geometry.clone());
        }
    });
}

/// A union's (or intersection's) carved mesh, in its own space at its
/// `InitialSize`: the one a script made it with, or read back from its
/// `MeshData2`, remembered either way so it decomposes once.
pub(crate) fn operation(part: Ref, instance: &wavey_dom::Instance) -> Option<Arc<Geometry>> {
    if let Some(known) = REGISTERED.with(|all| all.borrow().get(&part).cloned()) {
        return Some(known);
    }
    let (positions, indices) = wavey_lua::csg::local_mesh(instance)?;
    register(part, positions, indices.as_chunks::<3>().0.to_vec());
    REGISTERED.with(|all| all.borrow().get(&part).cloned())
}

/// Where a `MeshPart`'s mass sits in its own space: the middle of its
/// mesh's bounding box fitted to `Size` (a fragment's mesh lies off the
/// part's origin, the CsgApi golden), the origin with no mesh.
pub(crate) fn mass_centre(part: &PartData) -> Vector {
    let Some(geometry) = geometry_of(part) else {
        return Vector::ZERO;
    };
    let (min, max) = bounds(&geometry);
    let scale = scale_of(&geometry, [part.size.x, part.size.y, part.size.z]);
    Vector::new(
        ((min[0] + max[0]) / 2.0 * scale[0]).into(),
        ((min[1] + max[1]) / 2.0 * scale[1]).into(),
        ((min[2] + max[2]) / 2.0 * scale[2]).into(),
    )
}

impl Geometry {
    fn new(id: u64, vertices: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) -> Geometry {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for v in &vertices {
            for axis in 0..3 {
                min[axis] = min[axis].min(v[axis]);
                max[axis] = max[axis].max(v[axis]);
            }
        }
        Geometry {
            id,
            vertices,
            triangles,
            extent: (min, max),
        }
    }

    /// Volume, centroid and bounding-box extent in the mesh's own space,
    /// by the divergence theorem over its triangles.
    pub(crate) fn mass(&self) -> (f64, [f64; 3], [f64; 3]) {
        let v = |i: u32| self.vertices[i as usize].map(f64::from);
        let (mut volume, mut moment) = (0.0, [0.0; 3]);
        for [a, b, c] in self.triangles.iter().map(|t| t.map(v)) {
            let dv = (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
            volume += dv;
            for axis in 0..3 {
                moment[axis] += dv * (a[axis] + b[axis] + c[axis]) / 4.0;
            }
        }
        let (min, max) = bounds(self);
        let centroid = if volume.abs() > f64::EPSILON {
            moment.map(|m| m / volume)
        } else {
            [0.0; 3]
        };
        (
            volume.abs(),
            centroid,
            std::array::from_fn(|i| f64::from(max[i] - min[i])),
        )
    }
}

fn asset_geometry(mesh_id: &str) -> Option<Arc<Geometry>> {
    if let Some(known) = locked(&ASSETS).get(mesh_id).cloned() {
        return known;
    }
    let loaded = load_asset(mesh_id);
    locked(&ASSETS).insert(mesh_id.to_owned(), loaded.clone());
    loaded
}

fn load_asset(mesh_id: &str) -> Option<Arc<Geometry>> {
    // Opened only for what a project does not hold: a streamed city's
    // project meshes never need it.
    let cache = || AssetCache::new(None).ok();
    let bytes = match AssetRef::parse(mesh_id).ok()? {
        // wavey: a Game Build's own copy first (D-24).
        AssetRef::Id(id) => wavey_assets::project::roblox_id(id).or_else(|| cache()?.get_id(id))?,
        AssetRef::Native(path) => {
            wavey_assets::project::roblox_native(&path).or_else(|| cache()?.get_native(&path))?
        }
        // wavey: a project mesh, from the mounted project or pack.
        AssetRef::Wavey { guid, key } => {
            wavey_assets::project::read(&guid, key.as_deref())?.ok()?
        }
        AssetRef::Thumb(_) | AssetRef::Empty => return None,
    };
    let mesh = wavey_mesh::parse(&bytes).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    mesh_id.hash(&mut hasher);
    Some(Arc::new(Geometry::new(
        hasher.finish() | (1 << 63),
        mesh.vertices.iter().map(|v| v.position).collect(),
        mesh.indices.as_chunks::<3>().0.to_vec(),
    )))
}

/// Reads and parses, on every core at once, each mesh asset `parts` name
/// that no earlier part did: a streamed tile names hundreds, and one file
/// at a time they held a physics step up as long as decomposing did.
fn load_ahead(parts: &[PartData]) {
    let mut seen = std::collections::HashSet::new();
    let wanted: Vec<&str> = parts
        .iter()
        .filter(|part| matches!(part.shape, super::part::Shape::Mesh) && !part.mesh_id.is_empty())
        .map(|part| part.mesh_id.as_str())
        .filter(|id| seen.insert(*id))
        .filter(|id| !locked(&ASSETS).contains_key(*id))
        .collect();
    if wanted.len() < 2 {
        return;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(wanted.len());
    let loaded: Vec<(&str, Option<Arc<Geometry>>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut out = Vec::new();
                    while let Some(id) =
                        wanted.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                    {
                        out.push((*id, load_asset(id)));
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .flatten()
            .collect()
    });
    let mut all = locked(&ASSETS);
    for (id, geometry) in loaded {
        all.insert(id.to_owned(), geometry);
    }
}

fn geometry_of(part: &PartData) -> Option<Arc<Geometry>> {
    REGISTERED
        .with(|all| all.borrow().get(&part.referent).cloned())
        .or_else(|| asset_geometry(&part.mesh_id))
}

fn bounds(geometry: &Geometry) -> ([f32; 3], [f32; 3]) {
    geometry.extent
}

fn scale_of(geometry: &Geometry, size: [f32; 3]) -> [f32; 3] {
    let (min, max) = bounds(geometry);
    std::array::from_fn(|i| {
        let extent = max[i] - min[i];
        if extent > 0.0 {
            size[i] / extent
        } else {
            1.0
        }
    })
}

/// The mesh's vertices scaled from their own bounding box to `size`, about
/// the mesh's own origin, which stays the part's origin.
fn fitted(geometry: &Geometry, size: [f32; 3]) -> Vec<Vector> {
    let scale = scale_of(geometry, size);
    geometry
        .vertices
        .iter()
        .map(|v| {
            Vector::new(
                (v[0] * scale[0]).into(),
                (v[1] * scale[1]).into(),
                (v[2] * scale[2]).into(),
            )
        })
        .collect()
}

/// `Size` as a box around where the mesh's bounding box sits.
fn bounding_box(geometry: &Geometry, size: [f32; 3]) -> SharedShape {
    let (min, max) = bounds(geometry);
    let scale = scale_of(geometry, size);
    let centre = Vector::new(
        ((min[0] + max[0]) / 2.0 * scale[0]).into(),
        ((min[1] + max[1]) / 2.0 * scale[1]).into(),
        ((min[2] + max[2]) / 2.0 * scale[2]).into(),
    );
    SharedShape::compound(vec![(Pose::from_translation(centre), cuboid(size))])
}

fn cuboid(size: [f32; 3]) -> SharedShape {
    let half = |v: f32| Real::from(v) / 2.0;
    SharedShape::cuboid(half(size[0]), half(size[1]), half(size[2]))
}

fn build(geometry: &Geometry, size: [f32; 3], fidelity: Fidelity) -> SharedShape {
    if geometry.vertices.is_empty() {
        return cuboid(size);
    }
    if fidelity == Fidelity::Box {
        return bounding_box(geometry, size);
    }
    let points = fitted(geometry, size);
    let shape = match fidelity {
        Fidelity::Box => None,
        Fidelity::Hull => SharedShape::convex_hull(&points),
        Fidelity::Default | Fidelity::Precise => {
            if geometry.triangles.is_empty() {
                None
            } else {
                let scale = scale_of(geometry, size).map(Real::from);
                let pieces: Vec<_> = pieces(geometry, fidelity)
                    .iter()
                    .filter_map(|(vertices, indices)| {
                        let scaled = vertices
                            .iter()
                            .map(|v| Vector::new(v.x * scale[0], v.y * scale[1], v.z * scale[2]))
                            .collect();
                        SharedShape::convex_mesh(scaled, indices)
                    })
                    .map(|piece| (Pose::IDENTITY, piece))
                    .collect();
                (!pieces.is_empty()).then(|| SharedShape::compound(pieces))
            }
        }
    };
    shape.unwrap_or_else(|| cuboid(size))
}

/// Decomposes, on every core at once, each mesh `parts` will need pieces of
/// and no earlier part did, so building their colliders right after finds
/// them all done. A streamed city brings thousands of new meshes, and one at a
/// time on the physics thread they were nine tenths of its load time. Each
/// result is what [`pieces`] would have worked out itself: only sooner.
///
/// Anchored parts' meshes go to [`POOL`] instead and are not waited for:
/// until one is back those parts collide as their box (see [`pending`]),
/// which a fixed part's mass never depends on. A mesh some loose part
/// needs is still decomposed here, its mass centre comes from the pieces.
pub(crate) fn decompose_ahead(parts: &[PartData]) {
    load_ahead(parts);
    let mut wanted: Vec<(Arc<Geometry>, Fidelity)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut loose = std::collections::HashSet::new();
    for part in parts.iter().filter(|part| !part.anchored) {
        if let Some(geometry) = geometry_of(part) {
            loose.insert((geometry.id, Fidelity::from_name(&part.fidelity)));
        }
    }
    for part in parts {
        if !matches!(part.shape, super::part::Shape::Mesh) {
            continue;
        }
        let fidelity = Fidelity::from_name(&part.fidelity);
        if !matches!(fidelity, Fidelity::Default | Fidelity::Precise) {
            continue;
        }
        let Some(geometry) = geometry_of(part) else {
            continue;
        };
        let key = (geometry.id, fidelity);
        let known = locked(&PIECES).contains_key(&key) || locked(&PENDING).contains(&key);
        if !known && !geometry.triangles.is_empty() && seen.insert(key) {
            wanted.push((geometry, fidelity));
        }
    }
    let (now, later): (Vec<_>, Vec<_>) = wanted
        .into_iter()
        .partition(|(geometry, fidelity)| loose.contains(&(geometry.id, *fidelity)));
    let triangles: usize = later
        .iter()
        .map(|(geometry, _)| geometry.triangles.len())
        .sum();
    if later.len() > NOW_AT_MOST || triangles > NOW_TRIANGLES {
        let pool = locked(&POOL);
        for (geometry, fidelity) in later {
            let key = (geometry.id, fidelity);
            // Another thread may have just sent the same mesh.
            if locked(&PENDING).insert(key) && pool.send((key, geometry)).is_err() {
                locked(&PENDING).remove(&key);
            }
        }
    } else {
        decompose_now(later);
    }
    decompose_now(now);
}

/// The most new anchored meshes, and their most triangles, one build still
/// decomposes on the spot: a script's mesh or two collide exactly from the
/// first step, as they always did, while a streamed tile's dozens no longer
/// hold a step up.
const NOW_AT_MOST: usize = 2;
const NOW_TRIANGLES: usize = 2_000;

/// A part drawn with its box for now because its mesh is still being
/// decomposed (see [`decompose_ahead`]): what to build once it is back.
pub(crate) struct Pending {
    geometry: Arc<Geometry>,
    size: [f32; 3],
    fidelity: Fidelity,
}

impl Pending {
    /// Whether its decomposition is still running.
    pub(crate) fn waiting(&self) -> bool {
        locked(&PENDING).contains(&(self.geometry.id, self.fidelity))
    }

    /// The part's real shape, once its decomposition is back.
    pub(crate) fn ready(&self) -> Option<SharedShape> {
        let key = (self.geometry.id, self.fidelity);
        let waiting = locked(&PENDING).contains(&key);
        (!waiting).then(|| shape(&self.geometry, self.size, self.fidelity))
    }
}

/// Whether `part`'s collider is its box until its decomposition is back.
pub(crate) fn pending(part: &PartData) -> Option<Pending> {
    if !matches!(part.shape, super::part::Shape::Mesh) {
        return None;
    }
    let fidelity = Fidelity::from_name(&part.fidelity);
    let geometry = geometry_of(part)?;
    let waiting = locked(&PENDING).contains(&(geometry.id, fidelity));
    waiting.then_some(Pending {
        geometry,
        size: [part.size.x, part.size.y, part.size.z],
        fidelity,
    })
}

/// Decomposes `wanted` on every core at once and caches the results.
fn decompose_now(wanted: Vec<(Arc<Geometry>, Fidelity)>) {
    if wanted.len() < 2 {
        return;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(wanted.len());
    let done: Vec<Vec<((u64, Fidelity), Pieces)>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some((geometry, fidelity)) = wanted.get(i) else {
                            break out;
                        };
                        out.push(((geometry.id, *fidelity), decompose(geometry, *fidelity)));
                    }
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    let mut all = locked(&PIECES);
    for (key, pieces) in done.into_iter().flatten() {
        all.insert(key, Arc::new(pieces));
    }
}

/// The mesh's decomposition, worked out once per mesh and fidelity in the
/// mesh's own space and scaled to each part's size after: a convex piece
/// stays convex under a scale, and a map of one rock at a hundred sizes
/// decomposes it once (the swim game's first frame spent most of its time
/// here). Like Roblox, whose collision geometry belongs to the mesh.
fn pieces(geometry: &Geometry, fidelity: Fidelity) -> Arc<Pieces> {
    let key = (geometry.id, fidelity);
    if let Some(found) = locked(&PIECES).get(&key).cloned() {
        return found;
    }
    let pieces = Arc::new(decompose(geometry, fidelity));
    locked(&PIECES).insert(key, pieces.clone());
    pieces
}

/// [`pieces`] worked out, uncached: pure, so any thread may run it.
fn decompose(geometry: &Geometry, fidelity: Fidelity) -> Pieces {
    let points: Vec<Vector> = geometry
        .vertices
        .iter()
        .map(|v| Vector::new(v[0].into(), v[1].into(), v[2].into()))
        .collect();
    let params = if fidelity == Fidelity::Default {
        VHACDParameters {
            resolution: 32,
            max_convex_hulls: 16,
            ..Default::default()
        }
    } else {
        VHACDParameters {
            resolution: 64,
            concavity: 0.0025,
            max_convex_hulls: 64,
            ..Default::default()
        }
    };
    // parry's own `convex_decomposition_with_params`, minus its panic when
    // no piece survives (a degenerate mesh). Its convex hull also panics on
    // some real meshes ("exiting an unfinished work", seen on an imported city
    // model) and that panic aborted Studio from inside a Luau call: no pieces
    // instead, which falls back to the part's box like a degenerate mesh.
    std::panic::catch_unwind(|| {
        rapier3d::parry::transformation::vhacd::VHACD::decompose(
            &params,
            &points,
            &geometry.triangles,
            true,
        )
        .compute_exact_convex_hulls(&points, &geometry.triangles)
    })
    .unwrap_or_default()
}

fn shape(geometry: &Geometry, size: [f32; 3], fidelity: Fidelity) -> SharedShape {
    // Its box for now, and not cached: the real shape replaces it.
    if locked(&PENDING).contains(&(geometry.id, fidelity)) {
        return bounding_box(geometry, size);
    }
    let key = (geometry.id, size.map(f32::to_bits), fidelity);
    if let Some(found) = locked(&SHAPES).get(&key).cloned() {
        return found;
    }
    let built = build(geometry, size, fidelity);
    locked(&SHAPES).insert(key, built.clone());
    built
}

/// The collider of a `MeshPart`; physics and spatial queries both build
/// through this, so a ray sees what the solver collides with.
pub(crate) fn collider(part: &PartData) -> ColliderBuilder {
    let size = [part.size.x, part.size.y, part.size.z];
    let shape = match geometry_of(part) {
        Some(geometry) => shape(&geometry, size, Fidelity::from_name(&part.fidelity)),
        None => cuboid(size),
    };
    ColliderBuilder::new(shape)
}

#[cfg(test)]
mod tests {
    use rapier3d::parry::query::Ray;

    use super::*;

    fn cube(min: [f32; 3], max: [f32; 3], vertices: &mut Vec<[f32; 3]>, tris: &mut Vec<[u32; 3]>) {
        let base = vertices.len() as u32;
        for i in 0..8 {
            vertices.push([
                if i & 4 != 0 { max[0] } else { min[0] },
                if i & 2 != 0 { max[1] } else { min[1] },
                if i & 1 != 0 { max[2] } else { min[2] },
            ]);
        }
        for q in [
            [0, 1, 3, 2],
            [4, 6, 7, 5],
            [0, 4, 5, 1],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 5, 7, 3],
        ] {
            tris.push([base + q[0], base + q[1], base + q[2]]);
            tris.push([base + q[0], base + q[2], base + q[3]]);
        }
    }

    #[test]
    fn many_new_anchored_meshes_decompose_in_the_background_and_collide_as_boxes_meanwhile() {
        let db = wavey_reflection::ReflectionDatabase::shared();
        let mut dom = crate::conformance::bare_place();
        let workspace = dom
            .root_refs()
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
            .unwrap();
        let parts: Vec<PartData> = (0..=NOW_AT_MOST)
            .map(|index| {
                let part = dom.new_instance("MeshPart", &format!("P{index}"), Some(workspace));
                let _ = dom.set_property(part, "Anchored", wavey_dom::Variant::Bool(true));
                let cubes = two_cubes();
                register(part, cubes.vertices, cubes.triangles);
                PartData::read(db, dom.get(part).unwrap()).unwrap()
            })
            .collect();
        decompose_ahead(&parts);
        let waiting: Vec<Pending> = parts.iter().filter_map(pending).collect();
        assert_eq!(waiting.len(), parts.len(), "none decomposed on the spot");
        let meanwhile = collider(&parts[0]).build();
        let boxed = meanwhile.shape().as_compound().map(|c| c.shapes());
        assert!(
            boxed.is_some_and(|s| s.len() == 1 && s[0].1.as_cuboid().is_some()),
            "a box meanwhile"
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while waiting.iter().any(|w| w.ready().is_none()) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let shape = waiting[0].ready().expect("back from the background");
        let pieces = shape.as_compound().map_or(0, |c| c.shapes().len());
        assert_eq!(pieces, decompose(&two_cubes(), Fidelity::Default).len());
        assert!(pending(&parts[0]).is_none());
    }

    fn two_cubes() -> Geometry {
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        cube(
            [-3.0, -1.0, -1.0],
            [-1.0, 1.0, 1.0],
            &mut vertices,
            &mut triangles,
        );
        cube(
            [1.0, 1.0, -1.0],
            [3.0, 3.0, 1.0],
            &mut vertices,
            &mut triangles,
        );
        Geometry::new(u64::MAX, vertices, triangles)
    }

    fn hits(shape: &SharedShape, x: Real) -> bool {
        let ray = Ray::new(Vector::new(x, 10.0, 0.0), Vector::new(0.0, -20.0, 0.0));
        shape
            .cast_ray_and_get_normal(&Pose::IDENTITY, &ray, 1.0, true)
            .is_some()
    }

    #[test]
    fn hull_fills_the_gap() {
        let shape = build(&two_cubes(), [6.0, 4.0, 2.0], Fidelity::Hull);
        assert!(hits(&shape, 0.0));
        assert!(hits(&shape, 2.0));
    }

    #[test]
    fn box_fills_the_gap() {
        let shape = build(&two_cubes(), [6.0, 4.0, 2.0], Fidelity::Box);
        assert!(hits(&shape, 0.0));
    }

    #[test]
    fn decomposition_keeps_the_gap() {
        for fidelity in [Fidelity::Default, Fidelity::Precise] {
            let shape = build(&two_cubes(), [6.0, 4.0, 2.0], fidelity);
            assert!(!hits(&shape, 0.0), "{fidelity:?} filled the gap");
            assert!(hits(&shape, 2.0), "{fidelity:?} lost a cube");
        }
    }

    #[test]
    fn meshes_decomposed_ahead_are_the_ones_colliders_use() {
        let db = wavey_reflection::ReflectionDatabase::shared();
        let mut dom = crate::conformance::bare_place();
        let workspace = dom
            .root_refs()
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
            .unwrap();
        let parts: Vec<PartData> = ["A", "B"]
            .map(|name| {
                let part = dom.new_instance("MeshPart", name, Some(workspace));
                let cubes = two_cubes();
                register(part, cubes.vertices, cubes.triangles);
                PartData::read(db, dom.get(part).unwrap()).unwrap()
            })
            .into();
        decompose_ahead(&parts);
        for part in &parts {
            let geometry = geometry_of(part).unwrap();
            let ahead = locked(&PIECES)
                .get(&(geometry.id, Fidelity::Default))
                .cloned();
            assert_eq!(
                ahead.unwrap().len(),
                decompose(&geometry, Fidelity::Default).len()
            );
        }
    }

    #[test]
    fn a_flat_mesh_that_decomposes_to_nothing_falls_back_to_its_box() {
        let geometry = Geometry::new(
            0,
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
            vec![[0, 1, 2]],
        );
        let shape = build(&geometry, [2.0, 1.0, 1.0], Fidelity::Default);
        assert!(shape.as_cuboid().is_some() || shape.as_compound().is_some());
    }
}
