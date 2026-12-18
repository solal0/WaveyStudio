//! `wavepack/manifest.json` (spec §8.4), as v1 writes it. Field order is
//! fixed by these structs and every map is a `BTreeMap`, so the JSON is
//! the same for the same pack.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// `value` as JSON with every object's keys sorted, whatever order the
/// `serde_json` build keeps them in.
fn canonical(value: &serde_json::Value, out: &mut Vec<u8>) {
    use serde_json::Value;
    match value {
        Value::Object(object) => {
            let mut keys: Vec<&String> = object.keys().collect();
            keys.sort();
            out.push(b'{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                out.extend(serde_json::to_vec(key).expect("a string serializes"));
                out.push(b':');
                canonical(&object[key], out);
            }
            out.push(b'}');
        }
        Value::Array(items) => {
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                canonical(item, out);
            }
            out.push(b']');
        }
        other => out.extend(serde_json::to_vec(other).expect("a scalar serializes")),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format: String,
    pub format_version: Version,
    pub role: String,
    pub created_by: CreatedBy,
    pub game: Game,
    pub requires: Requires,
    /// The scene the game starts in (a `scenes` path).
    pub entry_scene: String,
    pub scenes: Vec<Scene>,
    pub assets: Vec<Asset>,
    /// Project path → GUID, for `Wavey.Assets`/`Wavey.Data` by path.
    pub paths: BTreeMap<String, String>,
    #[serde(default)]
    pub roblox: Roblox,
    /// Every payload: SHA-256 → how it's stored.
    pub content: BTreeMap<String, Payload>,
    #[serde(default)]
    pub notices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integrity: Option<Integrity>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedBy {
    pub tool: String,
    pub version: String,
    pub runtime_api_level: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub game_id: String,
    pub title: String,
    pub version: String,
    /// `wavey_project::Manifest::hides_roblox_ui`. Left out when false, so
    /// older packs read the same.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_roblox_ui: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Requires {
    pub runtime_api_level: u32,
    pub pack_format_major: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
    pub path: String,
    pub payload: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub guid: String,
    pub path: String,
    /// `wavey_assets::project::Kind::name`.
    pub kind: String,
    pub payload: String,
    pub size: u64,
    /// Whether `Wavey.Data` may read it.
    pub readable: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sub_assets: Vec<SubAsset>,
}

/// A payload an importer generated (`mesh:Hull`, `prefab`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubAsset {
    pub key: String,
    pub payload: String,
    pub size: u64,
}

/// Roblox content the game uses, kept so it plays offline (decision D-24).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roblox {
    /// Asset id (decimal) → payload.
    pub ids: BTreeMap<String, String>,
    /// `rbxasset://` path → payload.
    pub native: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    #[default]
    Store,
    Deflate,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Payload {
    pub size: u64,
    pub codec: Codec,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    pub algorithm: String,
    /// SHA-256 of the manifest's JSON written without `integrity`.
    pub manifest_hash: String,
}

impl Manifest {
    /// What `integrity.manifestHash` is: the SHA-256 of the manifest's
    /// JSON without `integrity`, keys sorted at every level, no spaces. A
    /// key a newer writer adds is covered too, though this reader drops it.
    pub(crate) fn hash_json(json: &serde_json::Value) -> String {
        let mut bare = json.clone();
        if let Some(object) = bare.as_object_mut() {
            object.remove("integrity");
        }
        let mut out = Vec::new();
        canonical(&bare, &mut out);
        crate::sha256(&out)
    }

    /// The asset with `guid`.
    pub fn asset(&self, guid: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.guid == guid)
    }

    /// Every payload the manifest names, with what names it.
    pub(crate) fn references(&self) -> impl Iterator<Item = (&str, &str)> {
        let scenes = self
            .scenes
            .iter()
            .map(|s| (s.payload.as_str(), s.path.as_str()));
        let assets = self.assets.iter().flat_map(|a| {
            std::iter::once((a.payload.as_str(), a.path.as_str())).chain(
                a.sub_assets
                    .iter()
                    .map(move |s| (s.payload.as_str(), a.path.as_str())),
            )
        });
        let ids = self
            .roblox
            .ids
            .iter()
            .map(|(id, p)| (p.as_str(), id.as_str()));
        let native = self
            .roblox
            .native
            .iter()
            .map(|(path, p)| (p.as_str(), path.as_str()));
        scenes.chain(assets).chain(ids).chain(native)
    }
}
