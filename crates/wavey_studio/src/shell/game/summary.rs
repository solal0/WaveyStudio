//! Save All, with the per-place report it leaves on screen: every loaded
//! place with unsaved changes, each through its own Ctrl+S path. A place
//! that was never opened in this window has no edits, so there is nothing
//! of it to write.

use gpui_kit::component::h_flex;
use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::launcher::ui::{self, Weight};
use crate::tokens;

use super::workspace::GameWorkspace;

/// One place's line in the report.
pub(crate) struct Row {
    label: String,
    state: State,
}

#[derive(Clone, PartialEq)]
enum State {
    Done(String),
    Failed(String),
    Skipped(String),
}

pub(crate) struct Summary {
    title: &'static str,
    rows: Vec<Row>,
}

impl GameWorkspace {
    /// File › Save All: every loaded place with unsaved changes, in order.
    pub(crate) fn save_all(&mut self, cx: &mut Context<Self>) {
        let mut rows = Vec::new();
        for (index, slot) in self.slots.iter().enumerate() {
            let label = slot.label.clone();
            let Some(shell) = slot.shell.clone() else {
                rows.push(Row {
                    label,
                    state: State::Skipped(t!("game-save-not-opened").into()),
                });
                continue;
            };
            if !self.dirty(&shell, cx) {
                rows.push(Row {
                    label,
                    state: State::Skipped(t!("game-save-no-changes").into()),
                });
                continue;
            }
            shell.update(cx, |shell, cx| shell.save(cx));
            let state = if self.dirty(&shell, cx) {
                State::Failed(t!("game-save-failed").into())
            } else {
                let file = self.slots[index].path.file_name().unwrap_or_default();
                State::Done(t!("game-save-done", file = file.to_string_lossy()))
            };
            rows.push(Row { label, state });
        }
        self.summary = Some(Summary {
            title: key!("game-save-all"),
            rows,
        });
        cx.notify();
    }

    pub(super) fn summary_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let summary = self.summary.as_ref()?;
        let rows = v_flex()
            .px(px(20.))
            .pb(px(14.))
            .gap(px(6.))
            .children(summary.rows.iter().map(row_view));
        let footer = vec![ui::button(
            "game-summary-close",
            t!("game-close"),
            Weight::Primary,
            false,
        )
        .on_click(cx.listener(|game, _, _, cx| {
            game.summary = None;
            cx.notify();
        }))
        .into_any_element()];
        let text = format!(
            "{} \u{b7} {}",
            self.manifest.name,
            tn!(summary.rows.len(), "game-places")
        );
        Some(
            div()
                .absolute()
                .inset_0()
                .child(ui::dialog(
                    520.,
                    ui::dialog_glyph("layers", ui::accent(), ui::wash()),
                    crate::i18n::text(summary.title),
                    text,
                    Some(rows.into_any_element()),
                    footer,
                ))
                .into_any_element(),
        )
    }
}

fn row_view(row: &Row) -> impl IntoElement {
    let (glyph, color, text) = match &row.state {
        State::Done(text) => ("check", ui::green(), text.clone()),
        State::Failed(text) => ("triangle-alert", ui::red(), text.clone()),
        State::Skipped(text) => ("minus", tokens::text3(), text.clone()),
    };
    h_flex()
        .gap(px(10.))
        .items_start()
        .child(
            div()
                .pt(px(2.))
                .text_color(color)
                .child(ui::icon(glyph, 13.)),
        )
        .child(
            v_flex()
                .min_w_0()
                .child(
                    ui::text(12.5, 17.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tokens::text())
                        .child(row.label.clone()),
                )
                .child(ui::text(11.5, 16.).text_color(tokens::text3()).child(text)),
        )
}
