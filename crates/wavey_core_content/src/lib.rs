//! Wavey Core Content (spec §7.8): Wavey's own files standing in for the
//! content Roblox ships with its client, under the same `rbxasset://` paths,
//! so a scene made for Roblox's built-in sky, fonts, particles and character
//! sounds renders and plays with no Roblox download and no Roblox file.
//!
//! In the `wavey` profile `wavey_assets` resolves `rbxasset://` through
//! [`get`] alone. A path with no entry has no content: callers degrade as for
//! any missing file (no texture, the fallback font, silence).
//!
//! Everything here is listed with its licence in `CONTENT.toml`.

/// The current version of the set; bumps with any change to what is served.
pub const VERSION: u32 = 1;

macro_rules! generated {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_bytes!(concat!("../content/", $path)) as &[u8])),*]
    };
}

/// Files drawn and synthesised by `scripts/wavey/gen_core_content.py`.
const GENERATED: &[(&str, &[u8])] = generated![
    "sky/moon.jpg",
    "sky/sky512_bk.tex",
    "sky/sky512_dn.tex",
    "sky/sky512_ft.tex",
    "sky/sky512_lf.tex",
    "sky/sky512_rt.tex",
    "sky/sky512_up.tex",
    "sky/sun.jpg",
    "sounds/action_falling.ogg",
    "sounds/action_footsteps_plastic.mp3",
    "sounds/action_get_up.mp3",
    "sounds/action_jump.mp3",
    "sounds/action_jump_land.mp3",
    "sounds/action_swim.mp3",
    "sounds/clickfast.wav",
    "sounds/impact_water.mp3",
    "sounds/uuhhh.mp3",
    "textures/face.png",
    "textures/particles/fire_main.dds",
    "textures/particles/smoke_main.dds",
    "textures/particles/sparkles_main.dds",
    "textures/SpawnLocation.png",
    "textures/ui/GuiImagePlaceholder.png",
];

/// The OFL fonts upstream ships for its own interface, served as faces.
const FONTS: &[(&str, &[u8])] = &[
    (
        "fonts/wavey/JetBrainsMono-Medium.ttf",
        include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf"),
    ),
    (
        "fonts/wavey/JetBrainsMono-Regular.ttf",
        include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"),
    ),
    (
        "fonts/wavey/Manrope-Bold.ttf",
        include_bytes!("../../../assets/fonts/Manrope-Bold.ttf"),
    ),
    (
        "fonts/wavey/Manrope-Medium.ttf",
        include_bytes!("../../../assets/fonts/Manrope-Medium.ttf"),
    ),
    (
        "fonts/wavey/Manrope-Regular.ttf",
        include_bytes!("../../../assets/fonts/Manrope-Regular.ttf"),
    ),
    (
        "fonts/wavey/Manrope-SemiBold.ttf",
        include_bytes!("../../../assets/fonts/Manrope-SemiBold.ttf"),
    ),
];

/// Family descriptors in the client's format (`{"name","faces":[…]}`).
/// Faces missing from a family (Light, Italic, Black) are matched to the
/// nearest one by the text stack.
const SANS: &str = r#"{"name":"Manrope","faces":[
{"name":"Regular","weight":400,"style":"normal","assetId":"rbxasset://fonts/wavey/Manrope-Regular.ttf"},
{"name":"Medium","weight":500,"style":"normal","assetId":"rbxasset://fonts/wavey/Manrope-Medium.ttf"},
{"name":"SemiBold","weight":600,"style":"normal","assetId":"rbxasset://fonts/wavey/Manrope-SemiBold.ttf"},
{"name":"Bold","weight":700,"style":"normal","assetId":"rbxasset://fonts/wavey/Manrope-Bold.ttf"}]}"#;
const MONO: &str = r#"{"name":"JetBrains Mono","faces":[
{"name":"Regular","weight":400,"style":"normal","assetId":"rbxasset://fonts/wavey/JetBrainsMono-Regular.ttf"},
{"name":"Medium","weight":500,"style":"normal","assetId":"rbxasset://fonts/wavey/JetBrainsMono-Medium.ttf"}]}"#;

