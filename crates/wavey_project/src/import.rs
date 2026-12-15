//! Bringing files into a project (spec §6.4-§6.6).
//!
//! [`plan`] walks what was dropped and decides where each file goes: names
//! made legal, folders kept, collisions settled by [`Collision`]. [`run`]
//! then copies (phase 1: temp file in the destination folder, hashed while
//! copying, flushed, renamed, sidecar written), so every file is in the
//! project as at least raw data, and imports (phase 2). Cancelling between
//! files leaves copied ones as `pending_import`; nothing is ever deleted
//! from the project.

use std::collections::{BTreeSet, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use crate::detect;
use crate::meta::{self, AssetMeta, Status};
use crate::project::{file_name, is_temp, Project};
use crate::{disk, names, Error, Kind};

/// Above this a drop says the file is large (spec §6.6); it is still
/// copied.
pub const LARGE: u64 = 512 * 1024 * 1024;
/// Most bytes one dropped archive may unpack to (a ZIP bomb stops here).
pub const MAX_UNPACKED: u64 = 4 * 1024 * 1024 * 1024;
/// Most entries one dropped archive may hold.
pub const MAX_ENTRIES: usize = 100_000;
/// Where archives are unpacked before their files are copied in.
const STAGING: &str = "staging";

/// A dropped file whose destination already holds one (or one differing
/// only by case).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Collision {
    /// Copy over it, keeping its GUID and settings.
    Replace,
    /// Add ` (2)` (or the next free number) to the new one.
    #[default]
    KeepBoth,
    Skip,
}

/// A dropped file whose bytes are already in the project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Duplicate {
    /// Don't copy; use the asset already there.
    Reference,
    /// Copy it anyway.
    #[default]
    Copy,
    Skip,
}

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub collision: Collision,
    pub duplicate: Duplicate,
    /// Follow symbolic links that lead outside the dropped folder.
    pub follow_links: bool,
    /// File names left out of folder drops.
    pub ignore: Vec<String>,
    /// A dropped `.zip` comes in as the folder it holds (spec §6.9 "ZIP"),
    /// rather than as one file.
    pub extract_archives: bool,
}

impl Options {
    pub fn new() -> Options {
        Options {
            ignore: names::JUNK.iter().map(|s| s.to_string()).collect(),
            extract_archives: true,
            ..Options::default()
        }
    }
}

/// One file to bring in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub source: PathBuf,
    /// Project-relative destination.
    pub dest: String,
    /// The dropped name, when it had to change.
    pub original_name: Option<String>,
    pub size: u64,
    /// Replacing this existing asset (keeping its identity).
    pub replaces: Option<String>,
    pub large: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub items: Vec<Item>,
    /// Folders to create (empty ones included).
    pub folders: Vec<String>,
    /// What was left out, and why.
    pub skipped: Vec<(PathBuf, String)>,
    /// What came in, but not as asked (an archive that couldn't be opened
    /// is kept as a file).
    pub notes: Vec<(PathBuf, String)>,
    pub bytes: u64,
    /// Unpacked archives, removed when the last copy of the plan goes.
    pub staging: Vec<std::sync::Arc<Staging>>,
}

