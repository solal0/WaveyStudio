//! Previews (spec §6.10): small PNG thumbnails of textures, cached under
//! `.wavey/cache/thumbs/<sha256>.png` so the same picture is made once,
//! whatever its path. Made off the UI thread by the caller.

use std::path::PathBuf;

use crate::meta::Status;
use crate::{disk, Kind, Project, STATE_DIR};

/// The longest side of a thumbnail, in pixels.
pub const SIZE: u32 = 64;
/// Larger sources are not decoded for a preview.
const MAX_SOURCE: u64 = 64 * 1024 * 1024;

/// The thumbnail of `rel`, made if it isn't cached yet. `None` for
/// anything but a texture that imported, or one that can't be decoded.
pub fn thumbnail(project: &Project, rel: &str) -> Option<PathBuf> {
    let meta = project.library().get(rel)?;
    let drawn = matches!(meta.kind, Kind::Texture | Kind::Mesh | Kind::Model);
    if !drawn || meta.status != Status::Ok || meta.source.size > MAX_SOURCE {
        return None;
    }
    let path = project
        .root()
        .join(STATE_DIR)
        .join("cache")
        .join("thumbs")
        .join(format!("{}.png", meta.source.sha256));
    if path.is_file() {
        return Some(path);
    }
    // wavey: a mesh or a model is drawn, its meshes shaded from above.
    if meta.kind != Kind::Texture {
        let meshes: Vec<wavey_mesh::Mesh> = if meta.kind == Kind::Mesh {
            let bytes = std::fs::read(project.path(rel)).ok()?;
            vec![wavey_mesh::parse(&bytes).ok()?]
        } else {
            let content = project.content();
            meta.sub_assets
                .iter()
                .filter(|sub| sub.key.starts_with("mesh:"))
                .filter_map(|sub| content.read(&meta.guid, Some(&sub.key)).ok())
                .filter_map(|bytes| wavey_mesh::parse(&bytes).ok())
                .collect()
        };
        let picture = mesh_picture(&meshes, SIZE)?;
        let mut png = Vec::new();
        picture
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .ok()?;
        disk::write_atomic(&path, &png).ok()?;
        return Some(path);
    }
    let bytes = std::fs::read(project.path(rel)).ok()?;
    let asset = wavey_assets::Asset {
        kind: wavey_assets::sniff(&bytes),
        bytes,
    };
    let image = wavey_assets::decode_image(&asset).ok()?;
    let (w, h) = image.dimensions();
    let scale = (SIZE as f32 / w.max(h).max(1) as f32).min(1.0);
    let small = image::imageops::thumbnail(
        &image,
        ((w as f32 * scale).round() as u32).max(1),
        ((h as f32 * scale).round() as u32).max(1),
    );
    let mut png = Vec::new();
    small
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    disk::write_atomic(&path, &png).ok()?;
    Some(path)
}

