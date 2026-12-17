//! wavey: content URI schemes.
//!
//! Roblox content keeps Roblox's names everywhere: `rbxassetid://` for an
//! asset by number, `rbxasset://` for a built-in file, and so on. Wavey's
//! own scheme is `waveyasset://<guid>[/<key>]`, a file of the project's
//! `assets/` folder (see `wavey_assets::project`).
//!
//! Wavey once spelled the Roblox schemes its own way; those spellings are
//! still read, and written back in Roblox's:
//!
//! | Old Wavey spelling  | Roblox            | Meaning                    |
//! |---------------------|-------------------|----------------------------|
//! | `waveyasset://path` | `rbxasset://`     | a built-in content file    |
//! | `waveyassetid://`   | `rbxassetid://`   | an asset by number         |
//! | `waveythumb://`     | `rbxthumb://`     | a thumbnail                |
//! | `waveygameasset://` | `rbxgameasset://` | a game's named asset       |
//! | `waveyhttp://`      | `rbxhttp://`      | a legacy web path          |
//!
//! `waveyasset://` followed by a GUID is a project asset, never respelled.

use std::borrow::Cow;

use crate::{Content, Ref, Variant, WeakDom};

/// `(wavey, roblox)` scheme names.
pub const PAIRS: [(&str, &str); 5] = [
    ("waveyassetid", "rbxassetid"),
    ("waveyasset", "rbxasset"),
    ("waveythumb", "rbxthumb"),
    ("waveygameasset", "rbxgameasset"),
    ("waveyhttp", "rbxhttp"),
];

/// Which file is being written. Both now write Roblox's names; a `.wavey`
/// scene and a Roblox place differ only in the project assets they can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spelling {
    Wavey,
    Roblox,
}

/// The project asset scheme, `waveyasset://<guid>[/<key>]`.
pub const PROJECT: &str = "waveyasset://";

/// Whether `rest` (what follows a `://`) starts with a GUID, as a project
/// asset's does: `8-4-4-4-12` hex digits, then no further letter or digit
/// (the end, a `/` and a key, a closing quote).
pub fn starts_with_guid(rest: &str) -> bool {
    let bytes = rest.as_bytes();
    bytes.len() >= 36
        && bytes.get(36).is_none_or(|c| !c.is_ascii_alphanumeric())
        && bytes[..36].iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// Whether `uri` names a project asset (`waveyasset://<guid>`, or the older
/// `wavey://<guid>`).
pub fn is_project(uri: &str) -> bool {
    uri.split_once("://").is_some_and(|(scheme, rest)| {
        (scheme.eq_ignore_ascii_case("waveyasset") || scheme.eq_ignore_ascii_case("wavey"))
            && starts_with_guid(rest)
    })
}

/// `uri` in Roblox's spelling, or `None` when it already is (or is no
/// content URI at all: `https://`, a plain string, a project asset). Scheme
/// names match case-blind, as Roblox's do. `_to` is kept for callers: every
/// file writes Roblox's names now.
fn respell(uri: &str, _to: Spelling) -> Option<String> {
    let (scheme, rest) = uri.split_once("://")?;
    let lower = scheme.to_ascii_lowercase();
    if lower == "waveyasset" && starts_with_guid(rest) {
        return None;
    }
    let target = PAIRS
        .iter()
        .find_map(|(wavey, roblox)| (lower == *wavey).then_some(*roblox))?;
    Some(format!("{target}://{rest}"))
}

/// The engine's (Roblox's) spelling: what the reflection database, the
/// renderer's tables and Roblox files use.
pub fn to_roblox(uri: &str) -> Cow<'_, str> {
    respell(uri, Spelling::Roblox).map_or(Cow::Borrowed(uri), Cow::Owned)
}

/// What a creator sees: Roblox's names, like [`to_roblox`].
pub fn to_wavey(uri: &str) -> Cow<'_, str> {
    respell(uri, Spelling::Wavey).map_or(Cow::Borrowed(uri), Cow::Owned)
}

