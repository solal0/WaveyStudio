//! Home's dialogs: Opening, an open that failed, deleting a template, and
//! the first launch's question about downloading Roblox's content.

use gpui_kit::*;

use super::*;

use crate::launcher::home_window::{Dialog, HomeWindow};
use crate::launcher::ui::{self, Weight};
use crate::tokens;

impl HomeWindow {
    fn delete_template_dialog(
        &self,
        template: &crate::place_templates::PlaceTemplate,
        error: Option<&str>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let body = error.map(|error| {
            div()
                .mt(px(14.))
                .mx(px(20.))
                .py(px(10.))
                .px(px(12.))
                .rounded(px(6.))
                .border_1()
                .border_color(ui::red_line())
                .bg(ui::red_soft())
                .text_size(px(11.5))
                .line_height(px(17.))
                .text_color(tokens::text())
                .child(error.to_string())
                .into_any_element()
        });
        ui::dialog(
            480.,
            ui::dialog_glyph("trash", ui::red(), ui::red_soft()),
            t!("launcher2-template-delete-title"),
            t!("launcher2-template-delete-body", name = template.name),
            body,
            vec![
                ui::button(
                    "template-delete-cancel",
                    t!("launcher2-cancel"),
                    Weight::Secondary,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| this.cancel_dialog(cx)))
                .into_any_element(),
                ui::button(
                    "template-delete-confirm",
                    t!("launcher2-delete"),
                    Weight::Danger,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let Some(Dialog::DeleteTemplate { template, .. }) = &this.dialog else {
                        return;
                    };
                    match crate::place_templates::remove(template) {
                        Ok(()) => {
                            this.dialog = None;
                            this.templates = crate::place_templates::dir()
                                .map(|d| crate::place_templates::list(&d))
                                .unwrap_or_default();
                        }
                        Err(reason) => {
                            if let Some(Dialog::DeleteTemplate { error, .. }) = &mut this.dialog {
                                *error = Some(reason);
                            }
                        }
                    }
                    cx.notify();
                }))
                .into_any_element(),
            ],
        )
    }

    fn welcome_dialog(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let paragraph = |text: &'static str| {
            div()
                .pt(px(10.))
                .text_size(px(11.5))
                .line_height(px(17.))
                .text_color(tokens::text2())
                .child(text)
        };
        let body = div()
            .pt(px(2.))
            .pr(px(20.))
            .pl(px(78.))
            .child(paragraph(t!("wavey-welcome-assets")))
            .child(paragraph(t!("wavey-welcome-license")))
            .into_any_element();
        ui::dialog(
            520.,
            ui::dialog_glyph("sparkles", ui::accent(), tokens::accent_soft()),
            t!("wavey-welcome-title"),
            t!("wavey-welcome-body"),
            Some(body),
            vec![ui::button("welcome-continue", t!("wavey-welcome-continue"), Weight::Primary, false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.dialog = Some(Dialog::RobloxContent);
                    cx.notify();
                }))
                .into_any_element()],
        )
    }

    fn roblox_content_dialog(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let answer = |id: &'static str, label: String, weight: Weight, on: bool| {
            ui::button(id, label, weight, false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    crate::roblox_consent::answer_and_save(on);
                    if on {
                        // Everything the templates and Play use, now.
                        let _ = crate::roblox_consent::download_defaults();
                    }
                    this.dialog = None;
                    cx.notify();
                }))
                .into_any_element()
        };
        let body = div()
            .pt(px(12.))
            .pr(px(20.))
            .pl(px(78.))
            .text_size(px(11.5))
            .line_height(px(17.))
            .text_color(tokens::text2())
            .child(t!("wavey-roblox-content-later"))
            .into_any_element();
        ui::dialog(
            520.,
            ui::dialog_glyph("download", ui::accent(), tokens::accent_soft()),
            t!("wavey-roblox-content-title"),
            t!("wavey-roblox-content-body"),
            Some(body),
            vec![
                answer(
                    "roblox-content-no",
                    t!("wavey-roblox-content-no").to_owned(),
                    Weight::Secondary,
                    false,
                ),
                answer(
                    "roblox-content-yes",
                    t!("wavey-roblox-content-yes").to_owned(),
                    Weight::Primary,
                    true,
                ),
            ],
        )
    }

    pub(super) fn dialog_view(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.dialog.as_ref()?;
        Some(match dialog {
            Dialog::Welcome => self.welcome_dialog(cx).into_any_element(),
            Dialog::RobloxContent => self.roblox_content_dialog(cx).into_any_element(),
            Dialog::DeleteTemplate { template, error } => self
                .delete_template_dialog(template, error.as_deref(), cx)
                .into_any_element(),
            Dialog::Opening { name } => {
                let icon = div()
                    .size(px(44.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .bg(tokens::field_select())
                    .text_color(tokens::text2())
                    .child(ui::icon("folder-open", 20.));
                let body = div()
                    .pt(px(18.))
                    .pr(px(20.))
                    .pl(px(78.))
                    .child(indeterminate_bar())
                    .into_any_element();
                ui::dialog(
                    520.,
                    icon.into_any_element(),
                    t!("launcher2-opening-title", name = name),
                    t!("launcher2-opening-body"),
                    Some(body),
                    Vec::new(),
                )
                .into_any_element()
            }
            Dialog::Error { title, reason } => {
                let body = div()
                    .mt(px(14.))
                    .mr(px(20.))
                    .ml(px(78.))
                    .py(px(10.))
                    .px(px(12.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(tokens::border())
                    .bg(ui::bg())
                    .font_family(tokens::font_mono())
                    .text_size(px(11.))
                    .line_height(px(17.))
                    .text_color(tokens::text2())
                    .child(reason.clone())
                    .into_any_element();
                let close = ui::button(
                    "error-close",
                    t!("launcher2-close"),
                    Weight::Secondary,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| this.cancel_dialog(cx)))
                .into_any_element();
                ui::dialog(
                    520.,
                    ui::dialog_glyph("circle-alert", ui::red(), ui::red_soft()),
                    title.clone(),
                    t!("launcher2-error-unchanged-body"),
                    Some(body),
                    vec![close],
                )
                .into_any_element()
            }
        })
    }
}
