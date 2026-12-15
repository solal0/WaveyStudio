//! `wavey pack list|info|verify` (spec §8.8).

use std::path::Path;

use wavey_pack::PackReader;

pub fn run(action: &str, file: &Path) -> Result<Vec<String>, String> {
    let pack = PackReader::open(file).map_err(|err| format!("{}: {err}", file.display()))?;
    let manifest = pack.manifest();
    match action {
        "list" => {
            let mut lines: Vec<String> = manifest
                .scenes
                .iter()
                .map(|s| format!("scene  {}  {}", s.path, s.payload))
                .collect();
            lines.extend(manifest.assets.iter().map(|a| {
                format!(
                    "{:<7}{}  wavey://{}  {} bytes{}",
                    a.kind.to_ascii_lowercase(),
                    a.path,
                    a.guid,
                    a.size,
                    match a.sub_assets.len() {
                        0 => String::new(),
                        n => format!(", {n} generated"),
                    }
                )
            }));
            lines.extend(
                manifest
                    .roblox
                    .ids
                    .iter()
                    .map(|(id, p)| format!("roblox rbxassetid://{id}  {p}")),
            );
            lines.extend(
                manifest
                    .roblox
                    .native
                    .iter()
                    .map(|(path, p)| format!("roblox rbxasset://{path}  {p}")),
            );
            Ok(lines)
        }
        "info" => Ok(vec![
            serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())?
        ]),
        "verify" => {
            pack.verify_all()
                .map_err(|err| format!("{}: {err}", file.display()))?;
            Ok(vec![format!(
                "{}: {} files, all sound",
                file.display(),
                manifest.content.len()
            )])
        }
        other => Err(format!("wavey pack {other}: use list, info or verify")),
    }
}
