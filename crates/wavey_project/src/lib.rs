//! Wavey projects (spec §5-§7): a plain folder with a `wavey.project.json`
//! manifest, scenes, and asset roots whose every file has a `.wavemeta`
//! sidecar holding its GUID and import settings.
//!
//! - [`manifest`]: `wavey.project.json`, read and written with unknown keys
//!   kept.
//! - [`meta`]: `.wavemeta` sidecars.
//! - [`detect`]: what a file is, by signature first, then extension.
//! - [`names`]: names made safe on every OS, collisions by case.
//! - [`importer`]: the importer contract and the built-in importers.
//! - [`import`]: bringing files in (copy, hash, sidecar; then typed import).
//! - [`Project`]: opening, creating and reconciling a project; its assets
//!   are a [`wavey_assets::project::Content`], so `wavey://` references and
//!   the `Wavey` service read them.

pub mod detect;
mod disk;
mod error;
pub mod import;
pub mod importer;
mod library;
pub mod manifest;
pub mod meta;
pub mod model;
pub mod names;
mod ops;
mod project;
pub mod templates;
pub mod thumbs;

pub use error::Error;
pub use library::Library;
pub use project::{Project, Reconciled, MANIFEST, STATE_DIR};

pub use wavey_assets::project::{Content, Entry, Kind};

/// Lower-case hex SHA-256 of `bytes`.
pub fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(bytes))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// A fresh lower-case UUIDv4.
pub fn new_guid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// A generated sub-asset's GUID: UUIDv5 of its key under its parent (spec
/// §6.7 rule 5), so it survives reimport while the key does.
pub fn sub_asset_guid(parent: &str, key: &str) -> String {
    let namespace = uuid::Uuid::parse_str(parent).unwrap_or(uuid::Uuid::nil());
    uuid::Uuid::new_v5(&namespace, key.as_bytes()).to_string()
}

/// `dom` as a `.wavey` scene or model. What an instance doesn't hold is
/// written as its class default, as Studio writes it: a binary file has a
/// value for every instance of a class, and a zero where the default is
/// `true` (`CanCollide`, `Archivable`) would load wrong.
pub fn encode_scene(dom: &wavey_dom::WeakDom) -> Result<Vec<u8>, String> {
    let database = wavey_reflection::ReflectionDatabase::shared();
    wavey_binary::wavey::serialize(dom, |class, key| {
        database.stored_default(class, key).cloned()
    })
    .map_err(|err| err.to_string())
}