/// `meshes` drawn together, `size` square on transparent: seen from the
/// front-right and a little above, each triangle shaded by how much it
/// faces the light. `None` when there is nothing to draw.
pub fn mesh_picture(meshes: &[wavey_mesh::Mesh], size: u32) -> Option<image::RgbaImage> {
    let (yaw, pitch) = (35f32.to_radians(), 25f32.to_radians());
    let view = |p: [f32; 3]| {
        let (x, z) = (p[0] * yaw.cos() - p[2] * yaw.sin(), p[0] * yaw.sin() + p[2] * yaw.cos());
        let (y, z) = (p[1] * pitch.cos() - z * pitch.sin(), p[1] * pitch.sin() + z * pitch.cos());
        [x, y, z]
    };
    let mut triangles = Vec::new();
    for mesh in meshes {
        for tri in mesh.indices.as_chunks::<3>().0 {
            let corner = |i: u32| mesh.vertices.get(i as usize).map(|v| view(v.position));
            if let (Some(a), Some(b), Some(c)) = (corner(tri[0]), corner(tri[1]), corner(tri[2])) {
                triangles.push([a, b, c]);
            }
        }
    }
    let points = triangles.iter().flatten();
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in points {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    let extent = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    if triangles.is_empty() || !extent.is_finite() || extent <= 0.0 {
        return None;
    }
    let side = size as f32;
    let scale = side * 0.9 / extent;
    let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let screen = |p: [f32; 3]| {
        [
            side / 2.0 + (p[0] - centre[0]) * scale,
            side / 2.0 - (p[1] - centre[1]) * scale,
            p[2],
        ]
    };
    let light = {
        let l = [-0.4f32, 0.8, -0.45];
        let n = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
        [l[0] / n, l[1] / n, l[2] / n]
    };
    let mut depth = vec![f32::MAX; (size * size) as usize];
    let mut picture = image::RgbaImage::new(size, size);
    for [a, b, c] in triangles {
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len == 0.0 {
            continue;
        }
        // Either winding: a triangle is lit on the side facing the viewer.
        let facing = (n[2] / len).signum();
        let lit = ((n[0] * light[0] + n[1] * light[1] + n[2] * light[2]) / len * -facing).max(0.0);
        let shade = (70.0 + 170.0 * lit) as u8;
        let colour = image::Rgba([shade, shade, (shade as f32 * 1.06).min(255.0) as u8, 255]);
        let (a, b, c) = (screen(a), screen(b), screen(c));
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-6 {
            continue;
        }
        let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as u32;
        let x1 = (a[0].max(b[0]).max(c[0]).ceil() as u32).min(size - 1);
        let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as u32;
        let y1 = (a[1].max(b[1]).max(c[1]).ceil() as u32).min(size - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((b[0] - px) * (c[1] - py) - (b[1] - py) * (c[0] - px)) / area;
                let w1 = ((c[0] - px) * (a[1] - py) - (c[1] - py) * (a[0] - px)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * a[2] + w1 * b[2] + w2 * c[2];
                let slot = &mut depth[(y * size + x) as usize];
                // Nearer is smaller z: the view looks down +z.
                if z < *slot {
                    *slot = z;
                    picture.put_pixel(x, y, colour);
                }
            }
        }
    }
    Some(picture)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;
    use crate::project::tests::new_project;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbaImage::from_pixel(w, h, image::Rgba([1, 2, 3, 255]))
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn textures_get_one_cached_thumbnail_and_nothing_else_does() {
        let (_dir, project) = new_project();
        let assets = project.root().join("assets");
        std::fs::write(assets.join("wide.png"), png(256, 128)).unwrap();
        std::fs::write(assets.join("same.png"), png(256, 128)).unwrap();
        std::fs::write(assets.join("notes.txt"), "hi").unwrap();
        project.reconcile(&AtomicBool::new(false));

        let thumb = thumbnail(&project, "assets/wide.png").unwrap();
        let small = image::open(&thumb).unwrap();
        assert_eq!((small.width(), small.height()), (64, 32));
        // Same bytes, same thumbnail.
        assert_eq!(thumbnail(&project, "assets/same.png").unwrap(), thumb);
        assert_eq!(thumbnail(&project, "assets/notes.txt"), None);
    }

    #[test]
    fn a_mesh_draws_inside_its_square() {
        let v = |x: f32, y: f32, z: f32| wavey_mesh::Vertex {
            position: [x, y, z],
            normal: [0.0, 0.0, 1.0],
            uv: [0.0, 0.0],
            color: [255; 4],
        };
        let mesh = wavey_mesh::Mesh {
            vertices: vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
            indices: vec![0, 1, 2],
            version: (4, 0),
            lods: vec![0..1],
            bounds: wavey_mesh::Aabb {
                min: [0.0; 3],
                max: [1.0, 1.0, 0.0],
            },
        };
        let picture = mesh_picture(&[mesh], 32).unwrap();
        let drawn = picture.pixels().filter(|p| p[3] == 255).count();
        assert!(drawn > 50, "{drawn} pixels drawn");
        assert_eq!(mesh_picture(&[], 32), None);
    }
}
