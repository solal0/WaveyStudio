//! `Wavey.Save`'s storage (spec §20.3): one folder of save slots per game,
//! in the player's own data folder, never beside the program.
//!
//! ```text
//! <saves>/slots/<name>/current.wsave
//! <saves>/slots/<name>/backup-1.wsave … backup-N.wsave   (newest first)
//! ```
//!
//! A write goes to `current.wsave.tmp`, is flushed to disk, the old
//! `current` is copied into the backup ring, then the new file is renamed
//! over it: a crash at any point leaves a complete `current` (old or new)
//! or, at worst, a complete newest backup. A read checks the body against
//! its checksum and falls back to the newest sound backup, saying so.
//!
//! Entry point: [`Saves`]. The Lua side lives in `wavey_lua`.

mod format;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub use format::{ContentType, Header};

/// Backups kept per slot (spec default).
pub const BACKUPS: usize = 3;
/// Largest body a slot holds (spec default, 64 MiB).
pub const MAX_SIZE: u64 = 64 * 1024 * 1024;

const CURRENT: &str = "current.wsave";
const TMP: &str = "current.wsave.tmp";

#[derive(Debug)]
pub enum Error {
    /// Slot names are 1 to 64 of `A-Z a-z 0-9 . _ -`, not only dots.
    InvalidName(String),
    TooLarge(u64),
    /// The slot has files, and none of them is sound.
    Corrupt(String),
    NotFound(String),
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::InvalidName(name) => write!(
                f,
                "{name:?} is not a slot name (1 to 64 of A-Z a-z 0-9 . _ -)"
            ),
            Error::TooLarge(size) => write!(f, "{size} bytes is above the {MAX_SIZE}-byte limit"),
            Error::Corrupt(why) => write!(f, "the save is damaged and has no sound backup: {why}"),
            Error::NotFound(what) => write!(f, "{what} not found"),
            Error::Io(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Error {
        Error::Io(err)
    }
}

/// What `SlotInfo` tells a script.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub name: String,
    pub modified: f64,
    /// The body's bytes.
    pub size: u64,
    pub schema_version: u32,
    pub content_type: ContentType,
}

/// A slot's contents as read.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub info: Info,
    pub body: Vec<u8>,
    /// The backup read instead of a damaged `current`, and why.
    pub recovered: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Backup {
    /// `backup-1` is the newest.
    pub id: String,
    pub modified: f64,
    pub size: u64,
}

/// One game's save slots under `root` (`%APPDATA%\<gameId>\saves`).
#[derive(Clone, Debug)]
pub struct Saves {
    root: PathBuf,
}

impl Saves {
    pub fn new(root: impl Into<PathBuf>) -> Saves {
        Saves { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn slots(&self) -> PathBuf {
        self.root.join("slots")
    }

    fn dir(&self, name: &str) -> Result<PathBuf, Error> {
        check_name(name)?;
        Ok(self.slots().join(name))
    }

    /// Writes `body` as the slot's new contents.
    pub fn write(
        &self,
        name: &str,
        content_type: ContentType,
        body: &[u8],
        schema_version: u32,
    ) -> Result<Info, Error> {
        let dir = self.dir(name)?;
        if body.len() as u64 > MAX_SIZE {
            return Err(Error::TooLarge(body.len() as u64));
        }
        std::fs::create_dir_all(&dir)?;
        let now = now();
        let created = read_file(&dir.join(CURRENT))
            .ok()
            .map_or(now, |(header, _)| header.created);
        let header = Header {
            format_version: format::FORMAT_VERSION,
            content_type,
            schema_version,
            created,
            modified: now,
            body_size: body.len() as u64,
            body_sha256: format::sha256(body),
        };
        commit(&dir, &format::encode(&header, body))?;
        Ok(info(name, &header))
    }

    /// The slot's contents; `None` for a slot never written (or deleted).
    pub fn read(&self, name: &str) -> Result<Option<Loaded>, Error> {
        let dir = self.dir(name)?;
        let _ = std::fs::remove_file(dir.join(TMP));
        let current = dir.join(CURRENT);
        let first_error = match read_file(&current) {
            Ok((header, body)) => {
                return Ok(Some(Loaded {
                    info: info(name, &header),
                    body,
                    recovered: None,
                }))
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => Some(err.to_string()),
        };
        for n in 1..=BACKUPS {
            let id = format!("backup-{n}");
            if let Ok((header, body)) = read_file(&dir.join(format!("{id}.wsave"))) {
                let why = first_error.unwrap_or_else(|| "current.wsave is missing".into());
                return Ok(Some(Loaded {
                    info: info(name, &header),
                    body,
                    recovered: Some((id, why)),
                }));
            }
        }
        match first_error {
            Some(why) => Err(Error::Corrupt(why)),
            None => Ok(None),
        }
    }

    pub fn info(&self, name: &str) -> Result<Option<Info>, Error> {
        Ok(self.read(name)?.map(|loaded| loaded.info))
    }

    /// Every slot with sound contents, by name.
    pub fn list(&self) -> Vec<Info> {
        let Ok(entries) = std::fs::read_dir(self.slots()) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| check_name(name).is_ok())
            .collect();
        names.sort();
        names
            .iter()
            .filter_map(|name| self.info(name).ok().flatten())
            .collect()
    }

    /// Removes the slot and its backups.
    pub fn delete(&self, name: &str) -> Result<(), Error> {
        match std::fs::remove_dir_all(self.dir(name)?) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err.into()),
            _ => Ok(()),
        }
    }