/// A folder under `.wavey/staging/` an archive was unpacked into, removed
/// on drop.
#[derive(Debug, PartialEq, Eq)]
pub struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Plan {
    /// Items whose destination collided with something (`replaces`, or a
    /// number added), for a UI that asks first.
    pub fn collisions(&self) -> usize {
        self.items
            .iter()
            .filter(|i| i.replaces.is_some() || i.dest.contains(" ("))
            .count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Copying,
    Importing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub stage: Stage,
    pub current: String,
    pub items_done: usize,
    pub items: usize,
    pub bytes_done: u64,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imported {
    pub path: String,
    pub guid: String,
    pub kind: Kind,
    pub status: Status,
    pub messages: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub imported: Vec<Imported>,
    /// `(dropped file, existing asset)` for [`Duplicate::Reference`].
    pub referenced: Vec<(PathBuf, String)>,
    pub skipped: Vec<(PathBuf, String)>,
    pub failed: Vec<(PathBuf, String)>,
    /// See [`Plan::notes`].
    pub notes: Vec<(PathBuf, String)>,
    pub cancelled: bool,
}

/// Decides where `sources` (files and folders) go under `dest` (a
/// project-relative folder inside an asset root).
pub fn plan(
    project: &Project,
    sources: &[PathBuf],
    dest: &str,
    options: &Options,
) -> Result<Plan, Error> {
    let dest = names::relative(dest)?;
    if project.root_of(&dest).is_none() {
        return Err(Error::BadPath(dest));
    }
    let mut plan = Plan::default();
    let mut taken: HashSet<String> = project
        .library()
        .records()
        .into_iter()
        .map(|(path, _)| names::fold(&path))
        .collect();
    let mut found = Vec::new();
    for source in sources {
        let name = source
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(stat) = std::fs::metadata(source) else {
            plan.skipped.push((source.clone(), "can't be read".into()));
            continue;
        };
        let unpacked = if !stat.is_dir() && options.extract_archives && is_zip(source, &name) {
            match unpack(project, source, &name, &mut plan) {
                Ok(folder) => Some(folder),
                Err(why) => {
                    plan.notes
                        .push((source.clone(), format!("kept as a file: {why}")));
                    None
                }
            }
        } else {
            None
        };
        let folder = match (&unpacked, stat.is_dir()) {
            (Some(folder), _) => Some((folder.clone(), stem(&name).to_string())),
            (None, true) => Some((source.clone(), name.clone())),
            (None, false) => None,
        };
        match folder {
            Some((folder, name)) => {
                let base = std::fs::canonicalize(&folder).unwrap_or_else(|_| folder.clone());
                let mut visited = BTreeSet::from([base.clone()]);
                let rel = names::join(&dest, &legal(&name).0);
                plan.folders.push(rel.clone());
                gather(
                    &folder,
                    &rel,
                    &base,
                    options,
                    &mut visited,
                    &mut found,
                    &mut plan,
                )?;
            }
            None => found.push((source.clone(), dest.clone(), name, stat.len())),
        }
    }
    for (source, parent, name, size) in found {
        let (legal_name, renamed) = legal(&name);
        let mut target = names::join(&parent, &legal_name);
        let mut replaces = None;
        if taken.contains(&names::fold(&target)) || project.path(&target).exists() {
            match options.collision {
                Collision::Skip => {
                    plan.skipped
                        .push((source, format!("{target} already exists")));
                    continue;
                }
                Collision::Replace => {
                    let existing = project
                        .library()
                        .records()
                        .into_iter()
                        .map(|(path, _)| path)
                        .find(|path| names::fold(path) == names::fold(&target));
                    if let Some(existing) = existing {
                        target = existing.clone();
                        replaces = Some(existing);
                    }
                }
                Collision::KeepBoth => {
                    let free = (2..)
                        .map(|n| names::join(&parent, &names::numbered(&legal_name, n)))
                        .find(|t| !taken.contains(&names::fold(t)) && !project.path(t).exists())
                        .expect("some number is free");
                    target = free;
                }
            }
        }
        taken.insert(names::fold(&target));
        plan.bytes += size;
        plan.items.push(Item {
            source,
            dest: target,
            original_name: renamed.then_some(name),
            size,
            replaces,
            large: size > LARGE,
        });
    }
    Ok(plan)
}

/// `name` without its last extension.
fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

/// A `.zip` by name and by its first bytes.
fn is_zip(path: &Path, name: &str) -> bool {
    if !name.to_ascii_lowercase().ends_with(".zip") {
        return false;
    }
    let mut head = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && (head == *b"PK\x03\x04" || head == *b"PK\x05\x06")
}

/// Unpacks `archive` under `.wavey/staging/` and returns the folder it
/// became. Entries whose path would leave the folder (zip-slip) are left
/// out and named in `plan.skipped`; names are made legal as an import
/// makes them; more than [`MAX_UNPACKED`] bytes or [`MAX_ENTRIES`] entries
/// is refused.
fn unpack(
    project: &Project,
    archive: &Path,
    name: &str,
    plan: &mut Plan,
) -> Result<PathBuf, String> {
    let staging = project
        .root()
        .join(crate::STATE_DIR)
        .join(STAGING)
        .join(crate::new_guid());
    let guard = std::sync::Arc::new(Staging(staging.clone()));
    let folder = staging.join(legal(stem(name)).0);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("not a readable ZIP ({e})"))?;
    if zip.len() > MAX_ENTRIES {
        return Err(format!("it holds more than {MAX_ENTRIES} entries"));
    }
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| format!("not a readable ZIP ({e})"))?;
        let label = PathBuf::from(format!("{}!{}", archive.display(), entry.name()));
        let Some(inner) = entry.enclosed_name() else {
            plan.skipped
                .push((label, "its path leaves the archive".into()));
            continue;
        };
        let mut out = folder.clone();
        for part in inner.components() {
            if let std::path::Component::Normal(part) = part {
                let part = part.to_string_lossy();
                out.push(names::sanitize(&part).unwrap_or_else(|| part.into_owned()));
            }
        }
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut target = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        // The sizes an archive claims can lie: count what really comes out.
        let left = MAX_UNPACKED - total;
        let written = std::io::copy(&mut (&mut entry).take(left + 1), &mut target)
            .map_err(|e| format!("{}: {e}", label.display()))?;
        total += written;
        if total > MAX_UNPACKED {
            return Err(format!(
                "it unpacks to more than {} GiB",
                MAX_UNPACKED / (1024 * 1024 * 1024)
            ));
        }
    }
    plan.staging.push(guard);
    Ok(folder)
}

