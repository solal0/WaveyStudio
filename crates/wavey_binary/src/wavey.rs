//! wavey: the `.wavey` scene format (owner decision 2026-12-09).
//!
//! # Layout, version 1
//!
//! A `.wavey` file is the chunked binary DOM format this crate reads and
//! writes for `.rbxl`/`.rbxm`, under Wavey's own header:
//!
//! | Bytes  | Field                                                   |
//! |--------|---------------------------------------------------------|
//! | 0..8   | magic `<wavey!>`                                        |
//! | 8..14  | signature `89 FF 0D 0A 1A 0A` (catches text-mode damage) |
//! | 14..16 | `.wavey` format version, u16 LE (this is 1)             |
//! | 16..32 | class count, instance count, 8 reserved zero bytes      |
//! | 32..   | chunks (`META`, `SSTR`, `INST`, `PROP`, `PRNT`, `END`)  |
//!
//! Content URIs in a `.wavey` file use Roblox's names for Roblox content
//! (`rbxassetid://`, `rbxasset://`) and `waveyasset://<guid>` for project
//! assets; Wavey's older spellings (`waveyassetid://`, ...; see
//! `wavey_dom::scheme`) are rewritten on save, script sources included.
//!
//! Why this layout: the binary DOM format is the one the whole engine
//! already reads, round-trip tested on real places and keeping properties
//! it does not know; a second serializer for ~950 classes would buy nothing.
//! Its own magic makes a `.wavey` file Wavey's: Roblox does not open it, and
//! its version can move on its own.

use wavey_dom::scheme::{self, Spelling};
use wavey_dom::{Variant, WeakDom};

use crate::{serialize_with_defaults, SerializeError};

/// The file extension, without its dot.
pub const EXTENSION: &str = "wavey";
/// Wavey's magic, in place of the Roblox format's.
pub const MAGIC: &[u8; 8] = b"<wavey!>";
/// The newest `.wavey` format this build reads and the one it writes.
pub const FORMAT_VERSION: u16 = 1;

/// Whether `bytes` start like a `.wavey` file.
pub fn is_wavey(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// `dom` as a `.wavey` file. `default` answers class defaults as for
/// [`serialize_with_defaults`]. Old Wavey spellings of Roblox URIs are
/// written in Roblox's, script literals included; `dom` itself is left as
/// it is.
pub fn serialize<F>(dom: &WeakDom, default: F) -> Result<Vec<u8>, SerializeError>
where
    F: Fn(&str, &str) -> Option<Variant>,
{
    let mut copy = dom.clone();
    scheme::respell_dom(&mut copy, Spelling::Wavey, true);
    let mut bytes = serialize_with_defaults(&copy, default)?;
    bytes[0..8].copy_from_slice(MAGIC);
    bytes[14..16].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
    Ok(bytes)
}

/// `dom` as a Roblox binary file: content URIs (script literals included)
/// back in Roblox's spelling, so Roblox reads them. Copies `dom` only when
/// something in it is spelled Wavey's way.
pub fn serialize_for_roblox<F>(dom: &WeakDom, default: F) -> Result<Vec<u8>, SerializeError>
where
    F: Fn(&str, &str) -> Option<Variant>,
{
    match for_roblox(dom) {
        Some(copy) => serialize_with_defaults(&copy, default),
        None => serialize_with_defaults(dom, default),
    }
}

/// A copy of `dom` in Roblox's spelling, or `None` when it already is.
/// What any Roblox-format writer (binary or XML) saves.
pub fn for_roblox(dom: &WeakDom) -> Option<WeakDom> {
    let scripts_say_wavey = dom.all_refs().any(|referent| {
        dom.get(referent).is_some_and(|instance| {
            matches!(
                instance.properties().get("Source"),
                Some(Variant::String(source))
                    if matches!(scheme::respell_source(source, Spelling::Roblox), std::borrow::Cow::Owned(_))
            )
        })
    });
    if !scripts_say_wavey && !scheme::needs_respell(dom, Spelling::Roblox) {
        return None;
    }
    let mut copy = dom.clone();
    scheme::respell_dom(&mut copy, Spelling::Roblox, true);
    Some(copy)
}

#[cfg(test)]
mod tests {
    use wavey_dom::{Content, Variant, WeakDom};

    use super::*;
    use crate::{deserialize, BinaryError};

    fn place() -> WeakDom {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let decal = dom.new_instance("Decal", "Face", Some(workspace));
        let _ = dom.set_property(
            decal,
            "Texture",
            Variant::Content(Content::Uri("rbxasset://textures/face.png".into())),
        );
        let script = dom.new_instance("Script", "Main", Some(workspace));
        let _ = dom.set_property(
            script,
            "Source",
            Variant::String("local id = 'rbxassetid://5'".into()),
        );
        dom
    }

    /// The text of a string or content property (the binary format reads
    /// a content id back as a string without reflection).
    fn find(dom: &WeakDom, name: &str, property: &str) -> String {
        match dom
            .all_refs()
            .filter_map(|r| dom.get(r))
            .find(|i| i.name() == name)
            .and_then(|i| i.properties().get(property))
            .unwrap()
        {
            Variant::String(text) | Variant::Content(Content::Uri(text)) => text.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_wavey_file_has_its_own_header_and_roblox_names() {
        let mut old = place();
        scheme_set(&mut old, "Face", "waveyasset://textures/face.png");
        let bytes = serialize(&old, |_, _| None).unwrap();
        assert!(is_wavey(&bytes));
        assert_eq!(&bytes[14..16], &FORMAT_VERSION.to_le_bytes());
        let back = deserialize(&bytes).unwrap();
        assert_eq!(find(&back, "Face", "Texture"), "rbxasset://textures/face.png");
        assert_eq!(find(&back, "Main", "Source"), "local id = 'rbxassetid://5'");
    }

    /// Sets `name`'s Texture to `uri`.
    fn scheme_set(dom: &mut WeakDom, name: &str, uri: &str) {
        let target = dom.all_refs().find(|r| dom.get(*r).is_some_and(|i| i.name() == name)).unwrap();
        let _ = dom.set_property(target, "Texture", Variant::Content(Content::Uri(uri.into())));
    }

    #[test]
    fn a_roblox_file_from_a_wavey_scene_is_spelled_for_roblox() {
        let wavey = deserialize(&serialize(&place(), |_, _| None).unwrap()).unwrap();
        let bytes = serialize_for_roblox(&wavey, |_, _| None).unwrap();
        assert!(bytes.starts_with(b"<roblox!"));
        let back = deserialize(&bytes).unwrap();
        assert_eq!(
            find(&back, "Face", "Texture"),
            "rbxasset://textures/face.png"
        );
        assert_eq!(find(&back, "Main", "Source"), "local id = 'rbxassetid://5'");
        assert!(for_roblox(&back).is_none(), "already Roblox's spelling");
    }

    #[test]
    fn a_newer_wavey_file_is_refused_with_a_reason() {
        let mut bytes = serialize(&place(), |_, _| None).unwrap();
        bytes[14..16].copy_from_slice(&(FORMAT_VERSION + 1).to_le_bytes());
        match deserialize(&bytes) {
            Err(BinaryError::NewerWavey { found, supported }) => {
                assert_eq!((found, supported), (FORMAT_VERSION + 1, FORMAT_VERSION));
            }
            other => panic!("{other:?}"),
        }
    }
}
