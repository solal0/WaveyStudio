//! The `wavey` command line's work, as a library so it is tested without a
//! process.
//!
//! * `convert`: a Roblox place or model (`.rbxl`, `.rbxlx`, `.rbxm`,
//!   `.rbxmx`) to a `.wavey` scene. Content URIs become Wavey's spelling
//!   (`rbxasset://` -> `waveyasset://`, ...), script literals included;
//!   nothing else changes, and the engine reads both spellings, so the game
//!   behaves the same.
//! * `export`: a `.wavey` scene back to a Roblox file, in Roblox's
//!   spelling, so a scene can go back to Roblox Studio (spec §22.6).

/// wavey: projects from the command line (spec §5, §6).
pub mod build;
pub mod pack;
pub mod project;
use std::path::{Path, PathBuf};

use wavey_binary::wavey;
use wavey_dom::scheme::{self, Spelling};
use wavey_dom::WeakDom;
use wavey_reflection::ReflectionDatabase;

/// What a conversion did, for its one-line report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted {
    pub output: PathBuf,
    pub instances: usize,
    /// Property values whose URIs were respelled.
    pub values: usize,
    /// Scripts whose URI literals were respelled.
    pub scripts: usize,
}

/// Reads any place or model file the engine reads: `.wavey`, Roblox binary
/// or Roblox XML, told apart by content rather than by name.
pub fn read(path: &Path) -> Result<WeakDom, String> {
    let bytes = std::fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
    if wavey_xml::is_xml(&bytes) {
        let text = std::str::from_utf8(&bytes)
            .map_err(|err| format!("{}: not UTF-8 XML: {err}", path.display()))?;
        wavey_xml::deserialize(text).map_err(|err| format!("{}: {err}", path.display()))
    } else {
        wavey_binary::deserialize(&bytes).map_err(|err| format!("{}: {err}", path.display()))
    }
}

fn default(class: &str, key: &str) -> Option<wavey_dom::Variant> {
    ReflectionDatabase::shared()
        .stored_default(class, key)
        .cloned()
}

/// Writes `bytes` beside `path` first and renames it over, so a failed
/// write never leaves half a file.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path
        .file_name()
        .ok_or_else(|| format!("{}: not a file path", path.display()))?;
    let temp = path.with_file_name(format!(
        "{}.tmp-{}",
        name.to_string_lossy(),
        std::process::id()
    ));
    std::fs::write(&temp, bytes).map_err(|err| format!("{}: {err}", temp.display()))?;
    std::fs::rename(&temp, path).map_err(|err| {
        let _ = std::fs::remove_file(&temp);
        format!("{}: {err}", path.display())
    })
}

fn is_roblox_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["rbxl", "rbxlx", "rbxm", "rbxmx"]
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

/// Converts `input` to a `.wavey` scene at `output` (default: beside it,
/// same name). Refuses to overwrite a file unless `force`.
pub fn convert(input: &Path, output: Option<&Path>, force: bool) -> Result<Converted, String> {
    if !is_roblox_file(input) {
        return Err(format!(
            "{}: not a Roblox place or model (.rbxl, .rbxlx, .rbxm, .rbxmx)",
            input.display()
        ));
    }
    let output = output.map_or_else(|| input.with_extension(wavey::EXTENSION), Path::to_path_buf);
    if output.exists() && !force {
        return Err(format!(
            "{} exists; pass --force to replace it",
            output.display()
        ));
    }
    let dom = read(input)?;
    let counted = scheme::respell_dom(&mut dom.clone(), Spelling::Wavey, true);
    let bytes = wavey::serialize(&dom, default).map_err(|err| err.to_string())?;
    write_atomic(&output, &bytes)?;
    Ok(Converted {
        output,
        instances: dom.all_refs().count(),
        values: counted.values,
        scripts: counted.scripts,
    })
}

/// Writes a scene (`.wavey`, or any file [`read`] takes) as a Roblox file
/// at `output`, binary or XML by its extension, in Roblox's spelling.
pub fn export(input: &Path, output: &Path, force: bool) -> Result<Converted, String> {
    if !is_roblox_file(output) {
        return Err(format!(
            "{}: export writes .rbxl, .rbxlx, .rbxm or .rbxmx",
            output.display()
        ));
    }
    if output.exists() && !force {
        return Err(format!(
            "{} exists; pass --force to replace it",
            output.display()
        ));
    }
    let dom = read(input)?;
    let counted = scheme::respell_dom(&mut dom.clone(), Spelling::Roblox, true);
    let xml = output
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rbxlx") || ext.eq_ignore_ascii_case("rbxmx"));
    let bytes = if xml {
        let copy = wavey::for_roblox(&dom);
        wavey_xml::serialize(copy.as_ref().unwrap_or(&dom))
            .map(String::into_bytes)
            .map_err(|err| err.to_string())?
    } else {
        wavey::serialize_for_roblox(&dom, default).map_err(|err| err.to_string())?
    };
    write_atomic(output, &bytes)?;
    Ok(Converted {
        output: output.to_path_buf(),
        instances: dom.all_refs().count(),
        values: counted.values,
        scripts: counted.scripts,
    })
}
