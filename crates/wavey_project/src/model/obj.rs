//! `.obj` with its `.mtl`: one piece per object and material, with the
//! material's diffuse colour, opacity (`d`) and diffuse texture.

use std::collections::HashMap;
use std::path::Path;

use wavey_mesh::Vertex;

use super::{normalize, normals, Piece, Scene, Texture};

pub(super) fn read(path: &Path) -> Result<Scene, String> {
    let options = tobj::LoadOptions {
        triangulate: true,
        single_index: true,
        ..Default::default()
    };
    let (models, materials) =
        tobj::load_obj(path, &options).map_err(|err| format!("not a readable OBJ file: {err}"))?;
    let dir = path.parent().unwrap_or(Path::new(""));
    let mut scene = Scene::default();
    let materials = materials.unwrap_or_else(|err| {
        scene.notes.push(format!(
            "the material file could not be read ({err}); parts are grey"
        ));
        Vec::new()
    });
    // Texture file reference → index in `scene.textures`.
    let mut textures: HashMap<String, Option<usize>> = HashMap::new();
    for model in models {
        let mesh = model.mesh;
        let positions: Vec<[f32; 3]> = mesh.positions.as_chunks::<3>().0.to_vec();
        let triangles: Vec<[u32; 3]> = mesh.indices.as_chunks::<3>().0.to_vec();
        if triangles.is_empty() {
            continue;
        }
        let normals = if mesh.normals.len() == mesh.positions.len() {
            mesh.normals
                .as_chunks::<3>()
                .0
                .iter()
                .map(|&n| normalize(n))
                .collect()
        } else {
            normals(&positions, &triangles)
        };
        let uvs: &[[f32; 2]] = if mesh.texcoords.len() / 2 == positions.len() {
            mesh.texcoords.as_chunks::<2>().0
        } else {
            &[]
        };
        let vertices = positions
            .iter()
            .enumerate()
            .map(|(i, &position)| Vertex {
                position,
                normal: normals[i],
                // OBJ's v grows upward; the engine's grows downward.
                uv: uvs.get(i).map_or([0.0; 2], |uv| [uv[0], 1.0 - uv[1]]),
                color: [255; 4],
            })
            .collect();
        let material = mesh.material_id.and_then(|i| materials.get(i));
        let color = material
            .and_then(|m| m.diffuse)
            .map_or([163, 162, 165], |d| {
                d.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
            });
        let transparency = material
            .and_then(|m| m.dissolve)
            .map_or(0.0, |d| (1.0 - d).clamp(0.0, 1.0));
        let texture = material
            .and_then(|m| m.diffuse_texture.clone())
            .and_then(|reference| {
                *textures
                    .entry(reference.clone())
                    .or_insert_with(|| side_texture(dir, &reference, &mut scene))
            });
        scene.pieces.push(Piece {
            name: model.name,
            vertices,
            triangles,
            color,
            transparency,
            texture,
        });
    }
    Ok(scene)
}

/// A texture beside the model: as written, then by file name alone, since
/// exporters often store absolute paths from another machine.
fn side_texture(dir: &Path, reference: &str, scene: &mut Scene) -> Option<usize> {
    let relative = reference.replace('\\', "/");
    let name = relative.rsplit('/').next().unwrap_or(&relative).to_string();
    match std::fs::read(dir.join(&relative)).or_else(|_| std::fs::read(dir.join(&name))) {
        Ok(bytes) => {
            scene.textures.push(Texture { name, bytes });
            Some(scene.textures.len() - 1)
        }
        Err(_) => {
            scene
                .notes
                .push(format!("the texture {name} wasn't found beside the model"));
            None
        }
    }
}
