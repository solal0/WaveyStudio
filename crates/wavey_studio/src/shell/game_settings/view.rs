//! The window's drawing: the tab sidebar, the page of rows, and the
//! Save/Cancel footer.

mod rows;

pub(super) use rows::row;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::launcher::ui::{self, Weight};

use super::super::chrome;
use super::super::settings_window::kit;
use super::catalog::Tab;
use super::{tokens, GameSettingsWindow};

impl Render for GameSettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.reseed {
            self.reseed_inputs(window, cx);
            self.reseed_project_inputs(window, cx);
        }
        v_flex()
            .id("game-settings-window")
            .track_focus(&self.focus)
            .size_full()
            .bg(tokens::dock())
            .font_family(tokens::font_ui())
            .text_size(px(13.))
            .text_color(tokens::text())
            .child(chrome::window_topbar(
                t!("gamesettings3-title").into(),
                true,
                |window, cx| window.defer(cx, |window, _| window.remove_window()),
            ))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.sidebar(cx))
                    .child(self.page(cx)),
            )
    }
}

fn id(prefix: &str, n: impl std::fmt::Display) -> SharedString {
    SharedString::from(format!("{prefix}-{n}"))
}

impl GameSettingsWindow {
    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w(px(220.))
            .flex_none()
            .h_full()
            .bg(tokens::black())
            .border_r_1()
            .border_color(tokens::border())
            .p(px(10.))
            .gap(px(2.))
            .children(Tab::ALL.iter().enumerate().filter(|(_, &tab)| tab != Tab::Roblox || self.shows_roblox_tab()).map(|(i, &tab)| {
                let selected = tab == self.tab;
                h_flex()
                    .id(id("gs-tab", i))
                    .h(px(30.))
                    .px(px(10.))
                    .gap(px(8.))
                    .rounded(px(5.))
                    .items_center()
                    .cursor_pointer()
                    .text_color(if selected {
                        tokens::check_on()
                    } else {
                        tokens::text2()
                    })
                    .when(selected, |d| d.bg(tokens::accent_soft()))
                    .when(!selected, |d| d.hover(|h| h.bg(tokens::hover())))
                    .child(kit::icon(tab.glyph(), 14.))
                    .child(kit::text(12.5, 18.).child(tab.title()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // Each page starts at its title, not at the last one's scroll.
                        if this.tab != tab {
                            this.scroll.set_offset(Point::default());
                        }
                        this.tab = tab;
                        cx.notify();
                    }))
            }))
    }

    fn page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = self.tab;
        let local_rows = self.local_rows(cx);
        let build_rows = (tab == Tab::Build).then(|| self.build_rows(cx));
        let roblox = (tab == Tab::Roblox && self.shows_roblox_tab())
            .then(|| (self.roblox_terms_rows(cx), self.roblox_file_rows(cx)));
        let body = v_flex()
            .id("game-settings-page")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(24.))
            .gap(px(20.))
            .child(
                v_flex()
                    .gap(px(4.))
                    .child(
                        kit::text(20., 26.)
                            .font_weight(FontWeight::BOLD)
                            .child(tab.title()),
                    )
                    .child(
                        kit::text(12.5, 18.)
                            .text_color(tokens::text2())
                            .child(tab.subtitle()),
                    ),
            )
            .when(!local_rows.is_empty(), |d| {
                d.child(section(
                    t!("gamesettings3-in-place-file"),
                    Some(t!("gamesettings3-place-file")),
                    t!("gamesettings3-place-file-line"),
                    local_rows,
                ))
            })
            .when_some(build_rows, |d, rows| {
                let (title, badge, line) = super::build_tab::section_line();
                d.child(section(title, Some(badge), line, rows))
            })
            .when_some(roblox, |d, (terms, files)| {
                d.child(section(t!("wavey-gs-roblox-terms-section"), None, "", terms))
                    .child(section(
                        t!("wavey-gs-roblox-files-section"),
                        None,
                        t!("wavey-gs-roblox-files-line"),
                        files,
                    ))
            });
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(div().flex_1().min_h_0().child(body))
            .child(self.footer(cx))
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let project_dirty = self.project.as_ref().is_some_and(|p| p.is_dirty());
        let can_save = (self.local.is_dirty() || project_dirty)
            && self.invalid.is_empty()
            && self.project_invalid.is_empty();
        let save = if can_save {
            ui::button("gs-save", t!("gamesettings3-save"), Weight::Primary, false)
                .on_click(cx.listener(|this, _, _, cx| this.save(cx)))
                .into_any_element()
        } else {
            ui::disabled_button("gs-save-off", t!("gamesettings3-save")).into_any_element()
        };
        h_flex()
            .flex_none()
            .px(px(24.))
            .py(px(12.))
            .gap(px(10.))
            .items_center()
            .border_t_1()
            .border_color(tokens::border())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .children(self.notice.as_ref().map(|n| {
                        kit::text(12., 16.)
                            .text_color(if n.ok { ui::green() } else { ui::red() })
                            .child(n.text.clone())
                    })),
            )
            .child(
                ui::button(
                    "gs-cancel",
                    t!("gamesettings3-cancel"),
                    Weight::Secondary,
                    false,
                )
                // Cancel drops the edits and closes, as in Studio.
                .on_click(cx.listener(|this, _, window, cx| {
                    this.revert(cx);
                    window.defer(cx, |window, _| window.remove_window());
                })),
            )
            .child(save)
    }
}

fn section(
    title: &'static str,
    badge: Option<&'static str>,
    line: &'static str,
    rows: Vec<AnyElement>,
) -> impl IntoElement {
    v_flex()
        .gap(px(8.))
        .child(
            h_flex()
                .gap(px(8.))
                .items_center()
                .child(
                    kit::text(10.5, 14.)
                        .font_weight(FontWeight::BOLD)
                        .text_color(tokens::text3())
                        .child(title.to_uppercase()),
                )
                .children(badge.map(|b| ui::tag(b, ui::accent(), ui::wash()))),
        )
        .when(!line.is_empty(), |d| {
            d.child(kit::text(11.5, 16.).text_color(tokens::text2()).child(line))
        })
        .child(
            v_flex()
                .rounded(px(8.))
                .border_1()
                .border_color(tokens::border())
                .bg(tokens::black())
                .children(rows),
        )
}
