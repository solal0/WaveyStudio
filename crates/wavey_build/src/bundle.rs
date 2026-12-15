//! Stages 6 to 9 (spec §10.4): the folder a player gets, checked, tried
//! out in a sterile environment, then swapped in and zipped.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

/// Licences every Game Build carries in `licenses/` (spec §24.2).
const LICENSES: [(&str, &str); 4] = [
    (
        "LICENSE-Wavey-and-rbx-native.txt",
        include_str!("../../../LICENSE"),
    ),
    ("CREDITS.md", include_str!("../../../CREDITS.md")),
    (
        "OFL-Manrope.txt",
        include_str!("../../../assets/fonts/OFL-Manrope.txt"),
    ),
    (
        "OFL-JetBrainsMono.txt",
        include_str!("../../../assets/fonts/OFL-JetBrainsMono.txt"),
    ),
];

pub const TARGET: &str = "windows-x86_64";

/// `title` as a Windows program name: no characters Windows refuses, no
/// trailing dots or spaces, never a reserved device name.
pub fn exe_name(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']).to_owned();
    let stem = clean.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    match clean.as_str() {
        "" => "Game".into(),
        _ if reserved => format!("{clean}-game"),
        _ => clean,
    }
}

/// The program, licences, README and `build-info.json` around a pack
/// already written to `dir/data/game.wavepack`.
pub fn lay_out(
    dir: &Path,
    player: &Path,
    exe: &str,
    info: &Value,
    readme: &str,
) -> Result<PathBuf, String> {
    let io = |what: &Path, err: std::io::Error| format!("{}: {err}", what.display());
    let program = dir.join(format!("{exe}.exe"));
    std::fs::copy(player, &program).map_err(|err| io(&program, err))?;
    let licenses = dir.join("licenses");
    std::fs::create_dir_all(&licenses).map_err(|err| io(&licenses, err))?;
    for (name, text) in LICENSES {
        let path = licenses.join(name);
        std::fs::write(&path, text).map_err(|err| io(&path, err))?;
    }
    let path = dir.join("README.txt");
    std::fs::write(&path, readme).map_err(|err| io(&path, err))?;
    let path = dir.join("build-info.json");
    let text = serde_json::to_string_pretty(info).unwrap_or_default() + "\n";
    std::fs::write(&path, text).map_err(|err| io(&path, err))?;
    Ok(program)
}

/// What the smoke test saw.
pub struct Smoke {
    pub ok: bool,
    pub report: Value,
    pub stderr: String,
}

