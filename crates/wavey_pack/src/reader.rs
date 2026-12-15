//! Opens a pack and serves its payloads (spec §8.6), refusing anything
//! outside the v1 layout (spec §8.3, "entry hardening").

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;
use std::sync::Mutex;

use zip::ZipArchive;

use crate::manifest::{Codec, Manifest};
use crate::{
    entry_name, sha256, Error, CONTENT, FORMAT_MAJOR, LICENSES, MANIFEST, RUNTIME_API_LEVEL,
};

/// What a reader accepts at most.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub entries: usize,
    pub manifest_bytes: u64,
    /// One payload, uncompressed.
    pub entry_bytes: u64,
    /// Uncompressed bytes per stored byte, over the whole pack.
    pub ratio: u64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            entries: 1_000_000,
            manifest_bytes: 256 * 1024 * 1024,
            entry_bytes: 16 * 1024 * 1024 * 1024,
            ratio: 1000,
        }
    }
}

trait Source: Read + Seek + Send {}
impl<T: Read + Seek + Send> Source for T {}

pub struct PackReader {
    archive: Mutex<ZipArchive<Box<dyn Source>>>,
    manifest: Manifest,
    /// Payloads whose hash has been checked (lazy integrity, spec §8.6).
    verified: Mutex<HashSet<String>>,
    by_guid: HashMap<String, usize>,
}

impl std::fmt::Debug for PackReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PackReader")
            .field("game", &self.manifest.game)
            .finish_non_exhaustive()
    }
}

impl PackReader {
    pub fn open(path: &Path) -> Result<PackReader, Error> {
        PackReader::from_source(Box::new(File::open(path)?), Limits::default())
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Result<PackReader, Error> {
        PackReader::from_source(Box::new(std::io::Cursor::new(bytes)), Limits::default())
    }

    pub fn with_limits<R: Read + Seek + Send + 'static>(
        source: R,
        limits: Limits,
    ) -> Result<PackReader, Error> {
        PackReader::from_source(Box::new(source), limits)
    }

