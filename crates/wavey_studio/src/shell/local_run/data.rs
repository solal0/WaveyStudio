//! A place's Local Run data: its DataStores and what its test players
//! bought, kept between runs in `<config>/local-run/<place>/`, and how the
//! next run treats them (Test › Data), and the place files a teleport may
//! reload into.
//!
//! A run's DataStores always stay on this machine: Wavey never reaches a
//! Roblox experience's real ones.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Test › Data, per place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DataMode {
    /// DataStores are kept from one run to the next. Settings written
    /// when Live (the experience's real DataStores) existed read as this.
    #[default]
    #[serde(alias = "live")]
    Kept,
    /// Every run starts with empty DataStores, forgotten when it stops.
    Fresh,
    /// "Enable Studio Access to API Services" off: DataStore calls fail as
    /// Studio's do.
    Off,
}

impl DataMode {
    /// Test › Data's menu, in order.
    pub(crate) const ALL: [DataMode; 3] = [DataMode::Kept, DataMode::Fresh, DataMode::Off];

    /// What the mode means, as its menu row's tooltip.
    pub(crate) fn hint(self) -> &'static str {
        match self {
            DataMode::Kept => t!("localrun2-data-kept-hint"),
            DataMode::Fresh => t!("localrun2-data-fresh-hint"),
            DataMode::Off => t!("localrun2-data-off-hint"),
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            DataMode::Kept => t!("localrun2-data-kept"),
            DataMode::Fresh => t!("localrun2-data-fresh"),
            DataMode::Off => t!("localrun2-data-off"),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    #[serde(default)]
    data: DataMode,
    /// Place files a teleport to their place id reloads into, besides the
    /// place itself (TeleportService in Local Run). Edited in the place's
    /// `settings.json`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    teleport_places: BTreeMap<i64, PathBuf>,
}

fn settings(path: &Path) -> Settings {
    folder(path)
        .and_then(|dir| std::fs::read(dir.join("settings.json")).ok())
        .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
        .unwrap_or_default()
}

/// The place file a teleport to `place` reloads into, if one's mapped.
pub(crate) fn teleport_place(path: &Path, place: i64) -> Option<PathBuf> {
    settings(path).teleport_places.get(&place).cloned()
}

/// The place's name in Local Run's stores: a hash of where the file is.
pub(crate) fn key(path: &Path) -> String {
    let full = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let digest = Sha256::digest(full.to_string_lossy().as_bytes());
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("file-{hex}")
}

/// The place's folder (see [`key`]).
pub(crate) fn folder(path: &Path) -> Option<PathBuf> {
    Some(
        crate::settings::default_config_dir()?
            .join("local-run")
            .join(key(path)),
    )
}

pub(crate) fn mode(path: &Path) -> DataMode {
    settings(path).data
}

pub(crate) fn set_mode(path: &Path, data: DataMode) {
    save(
        path,
        Settings {
            data,
            ..settings(path)
        },
    );
}

fn save(path: &Path, settings: Settings) {
    let Some(dir) = folder(path) else { return };
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_vec_pretty(&settings) {
        let _ = std::fs::write(dir.join("settings.json"), text);
    }
}

/// What the run's scripts get for `path` in `mode`.
pub(crate) fn services(path: &Path, mode: DataMode) -> wavey_lua::server::Services {
    let dir = folder(path);
    wavey_lua::server::Services {
        universe: dir.as_ref().map(|d| d.to_string_lossy().into_owned()),
        secrets: dir
            .as_ref()
            .map(|d| secrets(&d.join("secrets.json")))
            .unwrap_or_default(),
        // wavey: Wavey.Save's slots follow Test › Data too.
        saves: dir.as_ref().map(|d| run_saves(d, mode)),
        data_file: match mode {
            DataMode::Fresh => None,
            _ => dir.map(|d| d.join("datastores.json")),
        },
        api_access: mode != DataMode::Off,
        cache_dir: wavey_assets::cache_root().map(|root| root.join("local-run")),
        teleport_places: settings(path).teleport_places.into_keys().collect(),
        web_lookups: true,
        asset_owners: Some(super::owners::shared()),
        ..Default::default()
    }
}

/// wavey: where a run's `Wavey.Save` slots go: `saves/`, or for Fresh a
/// `fresh-saves/` emptied as the run starts, so saving works but nothing
/// carries over.
fn run_saves(dir: &Path, mode: DataMode) -> PathBuf {
    if mode == DataMode::Fresh {
        let fresh = dir.join("fresh-saves");
        let _ = std::fs::remove_dir_all(&fresh);
        return fresh;
    }
    dir.join("saves")
}

/// Studio's local secrets for `HttpService:GetSecret`, in the format
/// Studio's Game Settings take them: `{"name": ["value", "domain"]}`.
fn secrets(file: &Path) -> std::collections::HashMap<String, (String, String)> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// The one line Output shows about where the run's DataStores are.
pub(crate) fn data_line(mode: DataMode) -> String {
    let why = match mode {
        DataMode::Off => t!("localrun2-why-api-off"),
        DataMode::Kept | DataMode::Fresh => mode.label(),
    };
    t!("localrun2-stores-local", why = why)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_is_on_the_menu_and_off_turns_api_access_off() {
        assert_eq!(DataMode::ALL.len(), 3);
        assert_eq!(DataMode::ALL[0], DataMode::default());
        let path = Path::new("/nowhere/place.rbxl");
        assert!(!services(path, DataMode::Off).api_access);
        assert!(services(path, DataMode::Fresh).data_file.is_none());
        assert_eq!(data_line(DataMode::Kept), "DataStores: local (Data: Kept)");
    }

    #[test]
    fn an_old_live_setting_reads_as_kept() {
        let old: Settings =
            serde_json::from_str(r#"{"data": "live", "live_confirmed": true}"#).unwrap();
        assert_eq!(old.data, DataMode::Kept);
        let old: Settings = serde_json::from_str(r#"{"data": "kept"}"#).unwrap();
        assert_eq!(old.data, DataMode::Kept);
    }

    #[test]
    fn local_secrets_read_studio_s_format() {
        let dir = std::env::temp_dir().join(format!("rbxnative-secrets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("secrets.json");
        std::fs::write(&file, r#"{"key": ["abc", "*.example.com"]}"#).unwrap();
        let found = secrets(&file);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found["key"], ("abc".into(), "*.example.com".into()));
        assert!(secrets(Path::new("/nowhere/secrets.json")).is_empty());
    }
}
