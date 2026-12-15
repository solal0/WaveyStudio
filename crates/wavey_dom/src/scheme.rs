//! wavey: Wavey's content URI schemes, beside the Roblox ones they replace.
//!
//! A creator sees Wavey's spelling everywhere: in `.wavey` scenes, in the
//! property panel, in what a script reads. The engine resolves both
//! (`wavey_assets::AssetRef::parse`), so a Roblox place keeps working, and
//! Roblox's spelling is still written into `.rbxl`/`.rbxlx` files so Roblox
//! can read them back.
//!
//! | Wavey             | Roblox           | Meaning                        |
//! |-------------------|------------------|--------------------------------|
//! | `waveyasset://`   | `rbxasset://`    | a file of Wavey Core Content   |
//! | `waveyassetid://` | `rbxassetid://`  | an asset by number             |
//! | `waveythumb://`   | `rbxthumb://`    | a thumbnail                    |
//! | `waveygameasset://` | `rbxgameasset://` | a game's named asset        |
//! | `waveyhttp://`    | `rbxhttp://`     | a legacy web path              |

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

/// Which spelling to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spelling {
    Wavey,
    Roblox,
}

/// `uri` in `to`'s spelling, or `None` when it already is (or is no content
/// URI at all: `https://`, a plain string). Scheme names match case-blind,
/// as Roblox's do.
fn respell(uri: &str, to: Spelling) -> Option<String> {
    let (scheme, rest) = uri.split_once("://")?;
    let lower = scheme.to_ascii_lowercase();
    let target = PAIRS.iter().find_map(|(wavey, roblox)| match to {
        Spelling::Roblox if lower == *wavey => Some(*roblox),
        Spelling::Wavey if lower == *roblox => Some(*wavey),
        _ => None,
    })?;
    Some(format!("{target}://{rest}"))
}

/// The engine's (Roblox's) spelling: what the reflection database, the
/// renderer's tables and Roblox files use.
pub fn to_roblox(uri: &str) -> Cow<'_, str> {
    respell(uri, Spelling::Roblox).map_or(Cow::Borrowed(uri), Cow::Owned)
}

/// Wavey's spelling: what a creator sees.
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

/// Respells every scheme name in Luau source, where it starts a word:
/// `"rbxassetid://" .. id` becomes `"waveyassetid://" .. id`. Safe both
/// ways because the engine reads either spelling.
pub fn respell_source(source: &str, to: Spelling) -> Cow<'_, str> {
    let mut out: Option<String> = None;
    for (wavey, roblox) in PAIRS {
        let (from, into) = match to {
            Spelling::Wavey => (roblox, wavey),
            Spelling::Roblox => (wavey, roblox),
        };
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
                .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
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

    #[test]
    fn each_scheme_respells_both_ways_and_others_stay() {
        assert_eq!(to_wavey("rbxassetid://12"), "waveyassetid://12");
        assert_eq!(
            to_wavey("RbxAsset://sky/sun.jpg"),
            "waveyasset://sky/sun.jpg"
        );
        assert_eq!(
            to_roblox("waveyasset://sky/sun.jpg"),
            "rbxasset://sky/sun.jpg"
        );
        assert_eq!(
            to_roblox("waveythumb://type=Asset"),
            "rbxthumb://type=Asset"
        );
        assert_eq!(to_wavey("https://example.com/a"), "https://example.com/a");
        assert_eq!(to_wavey("waveyasset://x"), "waveyasset://x");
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
        let source = r#"local a = "rbxassetid://" .. id
local b = 'rbxasset://sounds/x.wav'
local c = "myrbxasset://keep""#;
        let wavey = respell_source(source, Spelling::Wavey);
        assert!(wavey.contains(r#""waveyassetid://" .. id"#));
        assert!(wavey.contains("'waveyasset://sounds/x.wav'"));
        assert!(wavey.contains("myrbxasset://keep"));
        assert_eq!(respell_source(&wavey, Spelling::Roblox), source);
    }

    #[test]
    fn a_dom_respells_values_fonts_and_optionally_sources() {
        let mut dom = WeakDom::new();
        let part = dom.new_instance("Decal", "D", None);
        let _ = dom.set_property(
            part,
            "Texture",
            Variant::Content(Content::Uri("rbxassetid://9".into())),
        );
        let _ = dom.set_property(
            part,
            "Name2",
            Variant::String("rbxasset://textures/face.png".into()),
        );
        let script = dom.new_instance("Script", "S", None);
        let _ = dom.set_property(
            script,
            "Source",
            Variant::String("print('rbxassetid://1')".into()),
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
            Variant::Content(Content::Uri("waveyassetid://9".into()))
        );
        let source = &dom.get(script).unwrap().properties()["Source"];
        assert_eq!(source, &Variant::String("print('waveyassetid://1')".into()));
    }
}
