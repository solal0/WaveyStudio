//! Roblox Studio's own Explorer icons for the Roblox Studio themes, read at
//! run time from the Roblox install on this machine. They are Roblox's, so
//! none is shipped or copied anywhere: without an install the themes fall
//! back to Wavey's own kit.
//!
//! Dark and Light read today's per-class PNGs
//! (`content/studio_svg_textures/Shared/InsertableObjects`); the Retro themes
//! read the classic 16-pixel strip (`content/textures/ClassImages.PNG`),
//! sliced by the `ExplorerImageIndex` of `ReflectionMetadata.xml`. Each icon
//! goes into an [`IconOverlay`] as a one-image SVG, so it layers and
//! rasterizes like any theme's own drawings.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use base64::Engine;

use crate::packs::IconOverlay;
use crate::theme::{
    ThemePack, ROBLOX_STUDIO_DARK_ID, ROBLOX_STUDIO_LIGHT_ID, ROBLOX_STUDIO_RETRO_DARK_ID,
    ROBLOX_STUDIO_RETRO_ID,
};

/// The built-in themes' own drawings: `<id>/icons` for the Explorer,
/// `<id>/toolbar` for the ribbon (keyed by Lucide name).
#[derive(rust_embed::RustEmbed)]
#[folder = "$CARGO_MANIFEST_DIR/../../assets/themes"]
#[include = "*/icons/*.svg"]
#[include = "*/toolbar/*.svg"]
struct ThemeDrawings;

/// `kind` (`icons` or `toolbar`) of the built-in theme `id`, by lower-cased
/// file stem; empty for a theme that ships none.
pub(crate) fn embedded(id: &str, kind: &str) -> HashMap<String, Arc<[u8]>> {
    let prefix = format!("{id}/{kind}/");
    ThemeDrawings::iter()
        .filter_map(|path| {
            let stem = path
                .strip_prefix(&prefix)?
                .strip_suffix(".svg")?
                .to_lowercase();
            Some((
                stem,
                Arc::from(ThemeDrawings::get(&path)?.data.into_owned()),
            ))
        })
        .collect()
}

/// The icons `pack` draws its Explorer with: Studio's own for a Roblox
/// Studio theme when Roblox is installed, then the theme's own, installed
/// or built in.
pub(crate) fn for_theme(pack: &ThemePack) -> Option<IconOverlay> {
    static DARK: OnceLock<Option<IconOverlay>> = OnceLock::new();
    static LIGHT: OnceLock<Option<IconOverlay>> = OnceLock::new();
    static CLASSIC: OnceLock<Option<IconOverlay>> = OnceLock::new();
    let studio = match pack.id.as_str() {
        ROBLOX_STUDIO_DARK_ID => DARK.get_or_init(|| modern("Dark")),
        ROBLOX_STUDIO_LIGHT_ID => LIGHT.get_or_init(|| modern("Light")),
        ROBLOX_STUDIO_RETRO_ID | ROBLOX_STUDIO_RETRO_DARK_ID => CLASSIC.get_or_init(classic),
        _ => &None,
    };
    studio.clone().or_else(|| pack.icons.clone()).or_else(|| {
        let files = embedded(&pack.id, "icons");
        (!files.is_empty()).then(|| IconOverlay::from_files(files))
    })
}

/// The newest installed Roblox version folder holding every one of `files`.
fn install_with(files: &[&str]) -> Option<PathBuf> {
    let versions = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("Roblox")
        .join("Versions");
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(versions)
        .ok()?
        .flatten()
        .filter(|entry| files.iter().all(|file| entry.path().join(file).exists()))
        .map(|entry| {
            let modified = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (modified, entry.path())
        })
        .collect();
    found.sort();
    found.pop().map(|(_, path)| path)
}

/// `Class@2x.png` (or `Class.png`) for every class Studio draws, in `mode`.
fn modern(mode: &str) -> Option<IconOverlay> {
    let folder = format!("content/studio_svg_textures/Shared/InsertableObjects/{mode}/Standard");
    let dir = install_with(&[&folder])?.join(folder);
    let mut files = HashMap::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".png") else {
            continue;
        };
        let (class, sharp) = match stem.strip_suffix("@2x") {
            Some(class) => (class, true),
            None if stem.contains('@') => continue,
            None => (stem, false),
        };
        let key = class.to_lowercase();
        if !sharp && files.contains_key(&key) {
            continue;
        }
        if let Ok(png) = std::fs::read(entry.path()) {
            files.insert(key, wrap(&png));
        }
    }
    (!files.is_empty()).then(|| IconOverlay::from_files(files))
}

