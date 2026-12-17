//! wavey: an action that needs a Wavey project, asked for in a place that
//! isn't one, offers to make the place one (Turn into project) or to leave
//! it (Cancel), instead of only refusing. Turning it into a project makes a
//! project folder beside the place, saves the scene into it, and then runs
//! the action that asked.

use std::path::{Path, PathBuf};

use gpui_kit::*;

use super::Shell;
use crate::launcher::ui::{self, Weight};

/// The action to run once the project exists.
type Retry = Box<dyn FnOnce(&mut Shell, &mut Context<Shell>)>;

pub(super) struct ProjectPrompt {
    /// What asked, as the user would name it ("Import", "Build").
    action: SharedString,
    retry: Option<Retry>,
    /// Why the last Turn into project failed.
    error: Option<String>,
}

/// Where `place`'s project goes: a folder named after it beside it, or
/// `<name> 2`, `<name> 3`… when that one is taken by something non-empty.
pub(super) fn project_dir_for(place: &Path) -> PathBuf {
    let parent = place.parent().unwrap_or(Path::new("."));
    let stem = place
        .file_stem()
        .map_or_else(|| "Project".to_owned(), |s| s.to_string_lossy().into_owned());
    let usable = |dir: &Path| {
        !dir.exists() || std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
    };
    let mut dir = parent.join(&stem);
    let mut n = 2;
    while !usable(&dir) {
        dir = parent.join(format!("{stem} {n}"));
        n += 1;
    }
    dir
}

impl Shell {
    /// Whether the place is in a Wavey project. When it isn't, asks to
    /// make it one, naming `action`, and runs `retry` once it is.
    pub(super) fn require_project(
        &mut self,
        action: impl Into<SharedString>,
        retry: impl FnOnce(&mut Shell, &mut Context<Shell>) + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        if crate::wavey::project::belongs(&self.path) {
            return true;
        }
        self.project_prompt = Some(ProjectPrompt {
            action: action.into(),
            retry: Some(Box::new(retry)),
            error: None,
        });
        cx.notify();
        false
    }

    fn turn_into_project(&mut self, cx: &mut Context<Self>) {
        let dir = project_dir_for(&self.path);
        let name = dir
            .file_name()
            .map_or_else(|| "Project".to_owned(), |n| n.to_string_lossy().into_owned());
        let made = wavey_project::Project::create(&dir, &name, &[])
            .map_err(|err| err.to_string())
            .and_then(|_| self.save_as(&dir.join("scenes").join("Main.wavey"), cx));
        match made {
            Ok(()) => {
                let retry = self.project_prompt.take().and_then(|prompt| prompt.retry);
                self.refresh_project_files(cx);
                if let Some(retry) = retry {
                    retry(self, cx);
                }
            }
            Err(err) => {
                if let Some(prompt) = self.project_prompt.as_mut() {
                    prompt.error = Some(err);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn project_prompt_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let prompt = self.project_prompt.as_ref()?;
        let dir = project_dir_for(&self.path);
        let mut body = t!(
            "wavey-project-prompt-body",
            action = prompt.action.clone(),
            path = dir.display().to_string()
        );
        if let Some(err) = &prompt.error {
            body = format!("{body}\n\n{}", t!("wavey-project-prompt-failed", error = err.clone()));
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .child(ui::dialog(
                    480.,
                    ui::dialog_glyph("folder-open", ui::accent(), ui::wash()),
                    t!("wavey-project-prompt-title"),
                    body,
                    None,
                    vec![
                        ui::button("project-prompt-cancel", t!("wavey-project-prompt-cancel"), Weight::Secondary, false)
                            .on_click(cx.listener(|shell, _, _, cx| {
                                shell.project_prompt = None;
                                cx.notify();
                            }))
                            .into_any_element(),
                        ui::button("project-prompt-turn", t!("wavey-project-prompt-turn"), Weight::Primary, false)
                            .on_click(cx.listener(|shell, _, _, cx| shell.turn_into_project(cx)))
                            .into_any_element(),
                    ],
                ))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::project_dir_for;

    #[test]
    fn a_project_goes_beside_the_place_and_never_into_a_full_folder() {
        let root = std::env::temp_dir().join(format!("wavey-project-dir-{}", std::process::id()));
        let place = root.join("Obby.rbxl");
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(project_dir_for(&place), root.join("Obby"));
        std::fs::create_dir_all(root.join("Obby")).unwrap();
        assert_eq!(project_dir_for(&place), root.join("Obby"), "an empty folder is fine");
        std::fs::write(root.join("Obby").join("notes.txt"), b"x").unwrap();
        assert_eq!(project_dir_for(&place), root.join("Obby 2"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
