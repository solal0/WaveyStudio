//! Freeze Rotation from the Explorer's menu: each selected model, block
//! and ball baked in place (see `crate::freeze`) as one undo step. A turned
//! `MeshPart` needed its bake uploaded to Roblox as a new mesh; Wavey never
//! uploads, so those are left out.

use gpui_kit::*;
use wavey_dom::{Ref, WeakDom};
use wavey_reflection::ReflectionDatabase;

use crate::command_bar::Feedback;
use crate::freeze::{self, Route};

use super::Shell;

const SOURCE: &str = key!("freeze-source");

/// Whether any of `selected` can be frozen here.
pub(super) fn has_freezable(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    selected: &[Ref],
) -> bool {
    selected
        .iter()
        .any(|&target| freeze::route(dom, database, target) == Some(Route::Local))
}

impl Shell {
    /// Every selected instance that can be frozen: models, blocks and balls
    /// Every selected instance that can be frozen in place, as one undo
    /// step.
    pub(super) fn freeze_selected(&mut self, cx: &mut Context<Self>) {
        let local: Vec<Ref> = self
            .selected_all()
            .iter()
            .copied()
            .filter(|&target| {
                freeze::route(&self.dom, &self.database, target) == Some(Route::Local)
            })
            .collect();
        if !local.is_empty() {
            self.freeze_in_place(&local, cx);
        }
        cx.notify();
    }

    fn freeze_in_place(&mut self, targets: &[Ref], cx: &mut Context<Self>) {
        self.push_history();
        let mut lines = Vec::new();
        for &target in targets {
            let name = self
                .dom
                .get(target)
                .map(|i| i.name().to_string())
                .unwrap_or_default();
            match freeze::freeze_local(&mut self.dom, &self.database, target) {
                Ok(notes) => {
                    lines.push(Ok(t!("freeze-done", name = name)));
                    lines.extend(notes.into_iter().map(Err));
                }
                Err(err) => lines.push(Err(err)),
            }
        }
        let changes = self.dom.take_changes();
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        for line in lines {
            match line {
                Ok(done) => self.report(Ok(done), cx),
                Err(note) => self
                    .output
                    .push(crate::i18n::text(SOURCE), Feedback::Warning(note)),
            }
        }
    }

    fn report(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        let feedback = match result {
            Ok(message) => Feedback::Output(message),
            Err(message) => Feedback::Error(message),
        };
        self.output
            .push(crate::i18n::text(SOURCE), feedback.clone());
        self.command_bar.set_feedback(feedback);
        cx.notify();
    }
}

/// A downloaded `.rbxm`/`.rbxmx`.
pub(super) fn read_model(model: &[u8]) -> Result<WeakDom, String> {
    if wavey_xml::is_xml(model) {
        let text = std::str::from_utf8(model).map_err(|err| err.to_string())?;
        wavey_xml::deserialize(text).map_err(|err| err.to_string())
    } else {
        wavey_binary::deserialize(model).map_err(|err| err.to_string())
    }
}
