//! wavey: project assets behind `waveyasset://<guid>` (spec §7.4, D-07, A-5);
//! the older `wavey://<guid>` still reads.
//!
//! A project open in Studio, or a pack mounted by the Player, serves its
//! assets through [`Content`]. Mounts are process-wide: a GUID is random
//! (UUIDv4), so the first mount that knows it answers, and every resolver in
//! the process (renderer, sound, physics) finds project assets without being
//! handed the project. Scripts reach a game's own content through the
//! `Wavey` service instead, which is handed one [`Content`] and never looks
//! here.

use std::fmt::Debug;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// The scheme of a project asset reference.
pub const SCHEME: &str = wavey_dom::scheme::PROJECT;

/// What an asset is to a script (`Wavey.Assets`' `AssetKind`, spec §11.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Texture,
    Audio,
    Font,
    Mesh,
    Model,
    Material,
    Animation,
    Scene,
    Video,
    Data,
    Text,
    Script,
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Texture,
        Kind::Audio,
        Kind::Font,
        Kind::Mesh,
        Kind::Model,
        Kind::Material,
        Kind::Animation,
        Kind::Scene,
        Kind::Video,
        Kind::Data,
        Kind::Text,
        Kind::Script,
    ];

    /// The name scripts and `.wavemeta` files use.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Texture => "Texture",
            Kind::Audio => "Audio",
            Kind::Font => "Font",
            Kind::Mesh => "Mesh",
            Kind::Model => "Model",
            Kind::Material => "Material",
            Kind::Animation => "Animation",
            Kind::Scene => "Scene",
            Kind::Video => "Video",
            Kind::Data => "Data",
            Kind::Text => "Text",
            Kind::Script => "Script",
        }
    }

    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Whether `Wavey.Data` reads it whatever its `exposeSource` says:
    /// files no importer understood, and text.
    pub fn is_data(self) -> bool {
        matches!(self, Kind::Data | Kind::Text)
    }
}

/// One asset as a game sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Lower-case UUID, no braces.
    pub guid: String,
    /// Project-relative, `/`-separated (`assets/audio/jump.wav`).
    pub path: String,
    pub kind: Kind,
    /// Bytes [`Content::read`] returns.
    pub size: u64,
    /// SHA-256 of those bytes, lower-case hex.
    pub sha256: String,
    /// Whether `Wavey.Data` may read it: data and text, and typed assets
    /// whose source is exposed.
    pub readable: bool,
}

/// A game's assets: a project folder (Studio) or a pack (Player).
pub trait Content: Send + Sync + Debug {
    /// Every asset, sorted by path.
    fn entries(&self) -> Vec<Entry>;

    fn entry(&self, guid: &str) -> Option<Entry> {
        self.entries().into_iter().find(|e| e.guid == guid)
    }

    /// The asset at a project-relative path, compared after `\` → `/`.
    fn find(&self, path: &str) -> Option<Entry> {
        let path = normalize(path);
        self.entries().into_iter().find(|e| e.path == path)
    }

    /// The asset's bytes, or a generated sub-asset's (`key`, such as
    /// `mesh:Hull`).
    fn read(&self, guid: &str, key: Option<&str>) -> io::Result<Vec<u8>>;

    /// `len` bytes from `offset` (fewer at the end).
    fn read_at(&self, guid: &str, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let bytes = self.read(guid, None)?;
        let start = (offset.min(bytes.len() as u64)) as usize;
        let end = start.saturating_add(len).min(bytes.len());
        Ok(bytes[start..end].to_vec())
    }

    /// Roblox content the game carries (`rbxassetid://<id>`), kept so it
    /// plays where it was never downloaded (decision D-24). A project
    /// folder carries none: Studio reads the shared cache.
    fn roblox_id(&self, _id: u64) -> Option<io::Result<Vec<u8>>> {
        None
    }

    /// The same for a `rbxasset://` path.
    fn roblox_native(&self, _path: &str) -> Option<io::Result<Vec<u8>>> {
        None
    }
}

/// A script's path as the asset table spells it: `/`, no leading `./` or `/`.
pub fn normalize(path: &str) -> String {
    let path = path.replace('\\', "/");
    let path = path.trim_start_matches("./").trim_start_matches('/');
    path.to_string()
}

type Mounts = Vec<(u64, Arc<dyn Content>)>;

static MOUNTS: RwLock<Mounts> = RwLock::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(1);

/// Keeps a [`Content`] mounted until dropped.
#[must_use = "the content is unmounted when this is dropped"]
#[derive(Debug)]
pub struct Mount(u64);

impl Drop for Mount {
    fn drop(&mut self) {
        let mut mounts = MOUNTS.write().unwrap_or_else(|e| e.into_inner());
        mounts.retain(|(id, _)| *id != self.0);
    }
}

/// Makes `content`'s assets resolvable as `wavey://` in this process.
pub fn mount(content: Arc<dyn Content>) -> Mount {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    MOUNTS
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .push((id, content));
    Mount(id)
}

