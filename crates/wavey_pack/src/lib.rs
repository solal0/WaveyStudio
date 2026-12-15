//! `.wavepack` v1 (spec §8): the content of a Game Build, never a program.
//!
//! A ZIP64 archive with a fixed layout: `wavepack/manifest.json` first and
//! stored, then `content/<aa>/<sha256>` payloads, content-addressed and so
//! deduplicated. [`PackWriter`] writes it deterministically (fixed
//! timestamps, sorted entries, fixed codec per payload): the same inputs
//! give the same bytes. [`PackReader`] refuses anything outside that
//! layout, checks the manifest's own hash, and checks each payload's
//! SHA-256 the first time it is read.
//!
//! Wavey's own addition (decision D-24): `roblox` maps the Roblox content
//! a game uses (`rbxassetid://` ids and `rbxasset://` paths) to payloads,
//! so a build plays as it did in Studio on a machine that never fetched it.
//!
//! All code goes through this crate, never through `zip` directly.

mod content;
mod manifest;
mod reader;
mod writer;

#[cfg(test)]
mod tests;

pub use content::PackContent;
pub use manifest::{Asset, Codec, Game, Manifest, Payload, Roblox, Scene, SubAsset};
pub use reader::{Limits, PackReader};
pub use writer::PackWriter;

/// The layout and manifest version this crate writes and reads.
pub const FORMAT_MAJOR: u32 = 1;
pub const FORMAT_MINOR: u32 = 0;
/// Bumped when what scripts can rely on changes incompatibly (spec §8.7):
/// a Player refuses a pack built for a higher level.
pub const RUNTIME_API_LEVEL: u32 = 1;

pub const MANIFEST: &str = "wavepack/manifest.json";
const LICENSES: &str = "wavepack/LICENSES/";
const CONTENT: &str = "content/";

/// The entry a payload is stored under.
pub fn entry_name(sha256: &str) -> String {
    format!("{CONTENT}{}/{sha256}", &sha256[..2])
}

/// How `roblox.native` spells an `rbxasset://` path: `/`, lower case, no
/// leading `/`, since Roblox reads these paths case-blind.
pub fn native_key(path: &str) -> String {
    path.replace('\\', "/")
        .trim_start_matches('/')
        .to_ascii_lowercase()
}

/// SHA-256 of `bytes`, lower-case hex.
pub fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Zip(String),
    /// The pack breaks the layout or its manifest (the reason says how).
    Invalid(String),
    /// A payload's bytes don't hash to its name.
    Corrupt(String),
    /// Built for a newer Player.
    TooNew(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(err) => write!(f, "{err}"),
            Error::Zip(why) => write!(f, "not a readable pack: {why}"),
            Error::Invalid(why) => write!(f, "invalid pack: {why}"),
            Error::Corrupt(what) => write!(f, "damaged pack: {what} doesn't match its hash"),
            Error::TooNew(why) => write!(f, "this game needs a newer Wavey Player: {why}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Error {
        Error::Io(err)
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(err: zip::result::ZipError) -> Error {
        Error::Zip(err.to_string())
    }
}
