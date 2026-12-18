//! wavey: the project a scene belongs to (spec §5).
//!
//! A scene inside a folder holding `wavey.project.json` belongs to that
//! project. It is opened once per process, the first time anything asks
//! ([`of_place`]; [`warm`] asks on a background thread when the scene
//! opens). Opening reconciles its assets, mounts them so `wavey://`
//! references resolve everywhere (viewport, sounds, physics), and starts a
//! watcher that reconciles again after files change under its asset roots
//! (spec §5.3 External edits). Play hands the project to scripts as the
//! `Wavey` service's files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use wavey_project::import::{self, Options, Progress, Summary};
use wavey_project::{Project, Reconciled};

/// An open project, its assets mounted while it lives.
pub(crate) struct Open {
    project: Project,
    /// One writer at a time: an import and a reconcile never interleave.
    busy: Mutex<()>,
    _mount: wavey_assets::project::Mount,
    _watcher: Option<RecommendedWatcher>,
}

impl Open {
    pub(crate) fn project(&self) -> &Project {
        &self.project
    }

    /// Copies and imports `paths` into `dest` (a folder in an asset root),
    /// telling `progress` as it goes. `cancel` stops it: what was copied
    /// stays, waiting to be imported (see [`Open::retry`]).
    pub(crate) fn import(
        &self,
        paths: &[PathBuf],
        dest: &str,
        progress: &mut dyn FnMut(&Progress),
        cancel: &AtomicBool,
    ) -> Result<Summary, String> {
        self.import_with(paths, dest, Options::new(), progress, cancel)
    }

    /// [`Open::import`], but a file whose bytes are already in the project
    /// is not copied again: the summary names the asset that holds them
    /// (`Summary::referenced`). Import 3D and Free kits use it, so importing
    /// the same model twice reuses its meshes.
    pub(crate) fn import_once(&self, paths: &[PathBuf], dest: &str) -> Result<Summary, String> {
        let options = Options {
            duplicate: import::Duplicate::Reference,
            ..Options::new()
        };
        self.import_with(paths, dest, options, &mut |_| {}, &AtomicBool::new(false))
    }

    fn import_with(
        &self,
        paths: &[PathBuf],
        dest: &str,
        options: Options,
        progress: &mut dyn FnMut(&Progress),
        cancel: &AtomicBool,
    ) -> Result<Summary, String> {
        let _busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        let plan = import::plan(&self.project, paths, dest, &options).map_err(|e| e.to_string())?;
        import::run(&self.project, &plan, &options, progress, cancel).map_err(|e| e.to_string())
    }

    /// Runs `op` on the project, never beside an import or a reconcile.
    pub(crate) fn with<T>(
        &self,
        op: impl FnOnce(&Project) -> Result<T, wavey_project::Error>,
    ) -> Result<T, String> {
        let _busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        op(&self.project).map_err(|e| e.to_string())
    }

    /// Imports `rel` again: Resume after a cancel, Retry after a failure.
    pub(crate) fn retry(&self, rel: &str) -> Result<wavey_project::meta::Status, String> {
        let _busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        self.project
            .process(rel, &AtomicBool::new(false))
            .map(|meta| meta.status)
            .map_err(|e| e.to_string())
    }

    fn reconcile(&self) -> Reconciled {
        let _busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        self.project.reconcile(&AtomicBool::new(false))
    }
}

static OPEN: LazyLock<Mutex<HashMap<PathBuf, Arc<Open>>>> = LazyLock::new(Mutex::default);
/// Held while a project opens, so two asks never open it twice.
static OPENING: Mutex<()> = Mutex::new(());

/// Whether `place` sits inside a project. Cheap: looks for the manifest.
pub(crate) fn belongs(place: &Path) -> bool {
    Project::find(place).is_some()
}

/// wavey: whether `place`'s project hides Roblox assets (Game Settings ›
/// Build). Reads only the manifest.
pub(crate) fn hides_roblox_assets(place: &Path) -> bool {
    Project::find(place)
        .and_then(|root| wavey_project::manifest::Manifest::load(&root.join(wavey_project::MANIFEST)).ok())
        .is_some_and(|m| m.hides_roblox_assets())
}