/// The mounted content that knows `guid`, most recent mount first.
pub fn owner(guid: &str) -> Option<Arc<dyn Content>> {
    let mounts = MOUNTS.read().unwrap_or_else(|e| e.into_inner());
    mounts
        .iter()
        .rev()
        .find(|(_, content)| content.entry(guid).is_some())
        .map(|(_, content)| content.clone())
}

/// `wavey://<guid>`'s bytes from whichever mount knows it; `None` when none
/// does.
pub fn read(guid: &str, key: Option<&str>) -> Option<io::Result<Vec<u8>>> {
    owner(guid).map(|content| content.read(guid, key))
}

/// The Roblox asset `id` from the first mount that carries it.
pub fn roblox_id(id: u64) -> Option<Vec<u8>> {
    first_kept(|content| content.roblox_id(id))
}

/// The `rbxasset://` file at `path` from the first mount that carries it.
pub fn roblox_native(path: &str) -> Option<Vec<u8>> {
    first_kept(|content| content.roblox_native(path))
}

/// A fetcher that answers from the mounted Game Build before asking
/// `0`: the simulation asks its fetcher directly (animations, modules,
/// sounds), past any resolver.
pub struct KeptFirst(pub Arc<dyn crate::AssetFetcher>);

impl crate::AssetFetcher for KeptFirst {
    fn fetch_id(&self, id: u64) -> Result<Vec<u8>, crate::FetchError> {
        match roblox_id(id) {
            Some(bytes) => Ok(bytes),
            None => self.0.fetch_id(id),
        }
    }

    fn fetch_thumb(&self, spec: &str) -> Result<Vec<u8>, crate::FetchError> {
        self.0.fetch_thumb(spec)
    }

    fn caches(&self) -> bool {
        self.0.caches()
    }
}

/// A carried copy that fails its check is passed over: the cache or the
/// download behind it still answers.
fn first_kept(ask: impl Fn(&dyn Content) -> Option<io::Result<Vec<u8>>>) -> Option<Vec<u8>> {
    let mounts = MOUNTS.read().unwrap_or_else(|e| e.into_inner());
    mounts
        .iter()
        .rev()
        .find_map(|(_, content)| ask(content.as_ref()).and_then(Result::ok))
}

/// `wavey://<guid>` or `wavey://<guid>/<key>`.
pub fn uri(guid: &str, key: Option<&str>) -> String {
    match key {
        Some(key) => format!("{SCHEME}{guid}/{key}"),
        None => format!("{SCHEME}{guid}"),
    }
}

/// An in-memory [`Content`], for tests and for small generated sets.
#[derive(Debug, Default)]
pub struct MemoryContent {
    entries: Vec<(Entry, Vec<u8>)>,
}

impl MemoryContent {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `bytes` at `path`; `sha256` is the caller's, since this crate
    /// does not hash.
    pub fn insert(&mut self, guid: &str, path: &str, kind: Kind, sha256: &str, bytes: Vec<u8>) {
        self.entries.push((
            Entry {
                guid: guid.to_ascii_lowercase(),
                path: normalize(path),
                kind,
                size: bytes.len() as u64,
                sha256: sha256.to_string(),
                readable: kind.is_data(),
            },
            bytes,
        ));
        self.entries.sort_by(|a, b| a.0.path.cmp(&b.0.path));
    }
}

impl Content for MemoryContent {
    fn entries(&self) -> Vec<Entry> {
        self.entries.iter().map(|(e, _)| e.clone()).collect()
    }

    fn read(&self, guid: &str, key: Option<&str>) -> io::Result<Vec<u8>> {
        if key.is_some() {
            return Err(io::ErrorKind::NotFound.into());
        }
        self.entries
            .iter()
            .find(|(e, _)| e.guid == guid)
            .map(|(_, bytes)| bytes.clone())
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUID: &str = "6f1d7c2a-3b9e-4a52-8d07-1c4e9b3a5f10";

    fn content() -> Arc<dyn Content> {
        let mut c = MemoryContent::new();
        c.insert(GUID, "data/level.bin", Kind::Data, "00", vec![1, 2, 3]);
        Arc::new(c)
    }

    #[test]
    fn mounted_content_resolves_until_dropped() {
        assert!(read(GUID, None).is_none());
        let mount = mount(content());
        assert_eq!(read(GUID, None).unwrap().unwrap(), vec![1, 2, 3]);
        drop(mount);
        assert!(read(GUID, None).is_none());
    }

    #[test]
    fn find_normalizes_separators() {
        let c = content();
        assert_eq!(c.find("data\\level.bin").unwrap().guid, GUID);
        assert_eq!(c.find("./data/level.bin").unwrap().guid, GUID);
        assert!(c.find("data/other.bin").is_none());
    }

    #[test]
    fn read_at_clamps() {
        let c = content();
        assert_eq!(c.read_at(GUID, 1, 10).unwrap(), vec![2, 3]);
        assert_eq!(c.read_at(GUID, 9, 1).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn kind_names_round_trip() {
        for kind in Kind::ALL {
            assert_eq!(Kind::from_name(kind.name()), Some(kind));
        }
    }
}
