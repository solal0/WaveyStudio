//! Home's flows: opening a Recent entry, a file, a new place or project.

use crate::home::{self, RecentPlace, Template};
use std::path::{Path, PathBuf};
use wavey_project::templates::Template as WaveyTemplate;

use super::*;

impl HomeWindow {
    pub(super) fn cancel_dialog(&mut self, cx: &mut Context<Self>) {
        self.serial += 1;
        self.dialog = None;
        cx.notify();
    }

    /// Opens `path` in the editor and closes Home, deferred a frame, so the
    /// dialog closing paints first and the blocking load doesn't run inside
    /// a click handler.
    pub(in crate::launcher) fn open_path_later(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.opening = true;
        self.dialog = Some(Dialog::Opening {
            name: file_name(&path),
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            // Long enough for the Opening dialog to be painted before the
            // load blocks this thread.
            cx.background_executor()
                .timer(std::time::Duration::from_millis(100))
                .await;
            let _ = this.update(cx, |this, cx| this.open_path(&path, cx));
        })
        .detach();
    }

    pub(super) fn open_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(boot) = self.boot.borrow_mut().take() else {
            self.opening = false;
            self.dialog = None;
            return;
        };
        match crate::open_editor(path, boot, cx) {
            Ok(()) => {
                let _ = self
                    .handle
                    .update(cx, |_, window, _| window.remove_window());
            }
            Err(failed) => {
                self.opening = false;
                let (message, mut boot) = *failed;
                // Game Settings was for this open only.
                boot.launch.configure = None;
                *self.boot.borrow_mut() = Some(boot);
                self.dialog = Some(Dialog::Error {
                    title: t!("launcher-open-failed", name = file_name(path)),
                    reason: message,
                });
                cx.notify();
            }
        }
    }

    pub(super) fn open_recent(&mut self, place: &RecentPlace, cx: &mut Context<Self>) {
        if self.opening {
            return;
        }
        self.open_path_later(place.path.clone(), cx);
    }

    pub(super) fn new_from_template(
        &mut self,
        template: crate::place_templates::PlaceTemplate,
        cx: &mut Context<Self>,
    ) {
        if std::mem::replace(&mut self.opening, true) {
            return;
        }
        let created = crate::place_templates::instantiate(&template, &home::untitled::dir());
        match created {
            Ok(path) => self.open_path_later(path, cx),
            Err(reason) => {
                self.opening = false;
                self.dialog = Some(Dialog::Error {
                    title: t!("launcher-create-place-failed").to_string(),
                    reason,
                });
                cx.notify();
            }
        }
    }

    pub(super) fn new_place(&mut self, template: Template, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.opening, true) {
            return;
        }
        let path = home::new_place_path(template);
        let created = template.create(&path).map(|()| path);
        match created {
            Ok(path) => self.open_path_later(path, cx),
            Err(reason) => {
                self.opening = false;
                self.dialog = Some(Dialog::Error {
                    title: t!("launcher-create-place-failed").to_string(),
                    reason,
                });
                cx.notify();
            }
        }
    }

    pub(super) fn new_loren_project(&mut self, cx: &mut Context<Self>) {
        // The folder picker is a desktop portal, which a nested test X
        // server doesn't have.
        if let Some(folder) = std::env::var_os(super::capture::FOLDER_VARIABLE) {
            return self.create_loren_in(Path::new(&folder), cx);
        }
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("launcher-loren-prompt").into()),
        });
        cx.spawn(async move |this, cx| {
            let picked = match picked.await {
                Ok(picked) => picked,
                Err(_) => return,
            };
            let _ = this.update(cx, |this, cx| match picked {
                Ok(Some(paths)) => {
                    if let Some(folder) = paths.into_iter().next() {
                        this.create_loren_in(&folder, cx);
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    this.dialog = Some(Dialog::Error {
                        title: t!("launcher-picker-failed").to_string(),
                        reason: format!("{err:#}"),
                    });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// wavey: New Project: asks for a folder, makes a Wavey project there
    /// (or in a new subfolder when it isn't empty) and opens its scene.
    pub(super) fn new_wavey_project(&mut self, template: WaveyTemplate, cx: &mut Context<Self>) {
        if let Some(folder) = std::env::var_os(super::capture::FOLDER_VARIABLE) {
            return self.create_wavey_in(Path::new(&folder), template, cx);
        }
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("waveyproject-prompt").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(picked) = picked.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| match picked {
                Ok(Some(paths)) => {
                    if let Some(folder) = paths.into_iter().next() {
                        this.create_wavey_in(&folder, template, cx);
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    this.dialog = Some(Dialog::Error {
                        title: t!("launcher-picker-failed").to_string(),
                        reason: format!("{err:#}"),
                    });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn create_wavey_in(&mut self, folder: &Path, template: WaveyTemplate, cx: &mut Context<Self>) {
        match create_wavey_project(folder, template) {
            Ok(scene) => self.open_path_later(scene, cx),
            Err(reason) => {
                self.dialog = Some(Dialog::Error {
                    title: t!("waveyproject-create-failed").to_string(),
                    reason,
                });
                cx.notify();
            }
        }
    }

    fn create_loren_in(&mut self, folder: &Path, cx: &mut Context<Self>) {
        match create_loren_project(folder) {
            Ok(place) => self.open_path_later(place, cx),
            Err(reason) => {
                self.dialog = Some(Dialog::Error {
                    title: t!("launcher-create-loren-failed").to_string(),
                    reason,
                });
                cx.notify();
            }
        }
    }

    pub(super) fn open_file(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("launcher-open-prompt").into()),
        });
        cx.spawn(async move |this, cx| {
            let picked = match picked.await {
                Ok(picked) => picked,
                Err(_) => return,
            };
            let _ = this.update(cx, |this, cx| match picked {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.open_path_later(path, cx);
                    }
                }
                Ok(None) => {}
                // No file chooser portal, or no session bus to reach one:
                // say so instead of a button that does nothing.
                Err(err) => {
                    this.dialog = Some(Dialog::Error {
                        title: t!("launcher-picker-failed").to_string(),
                        reason: format!("{err:#}"),
                    });
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

/// The picked folder itself when empty, else the first free `LorenGame`,
/// `LorenGame2`, ... inside it.
fn loren_target(picked: &Path) -> PathBuf {
    let empty = std::fs::read_dir(picked).is_ok_and(|mut entries| entries.next().is_none());
    if empty {
        return picked.to_path_buf();
    }
    let mut target = picked.join("LorenGame");
    let mut n = 2;
    while target.exists() {
        target = picked.join(format!("LorenGame{n}"));
        n += 1;
    }
    target
}

/// wavey: where a new project goes: `picked` itself when empty, else a
/// fresh `MyGame` (`MyGame2`, …) inside it.
fn wavey_target(picked: &Path) -> PathBuf {
    let empty = std::fs::read_dir(picked).is_ok_and(|mut entries| entries.next().is_none());
    if empty {
        return picked.to_path_buf();
    }
    (1..)
        .map(|n| match n {
            1 => picked.join("MyGame"),
            n => picked.join(format!("MyGame{n}")),
        })
        .find(|target| !target.exists())
        .expect("some name is free")
}

/// wavey: makes a Wavey project under `picked` (a Baseplate as its Main
/// scene) and returns that scene's file.
fn create_wavey_project(picked: &Path, template: WaveyTemplate) -> Result<PathBuf, String> {
    let target = wavey_target(picked);
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or("MyGame")
        .to_string();
    // Every template starts from the Baseplate place.
    let project =
        wavey_project::templates::create(&target, &name, template, Template::Baseplate.dom())
            .map_err(|e| e.to_string())?;
    Ok(project.entry_scene())
}

/// Scaffolds a Loren project under `picked` and returns its place file.
fn create_loren_project(picked: &Path) -> Result<PathBuf, String> {
    let target = loren_target(picked);
    let folder_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let name = if wavey_loren::names::validate_project_name(folder_name).is_ok() {
        folder_name.to_string()
    } else {
        "LorenGame".to_string()
    };
    let template = wavey_loren::template::template_dir()?;
    // Argon: Wavey Studio's live sync is its Argon client.
    wavey_loren::commands::init::write_scaffold(
        &template,
        &target,
        &name,
        wavey_loren::ctx::Tool::Argon,
    )?;
    wavey_loren::types::generate_types(&target, &Default::default())
        .map_err(|err| err.to_string())?;
    let mut dom = Template::Baseplate.dom();
    wavey_loren::place::apply_project(&mut dom, &target)?;
    let place = target.join(format!("{name}.rbxl"));
    crate::save::save(&dom, crate::save::Format::Binary, &place)?;
    Ok(place)
}

#[cfg(test)]
mod tests {
    // Not a glob: `gpui::test` would shadow the `#[test]` attribute.
    use super::{create_loren_project, create_wavey_project, loren_target, WaveyTemplate};
    use std::path::PathBuf;

    /// wavey: New Project in a non-empty folder makes `MyGame` inside it,
    /// with a Baseplate scene Studio can open.
    #[test]
    fn new_wavey_project_lands_in_a_fresh_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("other.txt"), "x").unwrap();
        let scene = create_wavey_project(dir.path(), WaveyTemplate::Baseplate).unwrap();
        assert_eq!(
            scene,
            dir.path().join("MyGame").join("scenes").join("Main.wavey")
        );
        let bytes = std::fs::read(&scene).unwrap();
        assert!(wavey_binary::wavey::is_wavey(&bytes));
        let again = create_wavey_project(dir.path(), WaveyTemplate::Baseplate).unwrap();
        assert!(again.starts_with(dir.path().join("MyGame2")));
        let empty = dir.path().join("Empty");
        std::fs::create_dir(&empty).unwrap();
        assert!(create_wavey_project(&empty, WaveyTemplate::Obby)
            .unwrap()
            .starts_with(&empty));
        let manifest =
            wavey_project::manifest::Manifest::load(&empty.join("wavey.project.json")).unwrap();
        assert_eq!(manifest.name, "Empty");
        let scene = std::fs::read(empty.join("scenes").join("Main.wavey")).unwrap();
        let dom = wavey_binary::deserialize(&scene).unwrap();
        let named = |name: &str| {
            let mut stack = dom.root_refs().to_vec();
            while let Some(r) = stack.pop() {
                let instance = dom.get(r).unwrap();
                if instance.name() == name {
                    return true;
                }
                stack.extend(instance.children().iter().copied());
            }
            false
        };
        assert!(named("Course") && named("Baseplate"));
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rbx-loren-home-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn empty_folder_becomes_the_project() {
        let dir = scratch("empty");
        assert_eq!(loren_target(&dir), dir);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn busy_folder_gets_the_first_free_loren_game() {
        let dir = scratch("busy");
        std::fs::create_dir(dir.join("LorenGame")).unwrap();
        assert_eq!(loren_target(&dir), dir.join("LorenGame2"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn creates_a_place_with_loren_in_it() {
        let dir = scratch("create");
        std::fs::write(dir.join("notes.txt"), "").unwrap();
        let place = create_loren_project(&dir).unwrap();
        assert_eq!(place, dir.join("LorenGame/LorenGame.rbxl"));
        assert!(dir.join("LorenGame/default.project.json").is_file());
        let dom = wavey_binary::deserialize(&std::fs::read(&place).unwrap()).unwrap();
        for name in [
            "LorenRuntime",
            "LorenServer",
            "LorenPackages",
            "Shared",
            "Client",
        ] {
            assert!(
                crate::explorer::find_by_name(&dom, name).is_some(),
                "{name}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