/// `uri` in `to`'s spelling.
pub fn spell(uri: &str, to: Spelling) -> Cow<'_, str> {
    match to {
        Spelling::Wavey => to_wavey(uri),
        Spelling::Roblox => to_roblox(uri),
    }
}

/// Whether two content URIs name the same thing, whichever spelling each
/// uses.
pub fn same(a: &str, b: &str) -> bool {
    to_roblox(a) == to_roblox(b)
}

/// `uri` with its scheme's prefix (`rbxasset://` or `waveyasset://`, any
/// case) removed, when its scheme is `roblox_scheme` in either spelling.
pub fn strip<'a>(uri: &'a str, roblox_scheme: &str) -> Option<&'a str> {
    let (scheme, rest) = uri.split_once("://")?;
    let wavey = PAIRS.iter().find(|(_, r)| *r == roblox_scheme)?.0;
    (scheme.eq_ignore_ascii_case(roblox_scheme) || scheme.eq_ignore_ascii_case(wavey))
        .then_some(rest)
}

/// Respells a value that holds content URIs: a string that is one, a
/// `Content`, a `Font`'s family and face. True when it changed.
pub fn respell_variant(value: &mut Variant, to: Spelling) -> bool {
    let mut changed = false;
    let mut swap = |text: &mut String| {
        if let Some(new) = respell(text, to) {
            *text = new;
            changed = true;
        }
    };
    match value {
        Variant::String(text) => swap(text),
        Variant::Content(Content::Uri(text)) => swap(text),
        Variant::Font(font) => {
            swap(&mut font.family);
            if let Some(face) = &mut font.cached_face_id {
                swap(face);
            }
        }
        _ => {}
    }
    changed
}

/// Respells every old Wavey scheme name in Luau source, where it starts a
/// word: `"waveyassetid://" .. id` becomes `"rbxassetid://" .. id`. A
/// project asset's `waveyasset://<guid>` stays. `_to` as for [`respell`].
pub fn respell_source(source: &str, _to: Spelling) -> Cow<'_, str> {
    let mut out: Option<String> = None;
    for (from, into) in PAIRS {
        let needle = format!("{from}://");
        let text = out.as_deref().unwrap_or(source);
        if !text.contains(&needle) {
            continue;
        }
        let mut result = String::with_capacity(text.len() + 16);
        let mut rest = text;
        while let Some(at) = rest.find(&needle) {
            let starts_word = rest[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'))
                && !(from == "waveyasset" && starts_with_guid(&rest[at + needle.len()..]));
            result.push_str(&rest[..at]);
            result.push_str(if starts_word { into } else { from });
            result.push_str("://");
            rest = &rest[at + needle.len()..];
        }
        result.push_str(rest);
        out = Some(result);
    }
    out.map_or(Cow::Borrowed(source), Cow::Owned)
}

/// What [`respell_dom`] changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Respelled {
    /// Property values (and font families) respelled.
    pub values: usize,
    /// Scripts whose source had a URI literal respelled.
    pub scripts: usize,
}

/// Respells every content URI in `dom`; with `sources`, the URI literals in
/// scripts' `Source` too. Writes the instances directly, logging no change:
/// it is meant for a copy on its way to or from a file.
pub fn respell_dom(dom: &mut WeakDom, to: Spelling, sources: bool) -> Respelled {
    let mut done = Respelled::default();
    let refs: Vec<Ref> = dom.all_refs().collect();
    for referent in refs {
        let Some(instance) = dom.get_mut(referent) else {
            continue;
        };
        for (name, value) in instance.properties_mut().iter_mut() {
            if name == "Source" {
                if sources {
                    if let Variant::String(text) = value {
                        if let Cow::Owned(new) = respell_source(text, to) {
                            *text = new;
                            done.scripts += 1;
                        }
                    }
                }
                continue;
            }
            if respell_variant(value, to) {
                done.values += 1;
            }
        }
    }
    done
}

