//! A project's assets as the engine and scripts read them.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use wavey_assets::project::{normalize, Content, Entry};

use crate::meta::{AssetMeta, Status};

#[derive(Debug, Default)]
struct Index {
    /// By project-relative path.
    records: BTreeMap<String, AssetMeta>,
    /// GUID → path.
    guids: HashMap<String, String>,
}

/// Every asset of one project, kept current by imports and reconciles.
/// Shared (`Arc`) with whatever reads it: `wavey://` resolution and the
/// `Wavey` service see an import as soon as it lands.
#[derive(Debug)]
pub struct Library {
    root: PathBuf,
    index: RwLock<Index>,
}

impl Library {
    pub(crate) fn new(root: PathBuf) -> Library {
        Library {
            root,
            index: RwLock::default(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn read_index(&self) -> std::sync::RwLockReadGuard<'_, Index> {
        self.index.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write_index(&self) -> std::sync::RwLockWriteGuard<'_, Index> {
        self.index.write().unwrap_or_else(|e| e.into_inner())
    }

    /// The record at `path`.
    pub fn get(&self, path: &str) -> Option<AssetMeta> {
        self.read_index().records.get(path).cloned()
    }

    /// The path and record of `guid`.
    pub fn by_guid(&self, guid: &str) -> Option<(String, AssetMeta)> {
        let index = self.read_index();
        let path = index.guids.get(&guid.to_ascii_lowercase())?;
        Some((path.clone(), index.records.get(path)?.clone()))
    }

    /// Every record, by path.
    pub fn records(&self) -> Vec<(String, AssetMeta)> {
        let index = self.read_index();
        index
            .records
            .iter()
            .map(|(path, meta)| (path.clone(), meta.clone()))
            .collect()
    }

    /// Paths of assets whose source hashes to `sha256`.
    pub fn with_hash(&self, sha256: &str) -> Vec<String> {
        let index = self.read_index();
        index
            .records
            .iter()
            .filter(|(_, m)| m.source.sha256 == sha256 && m.status != Status::Missing)
            .map(|(p, _)| p.clone())
            .collect()
    }

    pub(crate) fn set(&self, path: &str, meta: AssetMeta) {
        let mut index = self.write_index();
        if let Some(old) = index.records.get(path).map(|m| m.guid.clone()) {
            index.guids.remove(&old);
        }
        index.guids.insert(meta.guid.clone(), path.to_string());
        index.records.insert(path.to_string(), meta);
    }

    pub(crate) fn remove(&self, path: &str) {
        let mut index = self.write_index();
        if let Some(meta) = index.records.remove(path) {
            index.guids.remove(&meta.guid);
        }
    }

    pub(crate) fn replace_all(&self, records: BTreeMap<String, AssetMeta>) {
        let guids = records
            .iter()
            .map(|(path, meta)| (meta.guid.clone(), path.clone()))
            .collect();
        *self.write_index() = Index { records, guids };
    }

    fn entry_of(path: &str, meta: &AssetMeta) -> Entry {
        Entry {
            guid: meta.guid.clone(),
            path: path.to_string(),
            kind: meta.kind,
            size: meta.source.size,
            sha256: meta.source.sha256.clone(),
            readable: meta.readable(),
        }
    }

    /// The file of a present asset (`None` when unknown or missing).
    fn file(&self, guid: &str) -> io::Result<PathBuf> {
        let (path, meta) = self.by_guid(guid).ok_or(io::ErrorKind::NotFound)?;
        if meta.status == Status::Missing {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(self.root.join(path))
    }
}

impl Content for Library {
    fn entries(&self) -> Vec<Entry> {
        let index = self.read_index();
        index
            .records
            .iter()
            .filter(|(_, meta)| meta.status != Status::Missing)
            .map(|(path, meta)| Library::entry_of(path, meta))
            .collect()
    }

    fn entry(&self, guid: &str) -> Option<Entry> {
        let (path, meta) = self.by_guid(guid)?;
        (meta.status != Status::Missing).then(|| Library::entry_of(&path, &meta))
    }

    fn find(&self, path: &str) -> Option<Entry> {
        let path = normalize(path);
        let meta = self.get(&path)?;
        (meta.status != Status::Missing).then(|| Library::entry_of(&path, &meta))
    }

    fn read(&self, guid: &str, key: Option<&str>) -> io::Result<Vec<u8>> {
        let Some(key) = key else {
            return std::fs::read(self.file(guid)?);
        };
        self.file(guid)?;
        let (_, meta) = self.by_guid(guid).ok_or(io::ErrorKind::NotFound)?;
        let sub = meta
            .sub_assets
            .iter()
            .find(|sub| sub.key == key)
            .ok_or(io::ErrorKind::NotFound)?;
        std::fs::read(artifact(&self.root, guid, &sub.guid))
    }

    fn read_at(&self, guid: &str, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let mut file = std::fs::File::open(self.file(guid)?)?;
        let size = file.metadata()?.len();
        let start = offset.min(size);
        let len = (len as u64).min(size - start) as usize;
        file.seek(SeekFrom::Start(start))?;
        let mut out = vec![0; len];
        file.read_exact(&mut out)?;
        Ok(out)
    }
}

/// Where a generated sub-asset of `guid` is kept; `sub` empty names the
/// folder of them all.
pub(crate) fn artifact(root: &Path, guid: &str, sub: &str) -> PathBuf {
    let dir = root.join(crate::STATE_DIR).join("artifacts").join(guid);
    if sub.is_empty() {
        dir
    } else {
        dir.join(sub)
    }
}