    fn from_source(source: Box<dyn Source>, limits: Limits) -> Result<PackReader, Error> {
        let mut archive = ZipArchive::new(source)?;
        if archive.len() > limits.entries {
            return Err(Error::Invalid(format!(
                "more than {} entries",
                limits.entries
            )));
        }
        let mut names = HashSet::new();
        let (mut unpacked, mut stored) = (0u64, 0u64);
        let mut sizes = HashMap::new();
        for i in 0..archive.len() {
            let entry = archive.by_index_raw(i)?;
            let name = entry.name().to_owned();
            check_name(&name)?;
            if !names.insert(name.to_ascii_lowercase()) {
                return Err(Error::Invalid(format!("{name} is there twice")));
            }
            if entry.size() > limits.entry_bytes {
                return Err(Error::Invalid(format!("{name} is too large")));
            }
            unpacked += entry.size();
            stored += entry.compressed_size();
            sizes.insert(name, (entry.size(), entry.compression()));
        }
        if unpacked > stored.max(1).saturating_mul(limits.ratio) {
            return Err(Error::Invalid(
                "it unpacks to far more than it holds".into(),
            ));
        }

        let manifest: Manifest = {
            let entry = archive
                .by_name(MANIFEST)
                .map_err(|_| Error::Invalid("no manifest".into()))?;
            if entry.size() > limits.manifest_bytes {
                return Err(Error::Invalid("the manifest is too large".into()));
            }
            let mut json = Vec::new();
            entry
                .take(limits.manifest_bytes + 1)
                .read_to_end(&mut json)?;
            let value: serde_json::Value = serde_json::from_slice(&json)
                .map_err(|err| Error::Invalid(format!("the manifest: {err}")))?;
            let manifest: Manifest = serde_json::from_value(value.clone())
                .map_err(|err| Error::Invalid(format!("the manifest: {err}")))?;
            check_manifest(&manifest, &Manifest::hash_json(&value))?;
            manifest
        };

        // Every payload named is there, at the size declared, and the
        // manifest names no codec the entry doesn't use.
        for (hash, payload) in &manifest.content {
            if hash.len() != 64
                || !hash
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            {
                return Err(Error::Invalid(format!("payload name {hash:?}")));
            }
            let name = entry_name(hash);
            let Some((size, method)) = sizes.get(&name) else {
                return Err(Error::Invalid(format!("{name} is missing")));
            };
            let expected = match payload.codec {
                Codec::Store => zip::CompressionMethod::Stored,
                Codec::Deflate => zip::CompressionMethod::Deflated,
            };
            if *size != payload.size || *method != expected {
                return Err(Error::Invalid(format!("{name} isn't stored as declared")));
            }
        }
        for (payload, what) in manifest.references() {
            if !manifest.content.contains_key(payload) {
                return Err(Error::Invalid(format!("{what} names an unknown payload")));
            }
        }
        for name in sizes.keys().filter(|n| n.starts_with(CONTENT)) {
            let hash = name.rsplit('/').next().unwrap_or_default();
            if !manifest.content.contains_key(hash) || entry_name(hash) != *name {
                return Err(Error::Invalid(format!("{name} isn't in the manifest")));
            }
        }

        let by_guid = manifest
            .assets
            .iter()
            .enumerate()
            .map(|(i, a)| (a.guid.clone(), i))
            .collect();
        Ok(PackReader {
            archive: Mutex::new(archive),
            manifest,
            verified: Mutex::new(HashSet::new()),
            by_guid,
        })
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// A payload's bytes, its hash checked on first read.
    pub fn read(&self, payload: &str) -> Result<Vec<u8>, Error> {
        let Some(declared) = self.manifest.content.get(payload) else {
            return Err(Error::Invalid(format!("no payload {payload}")));
        };
        let mut bytes = Vec::with_capacity(declared.size.min(64 * 1024 * 1024) as usize);
        {
            let mut archive = self.archive.lock().unwrap_or_else(|e| e.into_inner());
            let entry = archive.by_name(&entry_name(payload))?;
            entry.take(declared.size + 1).read_to_end(&mut bytes)?;
        }
        if bytes.len() as u64 != declared.size {
            return Err(Error::Corrupt(payload.into()));
        }
        let mut verified = self.verified.lock().unwrap_or_else(|e| e.into_inner());
        if !verified.contains(payload) {
            if sha256(&bytes) != payload {
                return Err(Error::Corrupt(payload.into()));
            }
            verified.insert(payload.to_owned());
        }
        Ok(bytes)
    }

    /// Hashes every payload now (spec §8.6 "full" integrity), as a build's
    /// verify stage does.
    pub fn verify_all(&self) -> Result<(), Error> {
        for payload in self.manifest.content.keys() {
            self.read(payload)?;
        }
        Ok(())
    }

    /// A scene's bytes, by its path.
    pub fn scene(&self, path: &str) -> Result<Vec<u8>, Error> {
        let scene = self
            .manifest
            .scenes
            .iter()
            .find(|s| s.path == path)
            .ok_or_else(|| Error::Invalid(format!("no scene {path}")))?;
        self.read(&scene.payload)
    }

    /// An asset's bytes, or one of its sub-assets' (`key`).
    pub fn asset(&self, guid: &str, key: Option<&str>) -> Result<Vec<u8>, Error> {
        let asset = self
            .by_guid
            .get(guid)
            .map(|i| &self.manifest.assets[*i])
            .ok_or_else(|| Error::Invalid(format!("no asset {guid}")))?;
        let payload = match key {
            None => &asset.payload,
            Some(key) => {
                &asset
                    .sub_assets
                    .iter()
                    .find(|s| s.key == key)
                    .ok_or_else(|| Error::Invalid(format!("no {key} in {guid}")))?
                    .payload
            }
        };
        self.read(payload)
    }

    pub fn roblox_id(&self, id: u64) -> Option<Result<Vec<u8>, Error>> {
        let payload = self.manifest.roblox.ids.get(&id.to_string())?;
        Some(self.read(payload))
    }

    pub fn roblox_native(&self, path: &str) -> Option<Result<Vec<u8>, Error>> {
        let payload = self.manifest.roblox.native.get(&crate::native_key(path))?;
        Some(self.read(payload))
    }
}

/// Only `wavepack/manifest.json`, `wavepack/LICENSES/<name>` and
/// `content/<aa>/<sha256>`; nothing absolute, no `..`, `\`, control
/// characters or drive prefixes.
fn check_name(name: &str) -> Result<(), Error> {
    let bad = || Error::Invalid(format!("entry {name:?} is outside the pack's layout"));
    if name.is_empty()
        || name.starts_with('/')
        || name.contains('\\')
        || name.contains(':')
        || name.chars().any(char::is_control)
        || name
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(bad());
    }
    if name == MANIFEST {
        return Ok(());
    }
    if let Some(rest) = name.strip_prefix(LICENSES) {
        return if !rest.is_empty() && !rest.contains('/') {
            Ok(())
        } else {
            Err(bad())
        };
    }
    if let Some(rest) = name.strip_prefix(CONTENT) {
        let mut parts = rest.split('/');
        if let (Some(dir), Some(hash), None) = (parts.next(), parts.next(), parts.next()) {
            if hash.len() == 64 && hash.starts_with(dir) && dir.len() == 2 {
                return Ok(());
            }
        }
    }
    Err(bad())
}

fn check_manifest(manifest: &Manifest, hash: &str) -> Result<(), Error> {
    if manifest.format != "wavepack" {
        return Err(Error::Invalid("not a wavepack manifest".into()));
    }
    if manifest.format_version.major > FORMAT_MAJOR {
        return Err(Error::TooNew(format!(
            "pack format {}.{}",
            manifest.format_version.major, manifest.format_version.minor
        )));
    }
    if manifest.format_version.major < FORMAT_MAJOR {
        return Err(Error::Invalid(format!(
            "pack format {} is not readable",
            manifest.format_version.major
        )));
    }
    if manifest.requires.runtime_api_level > RUNTIME_API_LEVEL {
        return Err(Error::TooNew(format!(
            "runtime level {}",
            manifest.requires.runtime_api_level
        )));
    }
    let Some(integrity) = &manifest.integrity else {
        return Err(Error::Invalid("the manifest has no hash".into()));
    };
    if integrity.algorithm != "sha256" || integrity.manifest_hash != hash {
        return Err(Error::Invalid("the manifest doesn't match its hash".into()));
    }
    if !manifest
        .scenes
        .iter()
        .any(|s| s.path == manifest.entry_scene)
    {
        return Err(Error::Invalid("the entry scene isn't in the pack".into()));
    }
    let mut guids = HashSet::new();
    for asset in &manifest.assets {
        if !guids.insert(asset.guid.as_str()) {
            return Err(Error::Invalid(format!(
                "asset {} is there twice",
                asset.guid
            )));
        }
    }
    Ok(())
}