/// Whether anything in `dom` is spelled the other way from `to`.
pub fn needs_respell(dom: &WeakDom, to: Spelling) -> bool {
    dom.all_refs().any(|referent| {
        dom.get(referent).is_some_and(|instance| {
            instance
                .properties()
                .iter()
                .any(|(name, value)| name != "Source" && respell_variant(&mut value.clone(), to))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUID: &str = "9e39894e-b481-4d5f-92bd-ebd196f4dbf3";

    #[test]
    fn roblox_names_stay_and_old_wavey_spellings_become_them() {
        assert_eq!(to_wavey("rbxassetid://12"), "rbxassetid://12");
        assert_eq!(to_wavey("waveyassetid://12"), "rbxassetid://12");
        assert_eq!(to_wavey("RbxAsset://sky/sun.jpg"), "RbxAsset://sky/sun.jpg");
        assert_eq!(
            to_roblox("waveyasset://sky/sun.jpg"),
            "rbxasset://sky/sun.jpg"
        );
        assert_eq!(
            to_roblox("waveythumb://type=Asset"),
            "rbxthumb://type=Asset"
        );
        assert_eq!(to_wavey("https://example.com/a"), "https://example.com/a");
        assert_eq!(to_wavey("waveyasset://x"), "rbxasset://x");
        let project = format!("waveyasset://{GUID}/mesh:Crate");
        assert_eq!(to_roblox(&project), project);
        assert!(is_project(&project) && is_project(&format!("wavey://{GUID}")));
        assert!(!is_project("waveyasset://textures/face.png"));
        assert_eq!(to_wavey("plain text"), "plain text");
        assert!(same("rbxassetid://5", "waveyassetid://5"));
        assert_eq!(
            strip("waveyasset://fonts/a.ttf", "rbxasset"),
            Some("fonts/a.ttf")
        );
        assert_eq!(
            strip("RBXASSET://fonts/a.ttf", "rbxasset"),
            Some("fonts/a.ttf")
        );
        assert_eq!(strip("rbxassetid://1", "rbxasset"), None);
    }

    #[test]
    fn source_literals_respell_only_where_a_word_starts() {
        let old = format!(
            r#"local a = "waveyassetid://" .. id
local b = 'waveyasset://sounds/x.wav'
local c = "mywaveyasset://keep"
local d = "waveyasset://{GUID}""#
        );
        let now = respell_source(&old, Spelling::Wavey);
        assert!(now.contains(r#""rbxassetid://" .. id"#));
        assert!(now.contains("'rbxasset://sounds/x.wav'"));
        assert!(now.contains("mywaveyasset://keep"));
        assert!(now.contains(&format!("waveyasset://{GUID}")));
        assert_eq!(respell_source(&now, Spelling::Roblox), now);
    }

    #[test]
    fn a_dom_respells_values_fonts_and_optionally_sources() {
        let mut dom = WeakDom::new();
        let part = dom.new_instance("Decal", "D", None);
        let _ = dom.set_property(
            part,
            "Texture",
            Variant::Content(Content::Uri("waveyassetid://9".into())),
        );
        let _ = dom.set_property(
            part,
            "Name2",
            Variant::String("waveyasset://textures/face.png".into()),
        );
        let script = dom.new_instance("Script", "S", None);
        let _ = dom.set_property(
            script,
            "Source",
            Variant::String("print('waveyassetid://1')".into()),
        );
        assert!(needs_respell(&dom, Spelling::Wavey));
        let done = respell_dom(&mut dom, Spelling::Wavey, true);
        assert_eq!(
            done,
            Respelled {
                values: 2,
                scripts: 1
            }
        );
        assert!(!needs_respell(&dom, Spelling::Wavey));
        let decal = dom.get(part).unwrap();
        assert_eq!(
            decal.properties()["Texture"],
            Variant::Content(Content::Uri("rbxassetid://9".into()))
        );
        let source = &dom.get(script).unwrap().properties()["Source"];
        assert_eq!(source, &Variant::String("print('rbxassetid://1')".into()));
    }
}
