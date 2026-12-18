//! Home's sidebar: brand, New place, Open file and the page links.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::*;
use crate::launcher::home_window::{HomeWindow, Page};
use crate::launcher::ui::{self};
use crate::tokens;

impl HomeWindow {
    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let nav = |id: &'static str,
                   glyph: &'static str,
                   label: &'static str,
                   page: Page,
                   cx: &mut Context<Self>| {
            let active = self.page == page;
            h_flex()
                .id(id)
                .h(px(36.))
                .items_center()
                .gap(px(10.))
                .px(px(10.))
                .rounded(px(6.))
                .text_size(px(12.5))
                .line_height(px(17.))
                .cursor_pointer()
                .map(|this| {
                    if active {
                        this.bg(tokens::accent_soft())
                            .text_color(ui::accent())
                            .font_weight(FontWeight::SEMIBOLD)
                    } else {
                        this.text_color(tokens::text2()).hover(|this| {
                            let this = tokens::hover_fx(this);
                            this.bg(tokens::hover_subtle()).text_color(tokens::text())
                        })
                    }
                })
                .child(ui::icon(glyph, 16.))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.page = page;
                    cx.notify();
                }))
        };
        v_flex()
            .w(px(SIDEBAR))
            .flex_none()
            .gap(px(4.))
            .pt(px(18.))
            .px(px(12.))
            .pb(px(12.))
            .bg(ui::bg())
            .border_r_1()
            .border_color(tokens::border())
            .child(
                h_flex()
                    .h(px(32.))
                    .items_center()
                    .gap(px(10.))
                    .px(px(10.))
                    .mb(px(10.))
                    .child(
                        crate::shell::chrome::app_icon_mark(16.),
                    )
                    .child(
                        ui::text(14., 20.)
                            .font_weight(FontWeight::BOLD)
                            .text_color(tokens::text())
                            .child(crate::wavey::PRODUCT), // wavey: name
                    ),
            )
            .child(
                h_flex()
                    .id("home-new-place")
                    .h(px(36.))
                    .items_center()
                    .gap(px(10.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .text_size(px(12.5))
                    .line_height(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tokens::text())
                    .cursor_pointer()
                    .hover(|this| tokens::hover_fx(this).bg(tokens::hover_subtle()))
                    .child(
                        h_flex()
                            .size(px(20.))
                            .flex_none()
                            .rounded_full()
                            .bg(ui::accent())
                            .text_color(ui::bg())
                            .items_center()
                            .justify_center()
                            .child(ui::icon("plus", 13.)),
                    )
                    .child(t!("launcher3-new-place"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.new_place(crate::home::Template::Baseplate, cx)
                    })),
            )
            .child(
                h_flex()
                    .id("home-open-file")
                    .h(px(36.))
                    .mb(px(6.))
                    .items_center()
                    .gap(px(10.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .text_size(px(12.5))
                    .line_height(px(17.))
                    .text_color(tokens::text2())
                    .cursor_pointer()
                    .hover(|this| {
                        tokens::hover_fx(this)
                            .bg(tokens::hover_subtle())
                            .text_color(tokens::text())
                    })
                    .child(ui::icon("folder-open", 16.))
                    .child(t!("launcher3-open-file"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_file(cx))),
            )
            .child(nav(
                "nav-home",
                "house",
                t!("launcher3-home"),
                Page::Home,
                cx,
            ))
            .child(nav(
                "nav-recent",
                "clock",
                t!("launcher3-recent"),
                Page::Recent,
                cx,
            ))
            .child(div().flex_1())
    }
}
