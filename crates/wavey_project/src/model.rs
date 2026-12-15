//! 3D model import (spec §6.9 "3D static"): a glTF, GLB, OBJ or binary FBX
//! file becomes one Wavey mesh payload per mesh, its textures, and a
//! prefab: a `Model` of anchored `MeshPart`s that `Wavey.Assets:
//! LoadModelAsync` inserts and `wavey://<guid>` names.
//!
//! The prefab refers to its meshes and textures as `wavey://<guid>/<key>`,
//! the form a reimport keeps valid while the keys persist. Units are the
//! file's (setting `scale`, 1 by default: one unit is one stud). Skins and
//! animations are not imported (secondary, §15.3); their meshes import in
//! their rest pose.

mod gltf;
mod obj;

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{json, Value};
use wavey_dom::{CFrameData, Content, Variant, Vector3Data, WeakDom};
use wavey_mesh::Vertex;

use crate::importer::{Input, Output, Payload};
use crate::Kind;

/// Most vertices one file may bring in, all meshes together.
const MAX_VERTICES: usize = 8_000_000;
/// The smallest side a part may have, in studs.
const MIN_SIDE: f32 = 0.05;
/// The sub-asset key of the prefab, which is also what `wavey://<guid>`
/// itself resolves to for a model.
pub const PREFAB: &str = "prefab";

/// One drawable piece, in model space.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Piece {
    pub name: String,
    pub vertices: Vec<Vertex>,
    pub triangles: Vec<[u32; 3]>,
    /// sRGB.
    pub color: [u8; 3],
    pub transparency: f32,
    /// Index into [`Scene::textures`].
    pub texture: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Texture {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// What a reader found.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Scene {
    pub pieces: Vec<Piece>,
    pub textures: Vec<Texture>,
    pub notes: Vec<String>,
}

/// The model importer.
pub struct Model;

impl crate::importer::Importer for Model {
    fn id(&self) -> &'static str {
        "wavey.importer.model"
    }
    fn version(&self) -> u32 {
        1
    }
    fn accepts(&self, d: &crate::detect::Detection) -> bool {
        matches!(
            d.format,
            "model.glb" | "model.gltf" | "model.obj" | "model.fbx"
        )
    }
    fn default_settings(&self) -> Value {
        json!({ "scale": 1.0 })
    }
    fn import(&self, input: &Input) -> Result<Output, String> {
        let scale = input
            .settings
            .get("scale")
            .and_then(Value::as_f64)
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0) as f32;
        let mut scene = match input.detection.format {
            "model.glb" | "model.gltf" => gltf::read(input.bytes, input.path)?,
            "model.obj" => obj::read(input.path)?,
            _ => fbx(input.path)?,
        };
        if input.cancelled() {
            return Err("cancelled".into());
        }
        for piece in &mut scene.pieces {
            let count = piece.vertices.len() as u32;
            piece.triangles.retain(|t| t.iter().all(|&i| i < count));
        }
        scene.pieces.retain(|p| !p.triangles.is_empty());
        if scene.pieces.is_empty() {
            return Err("no meshes with triangles were found".into());
        }
        let total: usize = scene.pieces.iter().map(|p| p.vertices.len()).sum();
        if total > MAX_VERTICES {
            return Err(format!(
                "{total} vertices is more than Wavey imports ({MAX_VERTICES})"
            ));
        }
        for piece in &mut scene.pieces {
            for v in &mut piece.vertices {
                v.position = v.position.map(|c| c * scale);
            }
        }
        Ok(build(input.guid, stem(input.name), scene))
    }
}

fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

/// `base`, or `base (2)`, … when taken.
fn unique(base: &str, taken: &mut BTreeSet<String>) -> String {
    let base = if base.trim().is_empty() {
        "Mesh"
    } else {
        base.trim()
    };
    let mut name = base.to_string();
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{base} ({n})");
        n += 1;
    }
    taken.insert(name.clone());
    name
}

/// A sub-asset key for `name`: letters, digits, `-`, `_` and `.` only, so
/// it reads back from a `wavey://` URI and a `path#key` reference
/// unchanged. Unique within `taken`.
fn key(prefix: &str, name: &str, taken: &mut BTreeSet<String>) -> String {
    let clean: String = name
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' => c,
            _ => '_',
        })
        .take(64)
        .collect();
    let clean = if clean.trim_matches('_').is_empty() {
        "unnamed".into()
    } else {
        clean
    };
    let mut key = format!("{prefix}:{clean}");
    let mut n = 2;
    while !taken.insert(key.clone()) {
        key = format!("{prefix}:{clean}_{n}");
        n += 1;
    }
    key
}

