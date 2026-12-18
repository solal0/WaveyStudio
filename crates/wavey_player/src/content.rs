//! Where the game is (spec §9.3): a Game Build's pack beside the program,
//! else what the command line names (a pack, a scene or a project folder),
//! else a loose `data/game.wavey` beside the program.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use wavey_dom::WeakDom;

/// The pack a Game Build ships, relative to the program's folder.
pub const PACK: &str = "data/game.wavepack";
/// A loose scene beside the program (development layouts).
pub const ADJACENT: &str = "data/game.wavey";

/// What to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Located {
    Pack(PathBuf),
    Scene(PathBuf),
}

/// The game to run. A Game Build plays its own pack and nothing else, so
/// a shipped game can't be pointed at other content (spec §9.3: release
/// builds ignore a named pack); the bare Player runs what it is named.
pub fn locate(named: Option<&Path>) -> Result<Located, String> {
    let beside = program_dir()?;
    let pack = beside.join(PACK);
    if pack.is_file() {
        if let Some(named) = named {
            eprintln!(
                "waveyplayer: this game plays its own pack; {} is ignored",
                named.display()
            );
        }
        return Ok(Located::Pack(pack));
    }
    if let Some(path) = named {
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wavepack"))
        {
            return if path.is_file() {
                Ok(Located::Pack(path.to_path_buf()))
            } else {
                Err(format!("no pack at {}", path.display()))
            };
        }
        return scene(path).map(Located::Scene);
    }
    let scene = beside.join(ADJACENT);
    if scene.is_file() {
        Ok(Located::Scene(scene))
    } else {
        Err(format!(
            "no game found: expected {} (or name one: waveyplayer game.wavey)",
            pack.display()
        ))
    }
}

/// The program's own folder, symlinks resolved.
fn program_dir() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map_err(|err| format!("cannot find the program's folder: {err}"))?;
    exe.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "the program has no folder".into())
}

/// A named scene, or a project folder's (or manifest's) entry scene.
fn scene(path: &Path) -> Result<PathBuf, String> {
    if path.is_dir()
        || path
            .file_name()
            .is_some_and(|n| n == wavey_project::MANIFEST)
    {
        let root = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let manifest =
            wavey_project::manifest::Manifest::parse_any(&root.join(wavey_project::MANIFEST))
                .map_err(|err| err.to_string())?;
        let scene = root.join(&manifest.entry_scene);
        return if scene.is_file() {
            Ok(scene)
        } else {
            Err(format!(
                "the project's entry scene {} is missing",
                scene.display()
            ))
        };
    }
    if path.is_file() {
        Ok(path.to_path_buf())
    } else {
        Err(format!("no scene at {}", path.display()))
    }
}

/// Opens a pack (spec §8.6): layout, manifest hash and API level checked
/// now, each payload's hash on its first read.
pub fn open_pack(path: &Path) -> Result<Arc<wavey_pack::PackReader>, String> {
    wavey_pack::PackReader::open(path)
        .map(Arc::new)
        .map_err(|err| format!("cannot open the game's pack {}: {err}", path.display()))
}

/// A pack's entry scene, and its content mounted for `wavey://` and the
/// Roblox content it carries, for as long as the [`Project`] lives.
pub fn pack_game(pack: Arc<wavey_pack::PackReader>) -> Result<(WeakDom, Project), String> {
    let manifest = pack.manifest();
    let bytes = pack
        .scene(&manifest.entry_scene)
        .map_err(|err| format!("the entry scene {}: {err}", manifest.entry_scene))?;
    let dom = wavey_sim::load::parse_place(&bytes)?;
    let game = &manifest.game;
    let name = if game.title.is_empty() {
        game.game_id.clone()
    } else {
        game.title.clone()
    };
    let content: Arc<dyn wavey_assets::project::Content> =
        Arc::new(wavey_pack::PackContent(pack.clone()));
    Ok((
        dom,
        Project {
            _mount: wavey_assets::project::mount(content.clone()),
            content,
            data_key: game.game_id.clone(),
            name,
            hide_roblox_ui: game.hide_roblox_ui,
        },
    ))
}

/// The project `scene` lies in, opened (and reconciled) as Studio opens
/// it, with its assets mounted for `wavey://`: a game run from its source
/// tree during development. Game Builds read a pack ([`pack_game`]).
pub fn project(scene: &Path) -> Result<Option<Project>, String> {
    let Some(root) = wavey_project::Project::find(scene) else {
        return Ok(None);
    };
    let (project, _) = wavey_project::Project::open(&root).map_err(|err| err.to_string())?;
    let mount = wavey_assets::project::mount(project.content());
    Ok(Some(Project {
        content: project.content(),
        _mount: mount,
        data_key: project.manifest().game_id.clone(),
        name: project.manifest().name.clone(),
        hide_roblox_ui: project.manifest().hides_roblox_ui(),
    }))
}

/// A project a game runs from.
pub struct Project {
    pub content: std::sync::Arc<dyn wavey_assets::project::Content>,
    pub name: String,
    /// What the game's per-user folders are named for: its `gameId`.
    pub data_key: String,
    /// No escape menu: Escape is the game's.
    pub hide_roblox_ui: bool,
    _mount: wavey_assets::project::Mount,
}

/// The per-user folder for this game's logs (spec §9.9):
/// `%LOCALAPPDATA%\<game>\logs` on Windows.
pub fn log_dir(game: &str) -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_STATE_HOME"))
        .map(PathBuf::from)?;
    Some(base.join(sanitize(game)).join("logs"))
}

/// The game's save folder (spec §9.9, §20.3): `%APPDATA%\<gameId>\saves`,
/// never beside the program. `Wavey.Save` slots live in `slots\`, the
/// DataStores in `datastores\`.
pub fn saves(game: &str) -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)?;
    Some(base.join(sanitize(game)).join("saves"))
}

/// `name` as a folder name: letters, digits, `-`, `_`, `.`; the rest `_`.
pub fn sanitize(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.trim_matches('.').is_empty() {
        "wavey-game".into()
    } else {
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_scene_must_exist() {
        assert!(locate(Some(Path::new("no/such/scene.wavey")))
            .unwrap_err()
            .contains("no scene"));
    }

    #[test]
    fn game_names_become_safe_folder_names() {
        assert_eq!(sanitize("My Game: 2!"), "My_Game__2_");
        assert_eq!(sanitize(".."), "wavey-game");
        assert_eq!(sanitize("obby"), "obby");
    }
}
