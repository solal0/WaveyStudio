//! Save and Cancel: the edits land in the place as one undo step.

use gpui_kit::*;

use super::model::{self, LocalDraft};
use super::{GameSettingsWindow, Notice};

impl GameSettingsWindow {
    /// Writes the edits to the place as one undo step.
    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        if !self.invalid.is_empty() || !self.project_invalid.is_empty() {
            return;
        }
        if let Some(project) = self.project.as_mut().filter(|p| p.is_dirty()) {
            self.notice = Some(match project.save() {
                Ok(()) => Notice {
                    ok: true,
                    text: t!("wavey-gs-build-saved").to_string(),
                },
                Err(why) => Notice {
                    ok: false,
                    text: why,
                },
            });
        }
        let mut wrote_local = false;
        if self.local.is_dirty() {
            let writes = self.local.writes();
            let (wrote, reread) = self.shell.update(cx, |shell, cx| {
                let wrote = !writes.is_empty();
                if wrote {
                    shell.push_history();
                    for (field, value) in writes {
                        // A service the place lacks (VoiceChatService, say)
                        // is created, in the same undo step.
                        let target = model::service(&shell.dom, field.class).unwrap_or_else(|| {
                            shell.dom.new_instance(field.class, field.class, None)
                        });
                        let property = field.property;
                        if let Err(e) = shell.dom.set_property(target, property, value) {
                            shell.output.push_warning(&t!(
                                "gamesettings3-set-failed",
                                property = property,
                                error = e
                            ));
                        }
                    }
                    let changes = shell.dom.take_changes();
                    shell.reflect_changes(&changes, cx);
                    shell.record_history_change(changes);
                }
                (wrote, LocalDraft::read(&shell.dom, &shell.database))
            });
            self.local = reread;
            wrote_local = wrote;
        }
        self.reseed = true;
        if wrote_local {
            self.notice = Some(Notice {
                ok: true,
                text: t!("gamesettings3-saved-place").to_string(),
            });
        }
        cx.notify();
    }

    /// Drops every edit and refills the inputs.
    pub(super) fn revert(&mut self, cx: &mut Context<Self>) {
        let local = {
            let s = self.shell.read(cx);
            LocalDraft::read(&s.dom, &s.database)
        };
        self.local = local;
        self.invalid.clear();
        if let Some(project) = &mut self.project {
            project.revert();
        }
        self.notice = None;
        self.reseed = true;
        cx.notify();
    }
}