/// The project `place` belongs to, opening it on the first ask. That first
/// ask hashes the project's files: off the UI thread, or after [`warm`].
pub(crate) fn of_place(place: &Path) -> Option<Arc<Open>> {
    let root = Project::find(place)?;
    if let Some(open) = cached(&root) {
        return Some(open);
    }
    let _opening = OPENING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(open) = cached(&root) {
        return Some(open);
    }
    let (project, report) = match Project::open(&root) {
        Ok(opened) => opened,
        Err(err) => {
            crate::activity::info(format!("Project {} did not open: {err}", root.display()));
            return None;
        }
    };
    log("opened", &root, &report);
    let mount = wavey_assets::project::mount(project.content());
    let (changes, changed) = mpsc::channel::<()>();
    let watcher = watch(&project, changes);
    let open = Arc::new(Open {
        project,
        busy: Mutex::new(()),
        _mount: mount,
        _watcher: watcher,
    });
    let weak = Arc::downgrade(&open);
    std::thread::Builder::new()
        .name("wavey-project-watch".into())
        .spawn(move || settle(changed, weak))
        .ok();
    OPEN.lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(root, open.clone());
    Some(open)
}

fn cached(root: &Path) -> Option<Arc<Open>> {
    OPEN.lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(root)
        .cloned()
}

/// Opens `place`'s project on a background thread, if it has one.
pub(crate) fn warm(place: &Path) {
    if !belongs(place) {
        return;
    }
    let place = place.to_path_buf();
    std::thread::Builder::new()
        .name("wavey-project-open".into())
        .spawn(move || {
            of_place(&place);
        })
        .ok();
}

/// Watches every asset root; a change that isn't a sidecar, a temporary
/// file or generated state pings `changes`.
fn watch(project: &Project, changes: mpsc::Sender<()>) -> Option<RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(event) = res else {
            return;
        };
        let relevant = event.paths.iter().any(|path| {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            !import::ignored(&name)
                && !path
                    .components()
                    .any(|c| c.as_os_str() == std::ffi::OsStr::new(wavey_project::STATE_DIR))
        });
        if relevant {
            let _ = changes.send(());
        }
    })
    .ok()?;
    for root in &project.manifest().asset_roots {
        let dir = project.path(root);
        if dir.is_dir() {
            let _ = watcher.watch(&dir, RecursiveMode::Recursive);
        }
    }
    Some(watcher)
}

/// Reconciles once the files have been quiet for a moment.
fn settle(changed: mpsc::Receiver<()>, open: std::sync::Weak<Open>) {
    while changed.recv().is_ok() {
        while changed.recv_timeout(Duration::from_millis(400)).is_ok() {}
        let Some(open) = open.upgrade() else {
            return;
        };
        let report = open.reconcile();
        log("updated", open.project.root(), &report);
    }
}

fn log(what: &str, root: &Path, report: &Reconciled) {
    if *report == Reconciled::default() {
        if what == "opened" {
            crate::activity::info(format!("Project {} opened", root.display()));
        }
        return;
    }
    crate::activity::info(format!(
        "Project {} {what}: {} added, {} reimported, {} missing, {} failed, {} errors",
        root.display(),
        report.added.len(),
        report.reimported.len(),
        report.missing.len(),
        report.failed.len(),
        report.errors.len(),
    ));
    for (path, why) in &report.failed {
        crate::activity::info(format!("  {path}: {why}"));
    }
    for error in &report.errors {
        crate::activity::info(format!("  {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_in_a_project_mounts_its_assets() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Game");
        Project::create(&root, "Game", b"<wavey!>").unwrap();
        std::fs::write(root.join("data/level.bin"), [4u8, 2]).unwrap();
        let scene = root.join("scenes/Main.wavey");
        assert!(belongs(&scene));
        let open = of_place(&scene).unwrap();
        let entry = open.project().content().find("data/level.bin").unwrap();
        assert_eq!(
            wavey_assets::project::read(&entry.guid, None)
                .unwrap()
                .unwrap(),
            vec![4, 2]
        );
        // Asking again gives the same open project.
        assert!(Arc::ptr_eq(&open, &of_place(&scene).unwrap()));
        assert!(!belongs(dir.path()));
    }

    #[test]
    fn drops_import_into_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Game");
        Project::create(&root, "Game", b"<wavey!>").unwrap();
        let outside = dir.path().join("level.xyz");
        std::fs::write(&outside, b"anything at all").unwrap();
        let open = of_place(&root.join("scenes/Main.wavey")).unwrap();
        let summary = open
            .import(&[outside], "assets", &mut |_| {}, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(summary.imported[0].path, "assets/level.xyz");
        let guid = &summary.imported[0].guid;
        assert_eq!(
            wavey_assets::project::read(guid, None).unwrap().unwrap(),
            b"anything at all"
        );
    }
}
