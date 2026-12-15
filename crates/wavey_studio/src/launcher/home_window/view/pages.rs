//! Home's page heads and its Home and Recent pages.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::*;
use crate::home::RecentPlace;
use crate::launcher::home_window::{Dialog, HomeWindow, Page};
use crate::launcher::ui::{self, Weight};
use crate::tokens;

impl HomeWindow {
    pub(super) fn section_title(title: impl Into<SharedString>) -> Div {
        ui::text(15., 20.)
            .font_weight(FontWeight::BOLD)
            .text_color(tokens::text())
            .child(title.into())
    }

    pub(super) fn section_head(
        title: &'static str,
        see_all: Option<AnyElement>,
    ) -> impl IntoElement {
        h_flex()
            .h(px(22.))
            .items_center()
            .justify_between()
            .child(Self::section_title(title))
            .children(see_all)
    }

    pub(super) fn see_all(
        &self,
        id: &'static str,
        page: Page,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        ui::button(id, t!("launcher3-see-all"), Weight::Ghost, true)
            .h(px(26.))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.page = page;
                cx.notify();
            }))
    }

    pub(super) fn home_page(&mut self, grid: &Grid, cx: &mut Context<Self>) -> AnyElement {
        // The icons fill one row, as My Games' cards do.
        let shown = if self.recent_icons { grid.columns } else { 5 };
        let recent: Vec<RecentPlace> = self.recent.iter().take(shown).cloned().collect();
        v_flex()
            .gap(px(20.))
            .child(self.page_head(t!("launcher3-home"), grid, false, cx))
            .child(
                v_flex()
                    .gap(px(12.))
                    .child(Self::section_head(t!("launcher3-new"), None))
                    .child(self.new_tiles(grid, cx)),
            )
            .children(self.recovered_section(cx))
            .when(!recent.is_empty(), |this| {
                let tools = h_flex()
                    .gap(px(8.))
                    .items_center()
                    .child(self.recent_view_toggle(cx))
                    .child(self.see_all("recent-see-all", Page::Recent, cx));
                this.child(
                    v_flex()
                        .gap(px(12.))
                        .child(Self::section_head(
                            t!("launcher3-recent"),
                            Some(tools.into_any_element()),
                        ))
                        .child(self.recent_body(&recent, grid, false, cx)),
                )
            })
            .into_any_element()
    }

    pub(super) fn new_tiles(&self, grid: &Grid, cx: &mut Context<Self>) -> impl IntoElement {
        let width = (grid.content - GAP * 3.) / 4.;
        let tile = |id: ElementId, dashed: bool| {
            h_flex()
                .id(id)
                .w(px(width))
                .h(px(72.))
                .items_center()
                .gap(px(12.))
                .pl(px(10.))
                .pr(px(12.))
                .rounded(px(8.))
                .border_1()
                .when(dashed, |this| {
                    this.border_dashed().border_color(tokens::border2())
                })
                .when(!dashed, |this| {
                    this.border_color(tokens::border()).bg(ui::panel2())
                })
                .cursor_pointer()
                .hover(|this| {
                    let this = tokens::hover_fx(this);
                    this.border_color(tokens::border2())
                        .bg(tokens::secondary_hover())
                })
        };
        let label = |title: SharedString, sub: SharedString| {
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    ui::text(12.5, 17.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tokens::text())
                        .child(title),
                )
                .child(
                    ui::text(11., 15.)
                        .truncate()
                        .text_color(tokens::text3())
                        .child(sub),
                )
        };
        // Five tiles outgrow a narrow window: the row wraps rather than
        // pushing "Open a file…" off the edge.
        h_flex()
            .flex_wrap()
            .gap(px(GAP))
            .children(
                crate::home::Template::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(index, t)| {
                        tile(("new-template", index).into(), false)
                            .child(template_thumb(t, 52.))
                            .child(label(
                                t.name().to_string().into(),
                                t.blurb().to_string().into(),
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| this.new_place(t, cx)))
                    }),
            )
            .children(
                self.templates
                    .iter()
                    .cloned()
                    .enumerate()
                    .map(|(index, template)| {
                        let thumb = super::templates::user_template_thumb(&template);
                        let open = template.clone();
                        let delete = template.clone();
                        tile(("new-user-template", index).into(), false)
                            .child(thumb)
                            .child(label(
                                template.name.clone().into(),
                                t!("launcher3-your-template").into(),
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.new_from_template(open.clone(), cx)
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, _, _, cx| {
                                    this.dialog = Some(Dialog::DeleteTemplate {
                                        template: delete.clone(),
                                        error: None,
                                    });
                                    cx.notify();
                                }),
                            )
                    }),
            )
            // wavey: a Wavey project folder (spec §5.3 New Project).
            // One tile per project template (spec §5.8).
            .children(
                wavey_project::templates::Template::ALL
                    .into_iter()
                    .map(|template| {
                        let (icon, name, blurb) = wavey_template_text(template);
                        tile(
                            ElementId::Name(SharedString::from(format!(
                                "new-wavey-{}",
                                template.id()
                            ))),
                            false,
                        )
                        .child(
                            h_flex()
                                .size(px(52.))
                                .flex_none()
                                .rounded(px(6.))
                                .bg(ui::bg())
                                .items_center()
                                .justify_center()
                                .text_color(ui::accent())
                                .child(ui::icon(icon, 20.)),
                        )
                        .child(label(name.into(), blurb.into()))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.new_wavey_project(template, cx)),
                        )
                    }),
            )
            .child(
                tile("new-loren-project".into(), false)
                    .child(
                        h_flex()
                            .size(px(52.))
                            .flex_none()
                            .rounded(px(6.))
                            .bg(ui::bg())
                            .items_center()
                            .justify_center()
                            .text_color(ui::accent())
                            .child(ui::icon("flame", 20.)),
                    )
                    .child(label(
                        t!("launcher3-loren-project").into(),
                        t!("launcher3-loren-blurb").into(),
                    ))
                    .on_click(cx.listener(|this, _, _, cx| this.new_loren_project(cx))),
            )
            .child(
                tile("new-open-file".into(), true)
                    .child(
                        h_flex()
                            .size(px(52.))
                            .flex_none()
                            .rounded(px(6.))
                            .bg(ui::bg())
                            .items_center()
                            .justify_center()
                            .text_color(tokens::text2())
                            .child(ui::icon("folder-open", 20.)),
                    )
                    .child(label(
                        t!("launcher3-open-a-file").into(),
                        t!("launcher3-open-a-file-blurb").into(),
                    ))
                    .on_click(cx.listener(|this, _, _, cx| this.open_file(cx))),
            )
    }
}

/// wavey: a project template's Home icon, name and one-line blurb.
fn wavey_template_text(
    template: wavey_project::templates::Template,
) -> (&'static str, &'static str, &'static str) {
    use wavey_project::templates::Template;
    match template {
        Template::Baseplate => (
            "folder-plus",
            t!("waveyproject-new"),
            t!("waveyproject-new-blurb"),
        ),
        Template::Sandbox => (
            "box",
            t!("waveyproject-template-sandbox"),
            t!("waveyproject-template-sandbox-blurb"),
        ),
        Template::Obby => (
            "flag",
            t!("waveyproject-template-obby"),
            t!("waveyproject-template-obby-blurb"),
        ),
        Template::Hud => (
            "monitor",
            t!("waveyproject-template-ui"),
            t!("waveyproject-template-ui-blurb"),
        ),
        Template::SaveLoad => (
            "save",
            t!("waveyproject-template-save"),
            t!("waveyproject-template-save-blurb"),
        ),
        Template::RawData => (
            "database",
            t!("waveyproject-template-data"),
            t!("waveyproject-template-data-blurb"),
        ),
    }
}
