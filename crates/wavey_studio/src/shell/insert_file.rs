//! Inserting `.rbxm`/`.rbxmx` model files, dropped on the window or picked
//! with Insert from File…. A file's roots go in as they are, read the way a
//! downloaded Toolbox model is and placed the way a Toolbox insert is, with
//! nothing uploaded, so it works offline.
//!
//! `RBX_STUDIO_INSERT_FILE=<path>` skips Insert from File…'s chooser: a
//! debugging aid for driving it where no chooser portal may answer.

use std::path::{Path, PathBuf};

use gpui_kit::{Context, PathPromptOptions};
use wavey_dom::{Ref, WeakDom};

use super::layout::Panel;
use super::Shell;
use crate::command_bar::Feedback;

const PICK_VARIABLE: &str = "RBX_STUDIO_INSERT_FILE";
/// wavey: Output's source for project imports.
pub(super) const SOURCE: &str = "Import";

/// Whether `path` names a model file, binary or XML. GPUI's file chooser has
/// no extension filter, so a pick is checked here too.
pub(super) fn is_model_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rbxm") || ext.eq_ignore_ascii_case("rbxmx"))
}

/// The instances the model file at `path` holds, as roots.
fn read(path: &Path) -> Result<WeakDom, String> {
    if !is_model_file(path) {
        return Err(t!("misc5-insert-not-model", path = path.display()));
    }
    let bytes = std::fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
    crate::mcp::read_model(&bytes, path)
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(|| "Model".into(), |s| s.to_string_lossy().into_owned())
}

impl Shell {
    /// Files dropped on the window: a repro opens its window, a model file
    /// is inserted, a place opens as File › Open does, and anything else
    /// goes to Import.
    pub(super) fn drop_files(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let mut models = Vec::new();
        let mut imports = Vec::new();
        let mut place = None;
        for path in paths.iter().cloned() {
            if crate::playtests::repro::is_repro(&path) {
                self.open_repro_window(path, cx);
            } else if is_model_file(&path) {
                models.push(path);
            } else if super::open_place::is_place_file(&path) {
                place.get_or_insert(path);
            } else {
                imports.push(path);
            }
        }
        if !models.is_empty() {
            self.insert_model_files(models, None, cx);
        }
        if !imports.is_empty() {
            // wavey: in a project, any file is accepted (spec §6).
            if crate::wavey::project::belongs(&self.path) {
                self.import_into_project(imports, cx);
            } else {
                self.import_files(imports, cx);
            }
        }
        if let Some(place) = place {
            self.request_open(place, cx);
        }
    }

    /// wavey: files dropped on a scene that belongs to a project: copied
    /// into its `assets/` folder and imported off the UI thread (spec §6).
    /// Every file is kept, whatever it is; Output says what each became and
    /// the `wavey://` reference to use. A 3D model is also placed in the
    /// scene, from the prefab its import made.
    pub(super) fn import_into_project(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.import_into_project_at(paths, "assets", None, cx);
    }