/// `name` made legal, and whether it changed.
fn legal(name: &str) -> (String, bool) {
    match names::sanitize(name) {
        Some(fixed) => (fixed, true),
        None => (name.to_string(), false),
    }
}

/// Walks a dropped folder depth first in name order.
fn gather(
    dir: &Path,
    rel: &str,
    base: &Path,
    options: &Options,
    visited: &mut BTreeSet<PathBuf>,
    found: &mut Vec<(PathBuf, String, String, u64)>,
    plan: &mut Plan,
) -> Result<(), Error> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(Error::io(dir))?
        .flatten()
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if options.ignore.iter().any(|i| i == &name) {
            plan.skipped.push((path, "ignored".into()));
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            let Ok(target) = std::fs::canonicalize(&path) else {
                plan.skipped.push((path, "broken link".into()));
                continue;
            };
            if !target.starts_with(base) && !options.follow_links {
                plan.skipped
                    .push((path, "link leaves the dropped folder".into()));
                continue;
            }
        }
        let Ok(stat) = std::fs::metadata(&path) else {
            plan.skipped.push((path, "can't be read".into()));
            continue;
        };
        if stat.is_dir() {
            let real = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !visited.insert(real) {
                plan.skipped.push((path, "link loop".into()));
                continue;
            }
            let child = names::join(rel, &legal(&name).0);
            plan.folders.push(child.clone());
            gather(&path, &child, base, options, visited, found, plan)?;
        } else {
            found.push((path, rel.to_string(), name, stat.len()));
        }
    }
    Ok(())
}

/// Copies and imports `plan`'s items (see the module docs). Free space is
/// checked first: on failure nothing has been written.
pub fn run(
    project: &Project,
    plan: &Plan,
    options: &Options,
    progress: &mut dyn FnMut(&Progress),
    cancel: &AtomicBool,
) -> Result<Summary, Error> {
    if project.read_only() {
        return Err(Error::ReadOnly);
    }
    if let Some(available) = disk::free_space(project.root()) {
        if available < plan.bytes {
            return Err(Error::NoSpace {
                needed: plan.bytes,
                available,
            });
        }
    }
    let mut summary = Summary {
        skipped: plan.skipped.clone(),
        notes: plan.notes.clone(),
        ..Summary::default()
    };
    for folder in &plan.folders {
        let path = project.path(folder);
        std::fs::create_dir_all(&path).map_err(Error::io(path))?;
    }
    let mut report = Progress {
        stage: Stage::Copying,
        current: String::new(),
        items_done: 0,
        items: plan.items.len(),
        bytes_done: 0,
        bytes: plan.bytes,
    };
    let mut copied = Vec::new();
    for item in &plan.items {
        if cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            break;
        }
        report.current = item.dest.clone();
        progress(&report);
        match copy_in(project, item, options) {
            Ok(Copied::New) => copied.push(item.dest.clone()),
            Ok(Copied::Duplicate(existing)) => match options.duplicate {
                Duplicate::Skip => summary
                    .skipped
                    .push((item.source.clone(), format!("same as {existing}"))),
                _ => summary.referenced.push((item.source.clone(), existing)),
            },
            Err(err) => summary.failed.push((item.source.clone(), err.to_string())),
        }
        report.items_done += 1;
        report.bytes_done += item.size;
    }

    report.stage = Stage::Importing;
    report.items_done = 0;
    report.items = copied.len();
    for rel in &copied {
        report.current = rel.clone();
        progress(&report);
        let meta = if summary.cancelled || cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            project.library().get(rel)
        } else {
            match project.process(rel, cancel) {
                Ok(meta) => Some(meta),
                Err(err) => {
                    summary.failed.push((project.path(rel), err.to_string()));
                    None
                }
            }
        };
        if let Some(meta) = meta {
            summary.imported.push(Imported {
                path: rel.clone(),
                guid: meta.guid,
                kind: meta.kind,
                status: meta.status,
                messages: meta.messages,
            });
        }
        report.items_done += 1;
    }
    progress(&report);
    Ok(summary)
}

