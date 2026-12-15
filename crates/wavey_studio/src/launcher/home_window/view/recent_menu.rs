//! Recent's per-place menu.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::launcher::home_window::recent_actions::RecentAction;
use crate::launcher::home_window::HomeWindow;
use crate::launcher::ui;
use crate::tokens;

impl HomeWindow {
    pub(super) fn recent_menu_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.recent_menu.as_ref()?;
        let rows = RecentAction::MENU.map(|action| {
            h_flex()
                .id(SharedString::from(format!("recent-menu-{action:?}")))
                .h(px(28.))
                .px(px(10.))
                .items_center()
                .rounded(px(5.))
                .text_size(px(12.5))
                .line_height(px(17.))
                .cursor_pointer()
                .text_color(tokens::text())
                .hover(|this| tokens::hover_fx(this).bg(ui::wash()))
                .on_click(cx.listener(move |this, _, _, cx| this.run_recent_action(action, cx)))
                .child(action.label())
        });
        let card = v_flex()
            .id("recent-menu")
            .min_w(px(200.))
            .p(px(4.))
            .gap(px(1.))
            .rounded(px(8.))
            .border_1()
            .border_color(tokens::border2())
            .bg(ui::panel())
            .shadow(tokens::elevation())
            .occlude()
            .track_focus(&menu.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.recent_menu = None;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .children(rows);
        // A press anywhere else only dismisses, as a desktop menu's does:
        // the window under the menu is covered while it is up, so that press
        // can't also open the row or press the button it lands on.
        Some(
            deferred(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_any_mouse_down(cx.listener(|this, _, _, cx| {
                        this.recent_menu = None;
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child(
                        anchored()
                            .position(menu.at)
                            .snap_to_window_with_margin(px(8.))
                            .child(card),
                    ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}