    /// [`Shell::import_into_project`] into the project folder `folder`;
    /// with `roblox`, the first file imported (or the same file already
    /// there) remembers that Roblox file as its origin, and when asked, the
    /// place's uses of it then name the project file.
    pub(super) fn import_into_project_at(
        &mut self,
        paths: Vec<PathBuf>,
        folder: &str,
        roblox: Option<(String, bool)>,
        cx: &mut Context<Self>,
    ) {
        let folder = folder.to_owned();
        let place = self.path.clone();
        let count = paths.len();
        self.output.push(
            SOURCE,
            Feedback::Output(tn!(count, "waveyproject-importing", count = count)),
        );
        // The Asset Manager's Project tab shows the progress and Cancel.
        let job = super::asset_manager::ImportJob::default();
        self.asset_manager.import = Some(job.clone());
        self.asset_manager.source = super::asset_manager::Source::Project;
        if !self.is_panel_showing(super::Panel::AssetManager) {
            self.set_panel_open(super::Panel::AssetManager, true, cx);
        }
        cx.notify();
        let (progress, cancel) = (job.progress.clone(), job.cancel.clone());
        let origin = roblox.clone();
        let work = cx.background_executor().spawn(async move {
            let open = crate::wavey::project::of_place(&place)
                .ok_or_else(|| t!("waveyproject-not-open").to_string())?;
            let mut tell = |p: &wavey_project::import::Progress| {
                *progress.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.clone());
            };
            let summary = open.import(&paths, &folder, &mut tell, &cancel)?;
            let prefabs = prefabs(open.project(), &summary);
            let first = summary.imported.first().map(|item| (item.path.clone(), item.guid.clone())).or_else(|| {
                let (_, existing) = summary.referenced.first()?;
                Some((existing.clone(), open.project().library().get(existing)?.guid))
            });
            if let (Some((origin, _)), Some((path, _))) = (&origin, &first) {
                let _ = open.with(|project| project.set_roblox_origin(path, Some(origin.as_str())));
            }
            let first = first.map(|(_, guid)| guid);
            Ok::<_, String>((summary, prefabs, first))
        });
        // Redraws the strip while the import runs.
        let ticking = job.clone();
        cx.spawn(async move |shell, cx| loop {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(200))
                .await;
            let running = shell.update(cx, |shell, cx| {
                let running = shell
                    .asset_manager
                    .import
                    .as_ref()
                    .is_some_and(|current| current.same(&ticking));
                if running {
                    cx.notify();
                }
                running
            });
            if !matches!(running, Ok(true)) {
                break;
            }
        })
        .detach();
        cx.spawn(async move |shell, cx| {
            let result = work.await;
            let _ = shell.update(cx, |shell, cx| {
                if shell
                    .asset_manager
                    .import
                    .as_ref()
                    .is_some_and(|current| current.same(&job))
                {
                    shell.asset_manager.import = None;
                }
                match result {
                    Ok((summary, prefabs, first)) => {
                        shell.imported_into_project(summary);
                        if let (Some((id, true)), Some(guid)) = (roblox, first) {
                            let uri = wavey_assets::project::uri(&guid, None);
                            let count = shell.repoint_roblox_uses(&id, &uri, cx);
                            shell.output.push(
                                SOURCE,
                                Feedback::Output(tn!(count, "wavey-assets-roblox-repointed", count = count, id = id, uri = uri)),
                            );
                        }
                        shell.insert_prefabs(prefabs, cx);
                        shell.refresh_project_files(cx);
                    }
                    Err(err) => shell.output.push(
                        SOURCE,
                        Feedback::Error(t!("waveyproject-import-failed", error = err)),
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn imported_into_project(&mut self, summary: wavey_project::import::Summary) {
        if summary.cancelled {
            self.output.push(
                SOURCE,
                Feedback::Warning(t!("waveyproject-cancelled").to_owned()),
            );
        }
        for item in &summary.imported {
            let uri = wavey_assets::project::uri(&item.guid, None);
            let line = t!(
                "waveyproject-imported",
                path = item.path,
                kind = item.kind.name(),
                uri = uri
            );
            let failed = item.status == wavey_project::meta::Status::ImportFailed;
            self.output.push(
                SOURCE,
                if failed {
                    Feedback::Warning(line)
                } else {
                    Feedback::Output(line)
                },
            );
            for message in &item.messages {
                self.output
                    .push_warning(&format!("{}: {message}", item.path));
            }
        }
        for (source, existing) in &summary.referenced {
            self.output.push(
                SOURCE,
                Feedback::Output(t!(
                    "waveyproject-already-there",
                    file = source.display(),
                    path = existing
                )),
            );
        }
        for (source, why) in summary.skipped.iter().chain(&summary.failed) {
            self.output.push_warning(&t!(
                "waveyproject-not-imported",
                file = source.display(),
                why = why
            ));
        }
        for (source, note) in &summary.notes {
            self.output
                .push_warning(&format!("{}: {note}", source.display()));
        }
    }

    /// Places imported 3D models where a Toolbox insert lands, as one undo
    /// step.
    pub(super) fn insert_prefabs(
        &mut self,
        prefabs: Vec<(String, WeakDom)>,
        cx: &mut Context<Self>,
    ) {
        if prefabs.is_empty() {
            return;
        }
        let name = prefabs
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let contents: Vec<&WeakDom> = prefabs.iter().map(|(_, dom)| dom).collect();
        match self.insert_contents(&contents, &name, None, true, cx) {
            Ok(_) => self.output.push(
                t!("misc5-insert-source"),
                Feedback::Output(t!("misc5-insert-done", name = name)),
            ),
            Err(err) => self.insert_failed(err, cx),
        }
    }

    /// Insert from File…: asks for model files, then inserts them under
    /// `parent` (see [`Shell::insert_model_files`]).
    pub(crate) fn insert_from_file(&mut self, parent: Option<Ref>, cx: &mut Context<Self>) {
        if let Some(path) = std::env::var_os(PICK_VARIABLE) {
            return self.insert_model_files(vec![PathBuf::from(path)], parent, cx);
        }
        let prompt = crate::file_picker::prompt_for_paths(cx, PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(t!("misc5-insert-prompt").into()),
        });
        cx.spawn(async move |shell, cx| {
            let Ok(picked) = prompt.await else {
                return;
            };
            let _ = shell.update(cx, |shell, cx| match picked {
                Ok(Some(paths)) => shell.insert_model_files(paths, parent, cx),
                Ok(None) => {}
                Err(err) => shell
                    .insert_failed(t!("misc5-insert-no-dialog", error = format!("{err:#}")), cx),
            });
        })
        .detach();
    }

    /// Inserts every readable file of `paths` as one undo step: under
    /// `parent` when it still exists, otherwise where a Toolbox insert
    /// lands. A file that can't be read is named in Output, the rest still
    /// go in.
    pub(super) fn insert_model_files(
        &mut self,
        paths: Vec<PathBuf>,
        parent: Option<Ref>,
        cx: &mut Context<Self>,
    ) {
        let mut contents = Vec::new();
        let mut names = Vec::new();
        for path in &paths {
            match read(path) {
                Ok(dom) => {
                    contents.push(dom);
                    names.push(stem(path));
                }
                Err(err) => self.insert_failed(err, cx),
            }
        }
        let name = match names.as_slice() {
            [] => return,
            [only] => only.clone(),
            _ => names.join(", "),
        };
        let parent = parent.filter(|&parent| self.dom.get(parent).is_some());
        let contents: Vec<&WeakDom> = contents.iter().collect();
        match self.insert_contents(&contents, &name, parent, true, cx) {
            Ok(_) => self.output.push(
                t!("misc5-insert-source"),
                Feedback::Output(t!("misc5-insert-done", name = name)),
            ),
            Err(err) => self.insert_failed(err, cx),
        }
    }

    fn insert_failed(&mut self, message: String, cx: &mut Context<Self>) {
        self.output
            .push(t!("misc5-insert-source"), Feedback::Error(message));
        self.reveal_output(cx);
    }

    /// Brings the Output dock forward, so an error from a drop or a picker
    /// is seen even in a layout that had Output shut.
    pub(super) fn reveal_output(&mut self, cx: &mut Context<Self>) {
        if !self.is_panel_showing(Panel::Output) {
            self.set_panel_open(Panel::Output, true, cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
#[path = "insert_file/tests.rs"]
mod tests;

/// wavey: the prefab of every 3D model `summary` imported, with its name.
fn prefabs(
    project: &wavey_project::Project,
    summary: &wavey_project::import::Summary,
) -> Vec<(String, WeakDom)> {
    summary
        .imported
        .iter()
        .filter(|item| {
            item.kind == wavey_project::Kind::Model
                && item.status == wavey_project::meta::Status::Ok
        })
        .filter_map(|item| prefab(project, &item.guid, &item.path))
        .collect()
}

/// wavey: the prefab an imported 3D model's import made, named after
/// its file.
pub(super) fn prefab(
    project: &wavey_project::Project,
    guid: &str,
    path: &str,
) -> Option<(String, WeakDom)> {
    use wavey_project::Content;
    let bytes = project
        .library()
        .read(guid, Some(wavey_project::model::PREFAB))
        .ok()?;
    let dom = wavey_binary::deserialize(&bytes).ok()?;
    Some((stem(Path::new(path)), dom))
}
