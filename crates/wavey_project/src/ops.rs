//! What the Asset Manager does to one asset (spec §7.6): move or rename,
//! duplicate, delete to the trash, replace its source, and set Include and
//! Expose Source. A move keeps the GUID, so every `wavey://` reference
//! still finds the asset; the sidecar always travels with its file.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::meta::{self, AssetMeta, Include, Status};
use crate::project::file_name;
use crate::{disk, names, Error, Project, STATE_DIR};

/// Where deleted assets go, under the project's state folder.
pub const TRASH: &str = "trash";

impl Project {
    fn existing(&self, rel: &str) -> Result<AssetMeta, Error> {
        if self.read_only() {
            return Err(Error::ReadOnly);
        }
        self.library()
            .get(rel)
            .ok_or_else(|| Error::NoAsset(rel.into()))
    }

    /// Whether `rel` is free: no asset and no file under that name, case
    /// and Unicode form aside.
    fn free(&self, rel: &str) -> bool {
        let folded = names::fold(rel);
        !self.path(rel).exists()
            && !self
                .library()
                .records()
                .iter()
                .any(|(path, _)| names::fold(path) == folded)
    }

    /// Moves the asset `rel` to `to`, a path in an asset root, and returns
    /// where it went. Its GUID, settings and generated sub-assets stay.
    pub fn move_asset(&self, rel: &str, to: &str) -> Result<String, Error> {
        let mut meta = self.existing(rel)?;
        let to = names::relative(to)?;
        if self.root_of(&to).is_none() {
            return Err(Error::BadPath(to));
        }
        if to == rel {
            return Ok(to);
        }
        // Only the case may differ: Windows treats both as one file.
        if names::fold(&to) != names::fold(rel) && !self.free(&to) {
            return Err(Error::Exists(self.path(&to)));
        }
        let (from, dest) = (self.path(rel), self.path(&to));
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(Error::io(parent))?;
        }
        if meta.status != Status::Missing {
            rename(&from, &dest)?;
        }
        // The sidecar moves first, then takes the new state, so a case-only
        // rename never deletes the one sidecar both names point at.
        let (old_sidecar, new_sidecar) = (meta::sidecar(&from), meta::sidecar(&dest));
        if old_sidecar.exists() {
            rename(&old_sidecar, &new_sidecar)?;
        }
        if file_name(&to) != file_name(rel) {
            // The name sanitized on import no longer applies.
            meta.original_name = None;
        }
        meta.save(&new_sidecar)?;
        self.library().remove(rel);
        self.library().set(&to, meta);
        Ok(to)
    }

    /// Renames the asset `rel` within its folder. The name is made legal
    /// the way an import makes it.
    pub fn rename_asset(&self, rel: &str, name: &str) -> Result<String, Error> {
        let name = name.trim();
        if name.is_empty() || name.contains('/') || name.contains('\\') {
            return Err(Error::BadPath(name.into()));
        }
        let name = names::sanitize(name).unwrap_or_else(|| name.to_string());
        let folder = rel.rsplit_once('/').map_or("", |(folder, _)| folder);
        self.move_asset(rel, &names::join(folder, &name))
    }

    /// A copy of `rel` beside it (`name (2).ext`), a new asset with its own
    /// GUID and the same settings. Returns the copy's path.
    pub fn duplicate_asset(&self, rel: &str) -> Result<String, Error> {
        let meta = self.existing(rel)?;
        if meta.status == Status::Missing {
            return Err(Error::NoAsset(rel.into()));
        }
        let folder = rel.rsplit_once('/').map_or("", |(folder, _)| folder);
        let name = file_name(rel);
        let copy = (2..)
            .map(|n| names::join(folder, &names::numbered(name, n)))
            .find(|candidate| self.free(candidate))
            .expect("some number is free");
        let dest = self.path(&copy);
        let temp = disk::temp_beside(&dest);
        std::fs::copy(self.path(rel), &temp).map_err(Error::io(&temp))?;
        rename(&temp, &dest)?;
        let duplicate = AssetMeta {
            guid: crate::new_guid(),
            original_name: None,
            sub_assets: Vec::new(),
            status: Status::Stale,
            ..meta
        };
        duplicate.save(&meta::sidecar(&dest))?;
        self.library().set(&copy, duplicate);
        self.process(&copy, &AtomicBool::new(false))?;
        Ok(copy)
    }

    /// Moves `rel` and its sidecar to `.wavey/trash/<time>/<rel>`, where
    /// they can be taken back by hand, and forgets the asset. Its generated
    /// sub-assets are dropped (they are made again if it comes back).
    /// Returns the folder it went to.
    pub fn delete_asset(&self, rel: &str) -> Result<PathBuf, Error> {
        let meta = self.existing(rel)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let bin = self
            .root()
            .join(STATE_DIR)
            .join(TRASH)
            .join(stamp.to_string());
        let dest = bin.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(Error::io(parent))?;
        }
        let from = self.path(rel);
        if from.exists() {
            rename(&from, &dest)?;
        }
        let sidecar = meta::sidecar(&from);
        if sidecar.exists() {
            rename(&sidecar, &meta::sidecar(&dest))?;
        }
        let artifacts = crate::library::artifact(self.root(), &meta.guid, "");
        let _ = std::fs::remove_dir_all(artifacts);
        self.library().remove(rel);
        Ok(bin)
    }

    /// Replace…: `source`'s bytes become `rel`'s, keeping its GUID and
    /// settings, and it is imported again.
    pub fn replace_source(&self, rel: &str, source: &Path) -> Result<AssetMeta, Error> {
        let mut meta = self.existing(rel)?;
        let dest = self.path(rel);
        let temp = disk::temp_beside(&dest);
        std::fs::copy(source, &temp).map_err(Error::io(&temp))?;
        let bytes_hash = self.hash_path(&temp).map_err(Error::io(&temp))?;
        rename(&temp, &dest)?;
        meta.source = meta::Source {
            sha256: bytes_hash.0,
            size: bytes_hash.1,
        };
        meta.status = Status::Stale;
        meta.save(&meta::sidecar(&dest))?;
        self.library().set(rel, meta);
        self.process(rel, &AtomicBool::new(false))
    }

    /// wavey: records (or, with `None`, forgets) the Roblox file `rel` was
    /// copied from; see [`AssetMeta::roblox_origin`].
    pub fn set_roblox_origin(&self, rel: &str, origin: Option<&str>) -> Result<AssetMeta, Error> {
        let mut meta = self.existing(rel)?;
        meta.tags.retain(|tag| !tag.starts_with("roblox:"));
        if let Some(origin) = origin {
            meta.tags.push(format!("roblox:{origin}"));
        }
        meta.save(&meta::sidecar(&self.path(rel)))?;
        self.library().set(rel, meta.clone());
        Ok(meta)
    }

    /// Sets `rel`'s Include mode and Expose Source flag (spec §7.2), each
    /// when given.
    pub fn set_options(
        &self,
        rel: &str,
        include: Option<Include>,
        expose_source: Option<bool>,
    ) -> Result<AssetMeta, Error> {
        let mut meta = self.existing(rel)?;
        if let Some(include) = include {
            meta.include = include;
        }
        if let Some(expose) = expose_source {
            meta.expose_source = expose;
        }
        meta.save(&meta::sidecar(&self.path(rel)))?;
        self.library().set(rel, meta.clone());
        Ok(meta)
    }

    fn hash_path(&self, path: &Path) -> std::io::Result<(String, u64)> {
        let bytes = std::fs::read(path)?;
        Ok((crate::sha256(&bytes), bytes.len() as u64))
    }
}

/// A rename that says which path failed.
fn rename(from: &Path, to: &Path) -> Result<(), Error> {
    std::fs::rename(from, to).map_err(Error::io(from))
}

#[cfg(test)]
mod tests;