    /// The slot's sound backups, newest first.
    pub fn backups(&self, name: &str) -> Result<Vec<Backup>, Error> {
        let dir = self.dir(name)?;
        Ok((1..=BACKUPS)
            .filter_map(|n| {
                let id = format!("backup-{n}");
                let (header, _) = read_file(&dir.join(format!("{id}.wsave"))).ok()?;
                Some(Backup {
                    id,
                    modified: header.modified,
                    size: header.body_size,
                })
            })
            .collect())
    }

    /// Makes backup `id` the slot's contents again; what was current goes
    /// into the backups like any overwritten save.
    pub fn restore(&self, name: &str, id: &str) -> Result<Info, Error> {
        let dir = self.dir(name)?;
        let n: usize = id
            .strip_prefix("backup-")
            .and_then(|n| n.parse().ok())
            .filter(|n| (1..=BACKUPS).contains(n))
            .ok_or_else(|| Error::NotFound(format!("backup {id:?}")))?;
        let (header, body) = read_file(&dir.join(format!("backup-{n}.wsave")))
            .map_err(|_| Error::NotFound(format!("backup {id:?}")))?;
        self.write(name, header.content_type, &body, header.schema_version)
    }
}

/// Whether `name` may name a slot (see [`Error::InvalidName`]).
pub fn check_name(name: &str) -> Result<(), Error> {
    let good = (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && !name.bytes().all(|b| b == b'.');
    good.then_some(())
        .ok_or_else(|| Error::InvalidName(name.to_owned()))
}

fn info(name: &str, header: &Header) -> Info {
    Info {
        name: name.to_owned(),
        modified: header.modified,
        size: header.body_size,
        schema_version: header.schema_version,
        content_type: header.content_type,
    }
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn read_file(path: &Path) -> std::io::Result<(Header, Vec<u8>)> {
    let bytes = std::fs::read(path)?;
    let (header, body) = format::decode(&bytes)
        .map_err(|why| std::io::Error::new(std::io::ErrorKind::InvalidData, why))?;
    Ok((header, body.to_vec()))
}

/// The write sequence of the module docs.
fn commit(dir: &Path, file: &[u8]) -> Result<(), Error> {
    use std::io::Write;
    let tmp = dir.join(TMP);
    {
        let mut out = std::fs::File::create(&tmp)?;
        out.write_all(file)?;
        out.sync_all()?;
    }
    let current = dir.join(CURRENT);
    if read_file(&current).is_ok() {
        for n in (1..BACKUPS).rev() {
            let from = dir.join(format!("backup-{n}.wsave"));
            if from.is_file() {
                std::fs::rename(&from, dir.join(format!("backup-{}.wsave", n + 1)))?;
            }
        }
        std::fs::copy(&current, dir.join("backup-1.wsave"))?;
    }
    // Windows: MoveFileExW with MOVEFILE_REPLACE_EXISTING.
    std::fs::rename(&tmp, &current)?;
    Ok(())
}
