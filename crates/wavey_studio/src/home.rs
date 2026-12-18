//! What the launcher needs underneath its windows: which window a launch
//! starts at, the Recent list and the New templates.
//!
//! The order is fixed: Home, then a place picked or created there opens in
//! the editor. A place path on the command line skips Home.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::settings::{default_config_dir, write_atomic, SettingsError};

/// Which window a launch opens first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Route {
    Home,
    Editor(PathBuf),
}

pub(crate) fn route(path: Option<PathBuf>) -> Route {
    match path {
        Some(path) => Route::Editor(path),
        None => Route::Home,
    }
}

/// How many places Recent keeps.
const RECENT_LIMIT: usize = 20;

/// One Recent entry. Older files also hold the Roblox place a file was
/// opened from; Wavey links no Roblox place, so those are read and dropped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RecentPlace {
    pub(crate) path: PathBuf,
    /// When it was last opened, in Unix seconds; set by [`remember`].
    #[serde(default)]
    pub(crate) opened: Option<i64>,
}

/// Recent places, most recent first, dropping files that no longer exist.
pub(crate) fn recent() -> Vec<RecentPlace> {
    let Some(path) = recent_path() else {
        return Vec::new();
    };
    read_recent(&path)
}

/// Moves `place` to the top of Recent.
pub(crate) fn remember(place: RecentPlace) -> Result<(), SettingsError> {
    let path = recent_path().ok_or(SettingsError::NoConfigDir)?;
    let list = with_remembered(read_recent(&path), place);
    let bytes = serde_json::to_vec_pretty(&list).expect("RecentPlace serializes");
    write_atomic(&path, &bytes)
}

/// Drops `path` from Recent.
pub(crate) fn forget(path: &Path) -> Result<(), SettingsError> {
    let file = recent_path().ok_or(SettingsError::NoConfigDir)?;
    let list = without(read_recent(&file), path);
    let bytes = serde_json::to_vec_pretty(&list).expect("RecentPlace serializes");
    write_atomic(&file, &bytes)
}

fn without(mut list: Vec<RecentPlace>, path: &Path) -> Vec<RecentPlace> {
    list.retain(|place| place.path != path);
    list
}

fn recent_path() -> Option<PathBuf> {
    default_config_dir().map(|dir| dir.join("recent.json"))
}

/// Older Windows builds recorded paths with the `\\?\` prefix; read them
/// back without it so the same file isn't listed twice.
fn read_recent(path: &Path) -> Vec<RecentPlace> {
    let mut list: Vec<RecentPlace> = Vec::new();
    let read = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<RecentPlace>>(&bytes).ok())
        .unwrap_or_default();
    for mut place in read {
        place.path = dunce::simplified(&place.path).to_path_buf();
        if place.path.exists() && !list.iter().any(|p| p.path == place.path) {
            list.push(place);
        }
    }
    list
}

fn with_remembered(mut list: Vec<RecentPlace>, mut place: RecentPlace) -> Vec<RecentPlace> {
    place.opened = place
        .opened
        .or_else(|| Some(chrono::Utc::now().timestamp()));
    if let Some(index) = list.iter().position(|p| p.path == place.path) {
        list.remove(index);
    }
    list.insert(0, place);
    list.truncate(RECENT_LIMIT);
    list
}

mod template;
pub(crate) mod untitled;
pub(crate) use template::Template;

/// Where a new place from `template` opens from, untitled until its first
/// save (see [`untitled`]).
pub(crate) fn new_place_path(template: Template) -> PathBuf {
    untitled::new_path(template.file_stem(), crate::wavey::scene_extension()) // wavey
}

/// Where a new place goes on its first save: the config directory, not the
/// cache, this is the user's work.
pub(crate) fn places_dir() -> Option<PathBuf> {
    default_config_dir().map(|dir| dir.join("places"))
}

/// wavey: where Wavey projects go without asking: `Documents\Wavey\Projects`,
/// else the config directory's `projects`.
pub(crate) fn projects_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(|home| PathBuf::from(home).join("Documents"))
        .filter(|docs| docs.is_dir())
        .map(|docs| docs.join("Wavey").join("Projects"))
        .or_else(|| default_config_dir().map(|dir| dir.join("projects")))
        .unwrap_or_else(|| PathBuf::from("Wavey Projects"))
}

/// A project folder named `name` in `root`, or `<name> 2`, `<name> 3`… when
/// that one is taken by something non-empty.
pub(crate) fn project_dir_in(root: &std::path::Path, name: &str) -> PathBuf {
    let usable = |dir: &std::path::Path| {
        !dir.exists() || std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
    };
    let mut dir = root.join(name);
    let mut n = 2;
    while !usable(&dir) {
        dir = root.join(format!("{name} {n}"));
        n += 1;
    }
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(path: &str) -> RecentPlace {
        RecentPlace {
            path: PathBuf::from(path),
            opened: Some(1),
        }
    }

    #[test]
    fn a_launch_routes_home_then_editor() {
        assert_eq!(route(None), Route::Home);
        let path = PathBuf::from("a.rbxl");
        assert_eq!(route(Some(path.clone())), Route::Editor(path));
    }

    #[test]
    fn remembering_moves_to_the_top_and_caps_the_list() {
        let list = vec![place("a"), place("b")];
        let list = with_remembered(list, place("b"));
        assert_eq!(list, vec![place("b"), place("a")]);

        let full: Vec<_> = (0..RECENT_LIMIT).map(|i| place(&i.to_string())).collect();
        let list = with_remembered(full, place("new"));
        assert_eq!(list.len(), RECENT_LIMIT);
        assert_eq!(list[0].path, PathBuf::from("new"));
    }

    #[test]
    fn forgetting_drops_only_that_place() {
        let list = vec![place("a"), place("b")];
        assert_eq!(without(list, Path::new("a")), vec![place("b")]);
    }

    #[test]
    fn an_old_entry_with_a_roblox_link_still_reads() {
        let old = r#"[{"path":"a.rbxl","universe_id":1,"place_id":2,"name":"Pebbles","opened":5}]"#;
        let list: Vec<RecentPlace> = serde_json::from_str(old).unwrap();
        assert_eq!(list[0].path, PathBuf::from("a.rbxl"));
        assert_eq!(list[0].opened, Some(5));
    }
}