/// The client's family names that Core Content answers, and with which face
/// set. Every other family falls back to the text stack's default.
const FAMILIES: &[(&str, &str)] = &[
    ("Arial", SANS),
    ("Arimo", SANS),
    ("BuilderSans", SANS),
    ("GothamSSm", SANS),
    ("LegacyArial", SANS),
    ("Montserrat", SANS),
    ("Nunito", SANS),
    ("Roboto", SANS),
    ("SourceSansPro", SANS),
    ("Inconsolata", MONO),
    ("RobotoMono", MONO),
];

/// The bytes Core Content serves for `rbxasset://<path>`, if any. `path` is
/// the part after the scheme; like the client, matching is case-blind and
/// takes `\` for `/`.
pub fn get(path: &str) -> Option<&'static [u8]> {
    let path = path.replace('\\', "/");
    let path = path.trim_start_matches('/');
    if let Some(family) = path
        .strip_prefix("fonts/families/")
        .and_then(|file| file.strip_suffix(".json"))
    {
        return FAMILIES
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(family))
            .map(|(_, json)| json.as_bytes());
    }
    GENERATED
        .iter()
        .chain(FONTS)
        .find(|(entry, _)| entry.eq_ignore_ascii_case(path))
        .map(|(_, bytes)| *bytes)
}

/// Every served path, families included, for listings and build reports.
pub fn paths() -> impl Iterator<Item = String> {
    GENERATED
        .iter()
        .chain(FONTS)
        .map(|(path, _)| (*path).to_owned())
        .chain(
            FAMILIES
                .iter()
                .map(|(name, _)| format!("fonts/families/{name}.json")),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    fn manifest_files(section: &str) -> BTreeSet<String> {
        let manifest = include_str!("../CONTENT.toml");
        let start = manifest
            .find(&format!("[{section}]"))
            .expect("section present");
        let body = &manifest[start..];
        let list = &body[body.find("files = [").expect("files list")..];
        let list = &list[..list.find(']').expect("list closes")];
        list.lines()
            .filter_map(|line| line.trim().strip_prefix('"'))
            .filter_map(|line| line.split('"').next())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn manifest_table_and_files_agree() {
        let generated: BTreeSet<String> = GENERATED.iter().map(|(p, _)| (*p).to_owned()).collect();
        assert_eq!(generated, manifest_files("generated"));
        let fonts: BTreeSet<String> = FONTS.iter().map(|(p, _)| (*p).to_owned()).collect();
        assert_eq!(fonts, manifest_files("fonts"));

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let mut on_disk = BTreeSet::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    let relative = path.strip_prefix(&root).unwrap();
                    on_disk.insert(relative.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        assert_eq!(on_disk, generated, "content/ and the table differ");
    }

    #[test]
    fn lookup_is_case_blind_and_takes_backslashes() {
        assert!(get("textures/SpawnLocation.png").is_some());
        assert!(get("Textures\\spawnlocation.PNG").is_some());
        assert!(get("/sky/sun.jpg").is_some());
        assert!(get("textures/no-such-file.png").is_none());
    }

    #[test]
    fn default_sky_is_complete() {
        for face in ["up", "dn", "lf", "rt", "ft", "bk"] {
            let bytes = get(&format!("sky/sky512_{face}.tex")).expect(face);
            assert!(bytes.starts_with(b"\x89PNG"), "{face}");
        }
    }

    #[test]
    fn every_family_face_is_served() {
        for (name, json) in FAMILIES {
            assert_eq!(
                get(&format!("fonts/families/{name}.json")),
                Some(json.as_bytes())
            );
            for face in json.split("rbxasset://").skip(1) {
                let path = face.split('"').next().unwrap();
                assert!(get(path).is_some(), "{name}: {path}");
            }
        }
        assert!(get("fonts/families/Creepster.json").is_none());
    }

    #[test]
    fn sounds_are_wav() {
        for path in paths().filter(|p| p.starts_with("sounds/")) {
            assert!(get(&path).unwrap().starts_with(b"RIFF"), "{path}");
        }
    }
}
