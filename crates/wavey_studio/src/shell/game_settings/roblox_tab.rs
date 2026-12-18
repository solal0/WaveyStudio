//! wavey: Game Settings › Roblox content: what of Roblox's this game uses,
//! the terms that come with it, and ways to make each file the game's own.
//! Shown while builds can include Roblox's files: Hide Roblox assets off,
//! or a project file copied from one of Roblox's.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::shell::asset_manager::actions::{roblox_uses, RobloxUse};

use super::super::settings_window::kit;
use super::build_tab::Flag;
use super::{tokens, GameSettingsWindow};

/// Roblox's Terms of Use.
const TERMS_URL: &str = "https://en.help.roblox.com/hc/en-us/articles/115004647846-Roblox-Terms-of-Use";

/// A project file copied from Roblox: its path and the Roblox file.
pub(super) type Copy = (String, String);

impl GameSettingsWindow {
    /// Whether the page shows (see the module's comment).
    pub(super) fn shows_roblox_tab(&self) -> bool {
        self.project
            .as_ref()
            .is_some_and(|p| !Flag::HideRobloxAssets.get(&p.edit) || !self.roblox_copies.is_empty())
    }

    /// The project's copies of Roblox files, read again off the UI thread.
    pub(super) fn refresh_roblox_copies(&mut self, cx: &mut Context<Self>) {
        let place = self.shell.read(cx).path.clone();
        cx.spawn(async move |this, cx| {
            let copies = cx
                .background_spawn(async move {
                    let Some(open) = crate::wavey::project::of_place(&place) else {
                        return Vec::new();
                    };
                    let mut copies: Vec<Copy> = open
                        .project()
                        .library()
                        .records()
                        .into_iter()
                        .filter_map(|(path, meta)| Some((path, meta.roblox_origin()?.to_owned())))
                        .collect();
                    copies.sort();
                    copies
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.roblox_copies = copies;
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs `op` on the editor, then reads the copies again.
    fn on_shell(&self, op: impl Fn(&mut crate::shell::Shell, &mut Context<crate::shell::Shell>) + 'static, cx: &mut Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let shell = self.shell.clone();
        let this = cx.entity().downgrade();
        move |_, _, cx| {
            shell.update(cx, |shell, cx| op(shell, cx));
            let _ = this.update(cx, |this, cx| this.refresh_roblox_copies(cx));
        }
    }

    /// The terms: what Roblox's files are for, the link, and the box.
    pub(super) fn roblox_terms_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(project) = &self.project else {
            return Vec::new();
        };
        let accepted = Flag::RobloxTerms.get(&project.edit);
        let text = |s: &'static str| {
            kit::text(12.5, 18.)
                .text_color(tokens::text())
                .whitespace_normal()
                .child(s)
        };
        vec![
            v_flex()
                .px(px(14.))
                .py(px(12.))
                .gap(px(8.))
                .child(text(t!("wavey-gs-roblox-intro")))
                .child(text(t!("wavey-gs-roblox-allowed")))
                .child(
                    h_flex().child(
                        kit::secondary_button("gs-roblox-terms", "external-link", t!("wavey-gs-roblox-terms-link"))
                            .on_click(|_, _, cx| cx.open_url(TERMS_URL)),
                    ),
                )
                .into_any_element(),
            h_flex()
                .id("gs-roblox-accept-row")
                .px(px(14.))
                .py(px(12.))
                .gap(px(10.))
                .items_start()
                .border_t_1()
                .border_color(tokens::border())
                .child(crate::shell::rows::checkbox(
                    "gs-roblox-accept",
                    accepted,
                    cx.listener(move |this, _, _, cx| {
                        if let Some(project) = &mut this.project {
                            Flag::RobloxTerms.set(&mut project.edit, !accepted);
                            this.notice = None;
                            cx.notify();
                        }
                    }),
                ))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(kit::text(12.5, 18.).child(t!("wavey-gs-roblox-accept")))
                        .child(
                            kit::text(11.5, 16.)
                                .text_color(tokens::text2())
                                .whitespace_normal()
                                .child(t!("wavey-gs-roblox-accept-describe")),
                        ),
                )
                .into_any_element(),
        ]
    }

    /// Each Roblox file the place names and each copy of one in the
    /// project, with what can be done about it.
    pub(super) fn roblox_file_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let uses: Vec<RobloxUse> = roblox_uses(&self.shell.read(cx).dom);
        let mut rows = Vec::new();
        if !uses.is_empty() {
            rows.push(
                h_flex()
                    .px(px(14.))
                    .py(px(10.))
                    .gap(px(10.))
                    .items_center()
                    .child(
                        kit::text(12., 16.)
                            .flex_1()
                            .text_color(tokens::text2())
                            .child(t!("wavey-gs-roblox-count", count = uses.len())),
                    )
                    .child(
                        kit::secondary_button("gs-roblox-all", "package-plus", t!("wavey-gs-roblox-convert-all"))
                            .on_click(self.on_shell(|shell, cx| shell.convert_all_roblox(cx), cx)),
                    )
                    .into_any_element(),
            );
        }
        for (i, use_) in uses.iter().enumerate() {
            let (convert, remove) = (use_.uri.clone(), use_.uri.clone());
            rows.push(file_row(
                ("gs-roblox-use", i),
                use_.name.clone(),
                format!("{} \u{00b7} {}", use_.uri, tn!(use_.uses, "wavey-gs-roblox-uses", count = use_.uses)),
                vec![
                    kit::secondary_button(("gs-roblox-convert", i), "package-plus", t!("wavey-assets-make-wavey"))
                        .on_click(self.on_shell(
                            move |shell, cx| shell.save_roblox_asset(convert.clone(), "assets".into(), true, cx),
                            cx,
                        ))
                        .into_any_element(),
                    kit::secondary_button(("gs-roblox-remove", i), "trash-2", t!("wavey-gs-roblox-remove"))
                        .on_click(self.on_shell(
                            move |shell, cx| {
                                shell.repoint_roblox_uses(&remove, "", cx);
                            },
                            cx,
                        ))
                        .into_any_element(),
                ],
            ));
        }
        for (i, (path, origin)) in self.roblox_copies.iter().enumerate() {
            let (replace, delete) = (path.clone(), path.clone());
            rows.push(file_row(
                ("gs-roblox-copy", i),
                path.clone(),
                t!("wavey-gs-roblox-copied", origin = origin.clone()),
                vec![
                    kit::secondary_button(("gs-roblox-replace", i), "replace", t!("wavey-gs-roblox-replace"))
                        .on_click(self.on_shell(move |shell, cx| shell.replace_asset(replace.clone(), cx), cx))
                        .into_any_element(),
                    kit::secondary_button(("gs-roblox-delete", i), "trash-2", t!("wavey-gs-roblox-delete"))
                        .on_click(self.on_shell(move |shell, cx| shell.delete_asset(delete.clone(), cx), cx))
                        .into_any_element(),
                ],
            ));
        }
        if rows.is_empty() {
            rows.push(
                kit::text(12., 16.)
                    .px(px(14.))
                    .py(px(12.))
                    .text_color(tokens::text2())
                    .child(t!("wavey-gs-roblox-none-named"))
                    .into_any_element(),
            );
        }
        rows
    }
}

/// One file: its name over what it is, then its buttons.
fn file_row(id: impl Into<ElementId>, name: String, detail: String, buttons: Vec<AnyElement>) -> AnyElement {
    h_flex()
        .id(id.into())
        .px(px(14.))
        .py(px(8.))
        .gap(px(10.))
        .items_center()
        .border_t_1()
        .border_color(tokens::border())
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(kit::text(12.5, 18.).overflow_hidden().text_ellipsis().whitespace_nowrap().child(name))
                .child(
                    kit::text(11.5, 16.)
                        .text_color(tokens::text2())
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(detail),
                ),
        )
        .children(buttons)
        .into_any_element()
}
