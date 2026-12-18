//! `.wavemeta` sidecars (spec §7.3): the authoritative record of an asset,
//! committed beside its file. JSON, stable key order, no mtime.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::detect::Detection;
use crate::{disk, names, Error, Kind};

pub const FORMAT: &str = "wavey.assetmeta";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetMeta {
    pub format: String,
    pub format_version: u32,
    pub guid: String,
    /// Only when the file was renamed to be legal (§6.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_name: Option<String>,
    /// What the file is to a game, from its importer.
    #[serde(with = "kind_name")]
    pub kind: Kind,
    pub detected: Detected,
    pub source: Source,
    pub importer: ImporterRef,
    #[serde(default = "empty_object")]
    pub settings: Value,
    /// What the importer found (size of an image, length of a sound, a
    /// font's family).
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub info: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sub_assets: Vec<SubAsset>,
    #[serde(default)]
    pub include: Include,
    #[serde(default)]
    pub expose_source: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub status: Status,
    /// Why the last import failed, or what it warned about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Detected {
    /// `image.png`, `audio.wav`, `model.gltf`, `data`, …
    pub kind: String,
    pub mime: String,
    pub method: String,
    pub confidence: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImporterRef {
    pub id: String,
    pub version: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubAsset {
    pub key: String,
    pub guid: String,
    #[serde(with = "kind_name", default = "data_kind")]
    pub kind: Kind,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
}

fn data_kind() -> Kind {
    Kind::Data
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Include {
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Ok,
    /// The source changed (or its importer did) since the last import.
    Stale,
    /// Copied in; the typed import has not run (or was cancelled).
    PendingImport,
    /// Kept as raw data; see `messages`.
    ImportFailed,
    /// The sidecar's file is gone. Never deleted without asking.
    Missing,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Stale => "stale",
            Status::PendingImport => "pending_import",
            Status::ImportFailed => "import_failed",
            Status::Missing => "missing",
        }
    }
}

mod kind_name {
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::Kind;

    pub fn serialize<S: Serializer>(kind: &Kind, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(kind.name())
    }

    /// A kind this build doesn't know reads as `Data`: the file stays
    /// readable rather than the sidecar unreadable.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Kind, D::Error> {
        let name = String::deserialize(d)?;
        Ok(Kind::from_name(&name).unwrap_or(Kind::Data))
    }
}

fn empty_object() -> Value {
    Value::Object(Map::new())
}

const ROBLOX_TAG: &str = "roblox:";

impl AssetMeta {
    /// wavey: the Roblox file this one was copied from (`rbxassetid://…`
    /// or `rbxasset://…`), kept as a `roblox:` tag.
    pub fn roblox_origin(&self) -> Option<&str> {
        self.tags.iter().find_map(|tag| tag.strip_prefix(ROBLOX_TAG))
    }

    /// A file just copied in: raw until its importer runs.
    pub fn new(detection: &Detection, sha256: String, size: u64) -> AssetMeta {
        AssetMeta {
            format: FORMAT.into(),
            format_version: FORMAT_VERSION,
            guid: crate::new_guid(),
            original_name: None,
            kind: Kind::Data,
            detected: detection.record(),
            source: Source { sha256, size },
            importer: ImporterRef {
                id: crate::importer::RAW.into(),
                version: 1,
            },
            settings: empty_object(),
            info: Map::new(),
            sub_assets: Vec::new(),
            include: Include::Auto,
            expose_source: false,
            tags: Vec::new(),
            status: Status::PendingImport,
            messages: Vec::new(),
            extra: Map::new(),
        }
    }

    /// Whether `Wavey.Data` may read the file (spec §11.7).
    pub fn readable(&self) -> bool {
        self.kind.is_data()
            || self.kind == Kind::Script
            || self.expose_source
            || self.include == Include::Always
    }

    pub fn load(path: &Path) -> Result<AssetMeta, Error> {
        let text = std::fs::read_to_string(path).map_err(Error::io(path))?;
        let meta: AssetMeta =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|err| {
                Error::Json {
                    path: path.into(),
                    message: err.to_string(),
                }
            })?;
        if meta.format != FORMAT {
            return Err(Error::WrongFormat {
                path: path.into(),
                found: meta.format,
                expected: FORMAT,
            });
        }
        if uuid::Uuid::parse_str(&meta.guid).is_err() {
            return Err(Error::Json {
                path: path.into(),
                message: format!("guid {:?} is not a UUID", meta.guid),
            });
        }
        Ok(AssetMeta {
            guid: meta.guid.to_ascii_lowercase(),
            ..meta
        })
    }

    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("a sidecar always serializes");
        text.push('\n');
        text
    }

    pub fn save(&self, path: &Path) -> Result<(), Error> {
        disk::write_atomic(path, self.to_json().as_bytes())
    }
}

/// `file`'s sidecar: `ship.glb` → `ship.glb.wavemeta`.
pub fn sidecar(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(names::SIDECAR);
    PathBuf::from(name)
}

/// The file a sidecar belongs to, or `None` for a path that isn't one.
pub fn file_of(sidecar: &Path) -> Option<PathBuf> {
    let text = sidecar.to_str()?;
    text.strip_suffix(names::SIDECAR).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect;

    #[test]
    fn sidecar_round_trips_and_keeps_unknown_keys() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.bin");
        let detection = detect::detect("a.bin", &[0, 1, 2, 255]);
        let mut meta = AssetMeta::new(&detection, "ab".into(), 4);
        meta.extra.insert("later".into(), Value::Bool(true));
        meta.save(&sidecar(&file)).unwrap();
        let back = AssetMeta::load(&sidecar(&file)).unwrap();
        assert_eq!(back, meta);
        assert_eq!(file_of(&sidecar(&file)).unwrap(), file);
        assert!(back.readable());
        let text = std::fs::read_to_string(sidecar(&file)).unwrap();
        assert!(!text.contains("mtime"));
        assert!(text.contains("\"status\": \"pending_import\""));
    }

    #[test]
    fn unknown_kind_reads_as_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.wavemeta");
        let detection = detect::detect("x", b"hello");
        let meta = AssetMeta::new(&detection, "00".into(), 5);
        let text = meta
            .to_json()
            .replace("\"kind\": \"Data\"", "\"kind\": \"Hologram\"");
        std::fs::write(&path, text).unwrap();
        assert_eq!(AssetMeta::load(&path).unwrap().kind, Kind::Data);
    }
}
