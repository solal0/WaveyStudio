//! Names and paths (spec §5.2 rule 6, §6.6): project paths are `/`-separated,
//! NFC, relative; file names are made legal on every OS; two paths that
//! differ only by case collide.

use std::borrow::Cow;

use crate::Error;

/// Windows device names, legal nowhere as a file's stem.
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const ILLEGAL: [char; 9] = ['<', '>', ':', '"', '|', '?', '*', '/', '\\'];

/// The sidecar's extension; a dropped file can't end with it.
pub const SIDECAR: &str = ".wavemeta";

/// Files a folder drop leaves out by default.
pub const JUNK: [&str; 4] = [".DS_Store", "Thumbs.db", "desktop.ini", "__MACOSX"];

/// `text` in Unicode NFC.
pub fn nfc(text: &str) -> Cow<'_, str> {
    icu_normalizer::ComposingNormalizerBorrowed::new_nfc().normalize(text)
}

/// The key two paths collide on: NFC, then lower case.
pub fn fold(path: &str) -> String {
    nfc(path).to_lowercase()
}

/// `name` made legal as one file name on every OS, deterministically:
/// illegal and control characters become `_`, trailing dots and spaces go,
/// a device name gets a `_` after its stem, and a name ending in the
/// sidecar extension gets one too. `None` when it was already fine.
pub fn sanitize(original: &str) -> Option<String> {
    let mut out: String = nfc(original)
        .chars()
        .map(|c| {
            if c.is_control() || ILLEGAL.contains(&c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = out.trim_end_matches(['.', ' ']).len();
    out.truncate(trimmed);
    if out.is_empty() {
        out.push('_');
    }
    let stem = out.split('.').next().unwrap_or("");
    if RESERVED
        .iter()
        .any(|r| r.eq_ignore_ascii_case(stem.trim_end()))
    {
        out.insert(stem.len(), '_');
    }
    if out.to_ascii_lowercase().ends_with(SIDECAR) {
        out.push('_');
    }
    (out != original).then_some(out)
}

/// `path` checked as a project-relative path: not empty, no drive or root,
/// no `..`, `.`, empty segment or `\`. Returns it in NFC.
pub fn relative(path: &str) -> Result<String, Error> {
    let bad = || Error::BadPath(path.to_string());
    if path.is_empty() || path.starts_with('/') || path.contains('\\') || path.contains(':') {
        return Err(bad());
    }
    if path
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(bad());
    }
    Ok(nfc(path).into_owned())
}

/// `parent/name`, or `name` at the root.
pub fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

/// `name` with ` (n)` before its extension: `a.png` → `a (2).png`.
pub fn numbered(name: &str, n: u32) -> String {
    match name.rfind('.').filter(|&dot| dot > 0) {
        Some(dot) => format!("{} ({n}){}", &name[..dot], &name[dot..]),
        None => format!("{name} ({n})"),
    }
}

/// Lower-case ASCII words joined by `-`, for ids made from a name.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_deterministically() {
        assert_eq!(sanitize("ok.png"), None);
        assert_eq!(sanitize("a<b>:c.txt").as_deref(), Some("a_b__c.txt"));
        assert_eq!(sanitize("trail. . ").as_deref(), Some("trail"));
        assert_eq!(sanitize("CON").as_deref(), Some("CON_"));
        assert_eq!(sanitize("nul.txt").as_deref(), Some("nul_.txt"));
        assert_eq!(sanitize("console.txt"), None);
        assert_eq!(sanitize("x.wavemeta").as_deref(), Some("x.wavemeta_"));
        assert_eq!(sanitize("...").as_deref(), Some("_"));
        assert_eq!(sanitize("tab\there").as_deref(), Some("tab_here"));
    }

    #[test]
    fn nfc_and_case_fold_collide() {
        // "é" precomposed vs "e" + combining acute.
        assert_eq!(fold("Caf\u{e9}.PNG"), fold("cafe\u{301}.png"));
        assert_eq!(sanitize("cafe\u{301}").as_deref(), Some("caf\u{e9}"));
    }

    #[test]
    fn relative_paths_stay_inside() {
        assert_eq!(relative("assets/a.png").unwrap(), "assets/a.png");
        for bad in ["", "/a", "a/../b", "a//b", "a\\b", "C:/a", "./a", "a/"] {
            assert!(relative(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn numbering_and_slugs() {
        assert_eq!(numbered("a.png", 2), "a (2).png");
        assert_eq!(numbered("README", 3), "README (3)");
        assert_eq!(numbered(".env", 2), ".env (2)");
        assert_eq!(slug("My  Cool Game!"), "my-cool-game");
    }
}
