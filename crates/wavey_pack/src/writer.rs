//! Writes a pack (spec §8.3): the manifest first and stored, then every
//! payload once, sorted by name, each entry dated 1980-01-01 with no extra
//! fields or comments, so the same inputs give the same bytes.

use std::collections::BTreeMap;
use std::io::{Seek, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::manifest::{
    Asset, Codec, CreatedBy, Game, Integrity, Manifest, Payload, Requires, Roblox, Scene, Version,
};
use crate::{entry_name, sha256, Error, FORMAT_MAJOR, FORMAT_MINOR, MANIFEST, RUNTIME_API_LEVEL};

pub struct PackWriter {
    manifest: Manifest,
    payloads: BTreeMap<String, Vec<u8>>,
    licenses: BTreeMap<String, Vec<u8>>,
}

impl PackWriter {
    /// A game pack for `game`, starting in `entry_scene` (a scene path
    /// added with [`PackWriter::add_scene`]).
    pub fn new(game: Game, entry_scene: &str) -> PackWriter {
        PackWriter {
            manifest: Manifest {
                format: "wavepack".into(),
                format_version: Version {
                    major: FORMAT_MAJOR,
                    minor: FORMAT_MINOR,
                },
                role: "game".into(),
                created_by: CreatedBy {
                    tool: "wavey-build".into(),
                    version: env!("CARGO_PKG_VERSION").into(),
                    runtime_api_level: RUNTIME_API_LEVEL,
                },
                game,
                requires: Requires {
                    runtime_api_level: RUNTIME_API_LEVEL,
                    pack_format_major: FORMAT_MAJOR,
                },
                entry_scene: entry_scene.into(),
                roblox: Roblox::default(),
                ..Manifest::default()
            },
            payloads: BTreeMap::new(),
            licenses: BTreeMap::new(),
        }
    }

    /// Keeps `bytes` once, whoever else adds the same, and returns their
    /// SHA-256 (the payload's name).
    pub fn add_payload(&mut self, bytes: Vec<u8>) -> String {
        let hash = sha256(&bytes);
        self.manifest.content.insert(
            hash.clone(),
            Payload {
                size: bytes.len() as u64,
                codec: codec_for(&bytes),
            },
        );
        self.payloads.entry(hash.clone()).or_insert(bytes);
        hash
    }

    pub fn add_scene(&mut self, name: &str, path: &str, bytes: Vec<u8>) {
        let payload = self.add_payload(bytes);
        self.manifest.scenes.push(Scene {
            name: name.into(),
            path: path.into(),
            payload,
        });
    }

    /// A project asset; its `payload` and its sub-assets' are names
    /// [`PackWriter::add_payload`] returned.
    pub fn add_asset(&mut self, asset: Asset) {
        self.manifest
            .paths
            .insert(asset.path.clone(), asset.guid.clone());
        self.manifest.assets.push(asset);
    }

    pub fn add_roblox_id(&mut self, id: u64, bytes: Vec<u8>) {
        let payload = self.add_payload(bytes);
        self.manifest.roblox.ids.insert(id.to_string(), payload);
    }

    pub fn add_roblox_native(&mut self, path: &str, bytes: Vec<u8>) {
        let payload = self.add_payload(bytes);
        self.manifest
            .roblox
            .native
            .insert(crate::native_key(path), payload);
    }

    /// A notice that must travel with the content, as
    /// `wavepack/LICENSES/<name>`.
    pub fn add_notice(&mut self, name: &str, bytes: Vec<u8>) -> Result<(), Error> {
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
            || name.starts_with('.')
        {
            return Err(Error::Invalid(format!("notice name {name:?}")));
        }
        let entry = format!("{}{name}", crate::LICENSES);
        self.manifest.notices.push(entry.clone());
        self.licenses.insert(entry, bytes);
        Ok(())
    }

    /// Writes the pack to `out` and returns its manifest.
    pub fn write<W: Write + Seek>(mut self, out: W) -> Result<Manifest, Error> {
        if !self
            .manifest
            .scenes
            .iter()
            .any(|s| s.path == self.manifest.entry_scene)
        {
            return Err(Error::Invalid(format!(
                "the entry scene {} isn't in the pack",
                self.manifest.entry_scene
            )));
        }
        self.manifest.scenes.sort_by(|a, b| a.path.cmp(&b.path));
        self.manifest.assets.sort_by(|a, b| a.path.cmp(&b.path));
        self.manifest.notices.sort();
        let value = serde_json::to_value(&self.manifest).expect("a manifest always serializes");
        let hash = Manifest::hash_json(&value);
        self.manifest.integrity = Some(Integrity {
            algorithm: "sha256".into(),
            manifest_hash: hash,
        });
        let json = serde_json::to_vec(&self.manifest).expect("a manifest always serializes");

        let mut zip = ZipWriter::new(out);
        let options = |codec: Codec, size: u64| {
            SimpleFileOptions::default()
                .last_modified_time(DateTime::default())
                .compression_method(match codec {
                    Codec::Store => CompressionMethod::Stored,
                    Codec::Deflate => CompressionMethod::Deflated,
                })
                .compression_level(match codec {
                    Codec::Store => None,
                    Codec::Deflate => Some(6),
                })
                .large_file(size >= u32::MAX as u64)
        };
        zip.start_file(MANIFEST, options(Codec::Store, json.len() as u64))?;
        zip.write_all(&json)?;
        for (name, bytes) in &self.licenses {
            zip.start_file(name.as_str(), options(Codec::Deflate, bytes.len() as u64))?;
            zip.write_all(bytes)?;
        }
        for (hash, bytes) in &self.payloads {
            let codec = self.manifest.content[hash].codec;
            zip.start_file(entry_name(hash), options(codec, bytes.len() as u64))?;
            zip.write_all(bytes)?;
        }
        zip.finish()?;
        Ok(self.manifest)
    }
}

/// `Store` for what's already compressed (spec §8.5), else `Deflate`.
fn codec_for(bytes: &[u8]) -> Codec {
    const PACKED: [&[u8]; 9] = [
        b"\x89PNG",
        b"\xFF\xD8\xFF", // JPEG
        b"OggS",
        b"ID3", // MP3
        b"fLaC",
        b"PK\x03\x04",
        b"\x1F\x8B",         // gzip
        b"\x1A\x45\xDF\xA3", // WebM/Matroska
        b"\x28\xB5\x2F\xFD", // zstd
    ];
    let webp = bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP";
    let mp3_frame = bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0;
    if bytes.len() < 64 || webp || mp3_frame || PACKED.iter().any(|m| bytes.starts_with(m)) {
        Codec::Store
    } else {
        Codec::Deflate
    }
}
