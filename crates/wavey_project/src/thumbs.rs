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
    if meta.kind != Kind::Texture || meta.status != Status::Ok || meta.source.size > MAX_SOURCE {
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
}
