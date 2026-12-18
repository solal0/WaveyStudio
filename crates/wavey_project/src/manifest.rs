//! `wavey.project.json` (spec §5.4): human-readable, stable key order,
//! 2-space indent, unknown keys kept on save.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{disk, names, Error};

pub const FORMAT: &str = "wavey.project";
/// The newest manifest this build reads and writes.
pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    /// UUIDv4, made once at creation; kept by Save As.
    pub project_id: String,
    pub name: String,
    /// Reverse-DNS; names the save directory, so it must not change once
    /// shipped.
    pub game_id: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub engine: Engine,
    pub entry_scene: String,
    #[serde(default)]
    pub scenes: Vec<String>,
    #[serde(default = "default_roots")]
    pub asset_roots: Vec<String>,
    #[serde(default)]
    pub script_sync: ScriptSync,
    #[serde(default)]
    pub identity: Identity,
    #[serde(default = "default_capabilities")]
    pub capabilities: Value,
    #[serde(default = "default_import_defaults")]
    pub import_defaults: Value,
    #[serde(default)]
    pub roblox_assets: RobloxAssets,
    #[serde(default = "empty_object")]
    pub builds: Value,
    /// Earlier `gameId`s, so a build can carry players' saves over.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub previous_game_ids: Vec<String>,
    /// Keys this build does not know, written back as they were.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Engine {
    pub min_studio: String,
    pub runtime_api_level: u32,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Engine {
    fn default() -> Self {
        Engine {
            min_studio: "0.1.0".into(),
            runtime_api_level: 1,
            extra: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptSync {
    pub enabled: bool,
    pub directory: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ScriptSync {
    fn default() -> Self {
        ScriptSync {
            enabled: false,
            directory: "src".into(),
            extra: Map::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Identity {
    pub title: String,
    pub publisher: String,
    pub description: String,
    pub icon: String,
    pub license: String,
    pub website: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobloxAssets {
    /// `error` or `warn-omit` (spec §10.4).
    pub policy: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for RobloxAssets {
    fn default() -> Self {
        RobloxAssets {
            policy: "error".into(),
            extra: Map::new(),
        }
    }
}

fn default_version() -> String {
    "0.1.0".into()
}

fn default_roots() -> Vec<String> {
    vec!["assets".into(), "data".into()]
}

fn empty_object() -> Value {
    Value::Object(Map::new())
}

fn default_capabilities() -> Value {
    serde_json::json!({
        "network": { "http": [], "multiplayer": false },
        "fs": { "userPickedFiles": false }
    })
}

fn default_import_defaults() -> Value {
    serde_json::json!({ "texture": {}, "mesh": {}, "audio": {} })
}

impl Manifest {
    /// A new project's manifest: `scene` is its entry scene's path.
    pub fn new(name: &str, scene: &str) -> Manifest {
        let slug = names::slug(name);
        Manifest {
            format: FORMAT.into(),
            format_version: FORMAT_VERSION,
            project_id: crate::new_guid(),
            name: name.into(),
            game_id: format!("local.{}", if slug.is_empty() { "game" } else { &slug }),
            version: default_version(),
            engine: Engine::default(),
            entry_scene: scene.into(),
            scenes: vec![scene.into()],
            asset_roots: default_roots(),
            script_sync: ScriptSync::default(),
            identity: Identity {
                title: name.into(),
                ..Identity::default()
            },
            capabilities: default_capabilities(),
            import_defaults: default_import_defaults(),
            roblox_assets: RobloxAssets::default(),
            builds: empty_object(),
            previous_game_ids: Vec::new(),
            extra: Map::new(),
        }
    }

    /// Reads and checks `path`. A newer format is [`Error::NewerFormat`];
    /// the caller may still open it read-only with [`Manifest::parse_any`].
    /// Game Settings › Build › Hide Roblox's default interface: no core GUI,
    /// chat, loading screen or escape menu in the game.
    pub fn hides_roblox_ui(&self) -> bool {
        self.capabilities["ui"]["hideRobloxDefaults"].as_bool() == Some(true)
    }

    /// Game Settings › Build › Hide Roblox assets: the project shows and
    /// ships none of Roblox's files.
    pub fn hides_roblox_assets(&self) -> bool {
        self.capabilities["roblox"]["hideAssets"].as_bool() == Some(true)
    }

    /// Game Settings › Roblox content: the owner accepted Roblox's terms
    /// for builds that include Roblox files.
    pub fn accepts_roblox_terms(&self) -> bool {
        self.capabilities["roblox"]["termsAccepted"].as_bool() == Some(true)
    }

    pub fn load(path: &Path) -> Result<Manifest, Error> {
        let manifest = Manifest::parse_any(path)?;
        if manifest.format_version > FORMAT_VERSION {
            return Err(Error::NewerFormat {
                path: path.into(),
                found: manifest.format_version,
                supported: FORMAT_VERSION,
            });
        }
        Ok(manifest)
    }

    /// Reads `path` whatever its version, checking only that it is a
    /// manifest with sound paths.
    pub fn parse_any(path: &Path) -> Result<Manifest, Error> {
        let text = std::fs::read_to_string(path).map_err(Error::io(path))?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let manifest: Manifest = serde_json::from_str(text).map_err(|err| Error::Json {
            path: path.into(),
            message: err.to_string(),
        })?;
        if manifest.format != FORMAT {
            return Err(Error::WrongFormat {
                path: path.into(),
                found: manifest.format,
                expected: FORMAT,
            });
        }
        manifest.check_paths()?;
        Ok(manifest)
    }

    /// Every path a manifest names must stay inside the project.
    pub fn check_paths(&self) -> Result<(), Error> {
        let paths = std::iter::once(&self.entry_scene)
            .chain(&self.scenes)
            .chain(&self.asset_roots)
            .chain(std::iter::once(&self.script_sync.directory));
        for path in paths {
            names::relative(path)?;
        }
        if !self.identity.icon.is_empty() {
            names::relative(&self.identity.icon)?;
        }
        Ok(())
    }

    /// The manifest as written: 2-space JSON, UTF-8, no BOM, a final newline.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("a manifest always serializes");
        text.push('\n');
        text
    }

    pub fn save(&self, path: &Path) -> Result<(), Error> {
        disk::write_atomic(path, self.to_json().as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_manifest_round_trips() {
        let manifest = Manifest::new("My Game", "scenes/Main.wavey");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wavey.project.json");
        manifest.save(&path).unwrap();
        assert_eq!(Manifest::load(&path).unwrap(), manifest);
        assert_eq!(manifest.game_id, "local.my-game");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\n  \"format\": \"wavey.project\",\n  \"formatVersion\": 1,"));
        assert!(text.ends_with("}\n"));
    }

    #[test]
    fn unknown_keys_survive_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wavey.project.json");
        let mut value = serde_json::to_value(Manifest::new("A", "scenes/Main.wavey")).unwrap();
        let object = value.as_object_mut().unwrap();
        object.insert("futureThing".into(), serde_json::json!({ "x": [1, 2] }));
        object["identity"]
            .as_object_mut()
            .unwrap()
            .insert("banner".into(), "assets/b.png".into());
        std::fs::write(&path, serde_json::to_string_pretty(&value).unwrap()).unwrap();

        let manifest = Manifest::load(&path).unwrap();
        manifest.save(&path).unwrap();
        let back: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back["futureThing"], serde_json::json!({ "x": [1, 2] }));
        assert_eq!(back["identity"]["banner"], "assets/b.png");
    }

    #[test]
    fn newer_format_is_refused_and_bad_paths_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wavey.project.json");
        let mut manifest = Manifest::new("A", "scenes/Main.wavey");
        manifest.format_version = FORMAT_VERSION + 1;
        manifest.save(&path).unwrap();
        assert!(matches!(
            Manifest::load(&path),
            Err(Error::NewerFormat { .. })
        ));
        assert!(Manifest::parse_any(&path).is_ok());

        let mut manifest = Manifest::new("A", "scenes/Main.wavey");
        manifest.asset_roots.push("../outside".into());
        manifest.save(&path).unwrap();
        assert!(matches!(Manifest::load(&path), Err(Error::BadPath(_))));

        let mut manifest = Manifest::new("A", "C:/abs/Main.wavey");
        manifest.scenes.clear();
        manifest.save(&path).unwrap();
        assert!(matches!(Manifest::load(&path), Err(Error::BadPath(_))));
    }
}
