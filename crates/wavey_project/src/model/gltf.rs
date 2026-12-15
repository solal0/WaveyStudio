//! `.gltf`/`.glb`: every mesh the default scene draws, placed by its node's
//! world transform, one piece per primitive with its material's base
//! colour, opacity and base-colour texture.

use std::collections::HashMap;
use std::path::Path;

use ::gltf::material::AlphaMode;
use ::gltf::mesh::Mode;
use ::gltf::{buffer, image, Gltf, Node};
use base64::Engine;
use wavey_mesh::Vertex;

use super::{normalize, srgb, Piece, Scene, Texture};

type Matrix = [[f32; 4]; 4];

const IDENTITY: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

struct Reader<'a> {
    buffers: Vec<Option<Vec<u8>>>,
    dir: &'a Path,
    /// glTF image index → index in `scene.textures`, once read.
    images: HashMap<usize, Option<usize>>,
    scene: Scene,
}

pub(super) fn read(bytes: &[u8], path: &Path) -> Result<Scene, String> {
    let Gltf { document, blob } =
        Gltf::from_slice(bytes).map_err(|err| format!("not a valid glTF file: {err}"))?;
    let dir = path.parent().unwrap_or(Path::new(""));
    let mut scene = Scene::default();
    let buffers = document
        .buffers()
        .map(|b| {
            let data = match b.source() {
                buffer::Source::Bin => blob.clone(),
                buffer::Source::Uri(uri) if uri.starts_with("data:") => data_uri(uri),
                buffer::Source::Uri(uri) => std::fs::read(dir.join(percent_decode(uri))).ok(),
            };
            if data.is_none() {
                scene.notes.push(format!(
                    "buffer {} could not be read; the meshes using it are left out",
                    b.index()
                ));
            }
            data
        })
        .collect();
    let mut reader = Reader {
        buffers,
        dir,
        images: HashMap::new(),
        scene,
    };
    let roots: Vec<Node<'_>> = match document
        .default_scene()
        .or_else(|| document.scenes().next())
    {
        Some(scene) => scene.nodes().collect(),
        // No scene: every node no other node holds.
        None => {
            let held: std::collections::HashSet<usize> = document
                .nodes()
                .flat_map(|n| n.children().map(|c| c.index()).collect::<Vec<_>>())
                .collect();
            document
                .nodes()
                .filter(|n| !held.contains(&n.index()))
                .collect()
        }
    };
    for node in roots {
        reader.node(&node, IDENTITY, 0);
    }
    if document.skins().next().is_some() || document.animations().next().is_some() {
        reader
            .scene
            .notes
            .push("skins and animations aren't imported; meshes are in their rest pose".into());
    }
    Ok(reader.scene)
}

impl Reader<'_> {
    fn node(&mut self, node: &Node<'_>, parent: Matrix, depth: usize) {
        if depth > 256 {
            return;
        }
        let world = multiply(&parent, &node.transform().matrix());
        if let Some(mesh) = node.mesh() {
            let name = node
                .name()
                .or(mesh.name())
                .map_or_else(|| format!("Mesh{}", mesh.index()), str::to_owned);
            for primitive in mesh.primitives() {
                match self.primitive(&primitive, &world, &name) {
                    Some(piece) => self.scene.pieces.push(piece),
                    None => self.scene.notes.push(format!(
                        "a part of {name} has data that could not be read; it was left out"
                    )),
                }
            }
        }
        for child in node.children() {
            self.node(&child, world, depth + 1);
        }
    }

    fn primitive(
        &mut self,
        primitive: &::gltf::Primitive<'_>,
        world: &Matrix,
        name: &str,
    ) -> Option<Piece> {
        let buffers = &self.buffers;
        let reader = primitive.reader(|b| buffers.get(b.index()).and_then(|d| d.as_deref()));
        let positions: Vec<[f32; 3]> = reader
            .read_positions()?
            .map(|p| transform_point(world, p))
            .collect();
        let count = positions.len();
        let indices: Vec<u32> = match reader.read_indices() {
            Some(indices) => indices.into_u32().collect(),
            None => (0..count as u32).collect(),
        };
        let mut triangles = triangulate(primitive.mode(), &indices);
        let normal_matrix = cofactor(world);
        if determinant(world) < 0.0 {
            // A mirroring transform turns the faces inside out.
            for t in &mut triangles {
                t.swap(1, 2);
            }
        }
        let normals = match reader.read_normals() {
            Some(n) => n
                .map(|n| normalize(multiply3(&normal_matrix, n)))
                .collect::<Vec<_>>(),
            None => Vec::new(),
        };
        let normals = if normals.len() == count {
            normals
        } else {
            super::normals(&positions, &triangles)
        };
        let uvs: Vec<[f32; 2]> = reader
            .read_tex_coords(0)
            .map(|t| t.into_f32().collect())
            .unwrap_or_default();
        let colors: Vec<[u8; 4]> = reader
            .read_colors(0)
            .map(|c| c.into_rgba_u8().collect())
            .unwrap_or_default();
        let vertices = (0..count)
            .map(|i| Vertex {
                position: positions[i],
                normal: normals[i],
                // glTF's UV origin is top-left, like the engine's.
                uv: uvs.get(i).copied().unwrap_or_default(),
                color: colors.get(i).copied().unwrap_or([255; 4]),
            })
            .collect();

        let material = primitive.material();
        let pbr = material.pbr_metallic_roughness();
        let [r, g, b, a] = pbr.base_color_factor();
        let transparency = match material.alpha_mode() {
            AlphaMode::Blend => (1.0 - a).clamp(0.0, 1.0),
            _ => 0.0,
        };
        let texture = pbr
            .base_color_texture()
            .and_then(|info| self.image(info.texture().source()));
        Some(Piece {
            name: name.to_string(),
            vertices,
            triangles,
            color: [srgb(r), srgb(g), srgb(b)],
            transparency,
            texture,
        })
    }

    /// The texture for `image`, read once.
    fn image(&mut self, image: image::Image<'_>) -> Option<usize> {
        if let Some(&known) = self.images.get(&image.index()) {
            return known;
        }
        let (bytes, name) = match image.source() {
            image::Source::View { view, .. } => (
                self.buffers
                    .get(view.buffer().index())
                    .and_then(|b| b.as_deref())
                    .and_then(|b| b.get(view.offset()..view.offset() + view.length()))
                    .map(<[u8]>::to_vec),
                None,
            ),
            image::Source::Uri { uri, .. } if uri.starts_with("data:") => (data_uri(uri), None),
            image::Source::Uri { uri, .. } => {
                let relative = percent_decode(uri);
                let file = relative
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(&relative)
                    .to_string();
                (std::fs::read(self.dir.join(&relative)).ok(), Some(file))
            }
        };
        let name = image
            .name()
            .map(str::to_owned)
            .or(name)
            .unwrap_or_else(|| format!("image{}", image.index()));
        let slot = match bytes {
            Some(bytes) => {
                self.scene.textures.push(Texture { name, bytes });
                Some(self.scene.textures.len() - 1)
            }
            None => {
                self.scene.notes.push(format!(
                    "the texture {name} could not be read; it was left out"
                ));
                None
            }
        };
        self.images.insert(image.index(), slot);
        slot
    }
}