/// Stage 8 (spec §10.12): the built program, headless, with no network
/// and its per-user folders inside `sandbox`, for `frames` frames.
pub fn smoke_test(program: &Path, sandbox: &Path, frames: u64) -> Result<Smoke, String> {
    let local = sandbox.join("Local");
    let roaming = sandbox.join("Roaming");
    let temp = sandbox.join("Temp");
    for dir in [&local, &roaming, &temp] {
        std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    }
    let out = Command::new(program)
        .args(["--smoke-test", "--no-network", "--no-audio", "--frames"])
        .arg(frames.to_string())
        .env("LOCALAPPDATA", &local)
        .env("APPDATA", &roaming)
        .env("TEMP", &temp)
        .env("TMP", &temp)
        .env_remove("XDG_CACHE_HOME")
        .env_remove("XDG_STATE_HOME")
        .current_dir(sandbox)
        .output()
        .map_err(|err| format!("cannot start {}: {err}", program.display()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let report = stdout
        .lines()
        .rev()
        .find_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .unwrap_or(Value::Null);
    Ok(Smoke {
        ok: out.status.success() && report["ok"] == true,
        report,
        stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
    })
}

/// Stage 9: `staged` becomes `final_dir`; the build it replaces is kept as
/// `<final>.previous` for one generation. Nothing at `final_dir` changes
/// unless the new build is complete.
pub fn swap_in(staged: &Path, final_dir: &Path) -> Result<(), String> {
    let previous = PathBuf::from(format!("{}.previous", final_dir.display()));
    if let Some(parent) = final_dir.parent() {
        std::fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    }
    if final_dir.exists() {
        if previous.exists() {
            std::fs::remove_dir_all(&previous)
                .map_err(|err| format!("{}: {err}", previous.display()))?;
        }
        std::fs::rename(final_dir, &previous).map_err(|err| {
            format!(
                "cannot move the last build aside (is the game still running?): {}: {err}",
                final_dir.display()
            )
        })?;
    }
    std::fs::rename(staged, final_dir).map_err(|err| {
        // Put the last build back where it was.
        let _ = std::fs::rename(&previous, final_dir);
        format!("{}: {err}", final_dir.display())
    })
}

/// The folder as `<root>/…` inside a zip, entries sorted and dated
/// 1980-01-01, so the same folder gives the same archive.
pub fn zip_folder(dir: &Path, root: &str, out: &Path) -> Result<(), String> {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    let mut files = Vec::new();
    walk(dir, dir, &mut files).map_err(|err| format!("{}: {err}", dir.display()))?;
    files.sort();
    let tmp = out.with_extension("zip.tmp");
    let file = std::fs::File::create(&tmp).map_err(|err| format!("{}: {err}", tmp.display()))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644)
        .large_file(true);
    let fail = |err: &dyn std::fmt::Display| format!("{}: {err}", out.display());
    for rel in files {
        let bytes = std::fs::read(dir.join(&rel)).map_err(|err| fail(&err))?;
        zip.start_file(format!("{root}/{rel}"), options)
            .map_err(|err| fail(&err))?;
        zip.write_all(&bytes).map_err(|err| fail(&err))?;
    }
    zip.finish()
        .map_err(|err| fail(&err))?
        .flush()
        .map_err(|err| fail(&err))?;
    std::fs::rename(&tmp, out).map_err(|err| fail(&err))
}

fn walk(root: &Path, dir: &Path, into: &mut Vec<String>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            walk(root, &path, into)?;
        } else if let Ok(rel) = path.strip_prefix(root) {
            into.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// The README a Game Build carries.
pub fn readme(title: &str, version: &str, exe: &str, game_id: &str) -> String {
    format!(
        "{title} {version}\n\n\
         Run {exe}.exe. Nothing to install, and no account or internet needed.\n\n\
         Saves and settings: %APPDATA%\\{game_id}\n\
         Logs: %LOCALAPPDATA%\\{game_id}\\logs\n\n\
         Made with Wavey. Licences: licenses\\\n"
    )
}

/// `build-info.json` (spec §10.2).
pub fn build_info(manifest: &wavey_pack::Manifest, pack_sha256: &str) -> Value {
    json!({
        "gameId": manifest.game.game_id,
        "title": manifest.game.title,
        "version": manifest.game.version,
        "target": TARGET,
        "runtimeApiLevel": wavey_pack::RUNTIME_API_LEVEL,
        "packFormat": {"major": wavey_pack::FORMAT_MAJOR, "minor": wavey_pack::FORMAT_MINOR},
        "packs": [{"path": "data/game.wavepack", "sha256": pack_sha256}],
        "wavey": env!("CARGO_PKG_VERSION"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_become_windows_program_names() {
        assert_eq!(exe_name("My Game: Part 2?"), "My Game_ Part 2_");
        assert_eq!(exe_name("con"), "con-game");
        assert_eq!(exe_name("COM1.txt"), "COM1.txt-game");
        assert_eq!(exe_name(" ... "), "Game");
        assert_eq!(exe_name("Obby."), "Obby");
    }

    #[test]
    fn a_folder_zips_the_same_twice() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("game");
        std::fs::create_dir_all(game.join("data")).unwrap();
        std::fs::write(game.join("data/a.bin"), b"a").unwrap();
        std::fs::write(game.join("b.txt"), b"b").unwrap();
        let (one, two) = (dir.path().join("1.zip"), dir.path().join("2.zip"));
        zip_folder(&game, "Game", &one).unwrap();
        zip_folder(&game, "Game", &two).unwrap();
        assert_eq!(std::fs::read(&one).unwrap(), std::fs::read(&two).unwrap());
    }

    #[test]
    fn a_new_build_keeps_the_last_one_aside() {
        let dir = tempfile::tempdir().unwrap();
        let final_dir = dir.path().join("build/release");
        for n in ["1", "2", "3"] {
            let staged = dir.path().join(format!("staged{n}"));
            std::fs::create_dir_all(&staged).unwrap();
            std::fs::write(staged.join("n"), n).unwrap();
            swap_in(&staged, &final_dir).unwrap();
        }
        assert_eq!(std::fs::read_to_string(final_dir.join("n")).unwrap(), "3");
        let previous = dir.path().join("build/release.previous/n");
        assert_eq!(std::fs::read_to_string(previous).unwrap(), "2");
    }
}