/// Payloads and the prefab for `scene`.
fn build(guid: &str, name: &str, scene: Scene) -> Output {
    let mut payloads = Vec::new();
    let mut texture_keys = Vec::new();
    let mut keys = BTreeSet::new();
    for texture in &scene.textures {
        let key = key("texture", stem(&texture.name), &mut keys);
        payloads.push(Payload {
            key: key.clone(),
            kind: Kind::Texture,
            bytes: texture.bytes.clone(),
        });
        texture_keys.push(key);
    }

    let mut dom = WeakDom::new();
    let model = dom.new_instance("Model", name, None);
    let mut names = BTreeSet::new();
    let mut triangles = 0;
    for piece in &scene.pieces {
        let part_name = unique(&piece.name, &mut names);
        let key = key("mesh", &part_name, &mut keys);
        let (min, max) = bounds(&piece.vertices);
        let center: [f32; 3] = std::array::from_fn(|i| (min[i] + max[i]) / 2.0);
        let size: [f32; 3] = std::array::from_fn(|i| (max[i] - min[i]).max(MIN_SIDE));
        let centered: Vec<Vertex> = piece
            .vertices
            .iter()
            .map(|v| Vertex {
                position: std::array::from_fn(|i| v.position[i] - center[i]),
                ..*v
            })
            .collect();
        payloads.push(Payload {
            key: key.clone(),
            kind: Kind::Mesh,
            bytes: wavey_mesh::wavey::write(&centered, &piece.triangles),
        });
        triangles += piece.triangles.len();

        let part = dom.new_instance("MeshPart", &part_name, Some(model));
        let vector = |v: [f32; 3]| {
            Variant::Vector3(Vector3Data {
                x: v[0],
                y: v[1],
                z: v[2],
            })
        };
        let set = |dom: &mut WeakDom, name: &str, value: Variant| {
            let _ = dom.set_property(part, name, value);
        };
        set(&mut dom, "Anchored", Variant::Bool(true));
        set(&mut dom, "size", vector(size));
        set(&mut dom, "InitialSize", vector(size));
        set(
            &mut dom,
            "CFrame",
            Variant::CFrame(CFrameData {
                position: Vector3Data {
                    x: center[0],
                    y: center[1],
                    z: center[2],
                },
                rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            }),
        );
        let uri =
            |key: &str| Variant::Content(Content::Uri(wavey_assets::project::uri(guid, Some(key))));
        set(&mut dom, "MeshId", uri(&key));
        if let Some(texture) = piece.texture.and_then(|i| texture_keys.get(i)) {
            set(&mut dom, "TextureID", uri(texture));
        }
        let [r, g, b] = piece.color;
        set(&mut dom, "Color3uint8", Variant::Color3uint8 { r, g, b });
        if piece.transparency > 0.0 {
            set(
                &mut dom,
                "Transparency",
                Variant::Float32(piece.transparency),
            );
        }
    }
    let prefab = crate::encode_scene(&dom).unwrap_or_default();
    payloads.push(Payload {
        key: PREFAB.into(),
        kind: Kind::Model,
        bytes: prefab,
    });
    let mut output = Output {
        kind: Kind::Model,
        info: Default::default(),
        warnings: scene.notes,
        payloads,
    };
    output
        .info
        .insert("meshes".into(), json!(scene.pieces.len()));
    output.info.insert("triangles".into(), json!(triangles));
    output
        .info
        .insert("textures".into(), json!(scene.textures.len()));
    output
}

fn bounds(vertices: &[Vertex]) -> ([f32; 3], [f32; 3]) {
    vertices
        .iter()
        .fold(([f32::MAX; 3], [f32::MIN; 3]), |(mut min, mut max), v| {
            for i in 0..3 {
                min[i] = min[i].min(v.position[i]);
                max[i] = max[i].max(v.position[i]);
            }
            (min, max)
        })
}

/// Smooth normals from the faces, for a file that has none.
pub(crate) fn normals(positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0f32; 3]; positions.len()];
    for t in triangles {
        let [a, b, c] = t.map(|i| positions.get(i as usize).copied().unwrap_or_default());
        let u = sub(b, a);
        let v = sub(c, a);
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        for &i in t {
            if let Some(slot) = out.get_mut(i as usize) {
                *slot = std::array::from_fn(|k| slot[k] + n[k]);
            }
        }
    }
    out.into_iter().map(normalize).collect()
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

pub(crate) fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > f32::EPSILON {
        v.map(|c| c / len)
    } else {
        [0.0, 1.0, 0.0]
    }
}

/// A linear colour channel (0–1) as sRGB 0–255.
pub(crate) fn srgb(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

/// A binary FBX's meshes, through `wavey_import`'s reader: positions,
/// triangles and UVs; normals are made from the faces and materials are
/// not read.
fn fbx(path: &Path) -> Result<Scene, String> {
    let geometry = wavey_import::read_geometry(path)?;
    let mut scene = Scene {
        notes: geometry.notes,
        ..Scene::default()
    };
    if geometry.meshes.is_empty() {
        return Err(scene
            .notes
            .first()
            .cloned()
            .unwrap_or_else(|| "no meshes were found".into()));
    }
    scene
        .notes
        .push("FBX materials and textures aren't imported yet".into());
    for mesh in geometry.meshes {
        let normals = normals(&mesh.positions, &mesh.triangles);
        let vertices = mesh
            .positions
            .iter()
            .enumerate()
            .map(|(i, &position)| Vertex {
                position,
                normal: normals[i],
                // FBX's v grows upward; the engine's grows downward.
                uv: mesh.uvs.get(i).map_or([0.0; 2], |uv| [uv[0], 1.0 - uv[1]]),
                color: [255; 4],
            })
            .collect();
        scene.pieces.push(Piece {
            name: mesh.name,
            vertices,
            triangles: mesh.triangles,
            color: [163, 162, 165],
            transparency: 0.0,
            texture: None,
        });
    }
    Ok(scene)
}

#[cfg(test)]
mod tests;