fn triangulate(mode: Mode, indices: &[u32]) -> Vec<[u32; 3]> {
    match mode {
        Mode::Triangles => indices.as_chunks::<3>().0.to_vec(),
        Mode::TriangleStrip => indices
            .windows(3)
            .enumerate()
            .map(|(i, w)| {
                if i % 2 == 0 {
                    [w[0], w[1], w[2]]
                } else {
                    [w[1], w[0], w[2]]
                }
            })
            .collect(),
        Mode::TriangleFan => indices
            .windows(2)
            .skip(1)
            .map(|w| [indices[0], w[0], w[1]])
            .collect(),
        _ => Vec::new(),
    }
}

/// Column-major `a × b`.
fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|col| {
        std::array::from_fn(|row| (0..4).map(|k| a[k][row] * b[col][k]).sum())
    })
}

fn transform_point(m: &Matrix, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|row| m[0][row] * p[0] + m[1][row] * p[1] + m[2][row] * p[2] + m[3][row])
}

/// The upper 3×3's cofactor matrix: the inverse transpose up to scale,
/// which is all a normal needs before it is normalized. Column-major.
fn cofactor(m: &Matrix) -> [[f32; 3]; 3] {
    let a = |col: usize, row: usize| m[col % 3][row % 3];
    std::array::from_fn(|col| {
        std::array::from_fn(|row| {
            a(col + 1, row + 1) * a(col + 2, row + 2) - a(col + 2, row + 1) * a(col + 1, row + 2)
        })
    })
}

fn multiply3(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|row| m[0][row] * v[0] + m[1][row] * v[1] + m[2][row] * v[2])
}

fn determinant(m: &Matrix) -> f32 {
    let c = cofactor(m);
    (0..3).map(|k| m[0][k] * c[0][k]).sum()
}

fn data_uri(uri: &str) -> Option<Vec<u8>> {
    let (head, data) = uri.split_once(',')?;
    if !head.contains("base64") {
        return None;
    }
    base64::engine::general_purpose::STANDARD.decode(data).ok()
}

/// glTF URIs are percent-encoded (`%20`).
fn percent_decode(uri: &str) -> String {
    let bytes = uri.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrices_compose_and_mirror() {
        let mut scale = IDENTITY;
        scale[0][0] = 2.0;
        let mut shift = IDENTITY;
        shift[3] = [1.0, 2.0, 3.0, 1.0];
        let m = multiply(&shift, &scale);
        assert_eq!(transform_point(&m, [1.0, 1.0, 1.0]), [3.0, 3.0, 4.0]);
        assert_eq!(determinant(&m), 2.0);
        let mut mirror = IDENTITY;
        mirror[0][0] = -1.0;
        assert!(determinant(&mirror) < 0.0);
        // A normal through a stretch stays perpendicular to the surface.
        let n = normalize(multiply3(&cofactor(&scale), [1.0, 1.0, 0.0]));
        assert!(
            (n[0] - 0.4472).abs() < 1e-3 && (n[1] - 0.8944).abs() < 1e-3,
            "{n:?}"
        );
    }
}