enum Copied {
    New,
    /// The bytes are already the asset at this path; nothing was copied.
    Duplicate(String),
}

/// Phase 1 for one item: copy (hashing on the way), then the sidecar.
fn copy_in(project: &Project, item: &Item, options: &Options) -> Result<Copied, Error> {
    let dest = project.path(&item.dest);
    let temp = disk::temp_beside(&dest);
    let copied = copy_hashing(&item.source, &temp);
    let (sha256, size, head) = match copied {
        Ok(done) => done,
        Err(err) => {
            let _ = std::fs::remove_file(&temp);
            return Err(Error::Io {
                path: item.source.clone(),
                source: err,
            });
        }
    };
    if options.duplicate != Duplicate::Copy {
        let same = project
            .library()
            .with_hash(&sha256)
            .into_iter()
            .find(|p| Some(p) != item.replaces.as_ref());
        if let Some(existing) = same {
            let _ = std::fs::remove_file(&temp);
            return Ok(Copied::Duplicate(existing));
        }
    }
    if let Err(err) = std::fs::rename(&temp, &dest) {
        let _ = std::fs::remove_file(&temp);
        return Err(Error::Io {
            path: dest,
            source: err,
        });
    }
    let modified = std::fs::metadata(&dest)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    project.remember_hash(&item.dest, sha256.clone(), size, modified);

    let detection = detect::detect(file_name(&item.dest), &head);
    let meta = match item
        .replaces
        .as_ref()
        .and_then(|p| project.library().get(p))
    {
        // Replace keeps the identity and settings (spec §6.8).
        Some(old) => AssetMeta {
            source: meta::Source { sha256, size },
            detected: detection.record(),
            status: Status::PendingImport,
            ..old
        },
        None => {
            let mut meta = AssetMeta::new(&detection, sha256, size);
            meta.original_name = item.original_name.clone();
            meta
        }
    };
    meta.save(&meta::sidecar(&dest))?;
    project.library().set(&item.dest, meta);
    Ok(Copied::New)
}

/// Copies `from` to `to`, returning the SHA-256, size and first bytes.
fn copy_hashing(from: &Path, to: &Path) -> std::io::Result<(String, u64, Vec<u8>)> {
    use sha2::Digest;
    let mut input = std::fs::File::open(from)?;
    let mut output = std::fs::File::create(to)?;
    let mut hasher = sha2::Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    let mut head = Vec::new();
    let mut size = 0u64;
    loop {
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        output.write_all(&buffer[..n])?;
        if head.len() < detect::HEAD {
            let want = (detect::HEAD - head.len()).min(n);
            head.extend_from_slice(&buffer[..want]);
        }
        size += n as u64;
    }
    output.sync_all()?;
    Ok((crate::hex(&hasher.finalize()), size, head))
}

/// Whether `name` is a file a drop or a reconcile leaves alone.
pub fn ignored(name: &str) -> bool {
    names::JUNK.contains(&name) || is_temp(name) || name.ends_with(names::SIDECAR)
}

#[cfg(test)]
mod tests;