/// The classic strip, one 16-pixel tile per `ExplorerImageIndex`.
const CLASSIC_FILES: [&str; 2] = ["content/textures/ClassImages.PNG", "ReflectionMetadata.xml"];

fn classic() -> Option<IconOverlay> {
    // A Player install has the strip but not the metadata: Studio's only.
    let root = install_with(&CLASSIC_FILES)?;
    let metadata = std::fs::read_to_string(root.join("ReflectionMetadata.xml")).ok()?;
    let sheet = image::open(root.join("content/textures/ClassImages.PNG"))
        .ok()?
        .into_rgba8();
    let tiles = sheet.width() / 16;
    let mut files = HashMap::new();
    for (class, index) in explorer_indices(&metadata) {
        if index >= tiles {
            continue;
        }
        let tile = image::imageops::crop_imm(&sheet, index * 16, 0, 16, 16).to_image();
        let mut png = Vec::new();
        if tile
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .is_ok()
        {
            files.insert(class.to_lowercase(), wrap(&png));
        }
    }
    (!files.is_empty()).then(|| IconOverlay::from_files(files))
}

/// `(class, ExplorerImageIndex)` for every class `ReflectionMetadata.xml`
/// gives one. A class item's own `<Properties>` come before its members',
/// so only that first block is read.
fn explorer_indices(xml: &str) -> Vec<(&str, u32)> {
    xml.split(r#"<Item class="ReflectionMetadataClass">"#)
        .skip(1)
        .filter_map(|item| {
            let own = &item[..item.find("</Properties>")?];
            let name = between(own, r#"<string name="Name">"#, "<")?;
            let index = between(own, r#"<string name="ExplorerImageIndex">"#, "<")?;
            Some((name, index.trim().parse().ok()?))
        })
        .collect()
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = text.find(open)? + open.len();
    let len = text[start..].find(close)?;
    Some(&text[start..start + len])
}

/// One PNG as a 16-unit SVG, drawn with hard pixels.
fn wrap(png: &[u8]) -> Arc<[u8]> {
    let data = base64::engine::general_purpose::STANDARD.encode(png);
    Arc::from(
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><image width="16" height="16" image-rendering="optimizeSpeed" href="data:image/png;base64,{data}"/></svg>"#
        )
        .into_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_s_own_index_is_read_and_its_members_are_not() {
        let xml = r#"<roblox><Item class="ReflectionMetadataClass"><Properties>
            <string name="ExplorerImageIndex">1</string><string name="Name">Part</string>
            </Properties><Item class="ReflectionMetadataProperties"><Properties>
            <string name="Name">Size</string><string name="ExplorerImageIndex">9</string>
            </Properties></Item></Item>
            <Item class="ReflectionMetadataClass"><Properties><string name="Name">NoIcon</string></Properties></Item></roblox>"#;
        assert_eq!(explorer_indices(xml), vec![("Part", 1)]);
    }

    #[test]
    fn a_wrapped_png_rasterizes_as_an_icon() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(16, 16, image::Rgba([255, 0, 0, 255]))
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let rgba = crate::class_icons::rasterize_rgba(&wrap(&png), 32).unwrap();
        assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn the_open_palette_themes_bring_explorer_and_toolbar_icons() {
        for id in [
            crate::theme::NORD_ID,
            crate::theme::SOLARIZED_LIGHT_ID,
            crate::theme::GRUVBOX_ID,
        ] {
            let pack = ThemePack::embedded(id).unwrap();
            let icons = for_theme(&pack).expect("its own explorer icons");
            let part = icons.svg("Part", Some("part")).expect("a part icon");
            assert!(crate::class_icons::rasterize(&part).is_some(), "{id}");
            assert!(embedded(id, "toolbar").contains_key("play"), "{id}");
        }
    }

    #[test]
    fn other_themes_keep_their_own_icons() {
        let pack = ThemePack::builtin();
        assert_eq!(for_theme(&pack), pack.icons);
    }

    // Only where Roblox is installed: the strip slices into real tiles.
    #[test]
    fn the_local_install_yields_classic_icons_when_present() {
        if install_with(&CLASSIC_FILES).is_none() {
            return;
        }
        let overlay = classic().expect("an install with the strip slices");
        assert!(overlay.svg("Part", None).is_some());
    }
}
