//! Home's page head: the title, search and the Recent view switch.

use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::*;
use crate::launcher::home_window::{HomeWindow, Page};
use crate::launcher::ui;
use crate::tokens;

const SEARCH_WIDTH: f32 = 360.;

/// Where the search goes in a head `content` wide, and how wide it is:
/// centred, at most [`SEARCH_WIDTH`].
fn search_slot(content: f32) -> (f32, f32) {
    // A 20 px margin each side keeps it off the window's edges.
    let width = SEARCH_WIDTH.min(content - 40.).max(160.);
    (((content - width) / 2.).max(0.), width)
}

impl HomeWindow {
    pub(super) fn page_head(
        &self,
        title: &'static str,
        grid: &Grid,
        search: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (search_left, search_width) = search_slot(grid.content);
        div()
            .relative()
            .h(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .child(
                ui::text(22., 28.)
                    .font_weight(FontWeight::BOLD)
                    .text_color(tokens::text())
                    .child(title),
            )
            .when(search, |this| {
                this.child(
                    ui::field_frame(Some(search_width), ui::panel2(), tokens::border(), "search")
                        .absolute()
                        .left(px(search_left))
                        .top(px(2.))
                        .child(
                            div().flex_1().min_w_0().h_full().child(
                                Input::new(&self.search)
                                    .appearance(false)
                                    .h_full()
                                    .px(px(0.))
                                    .text_size(px(12.))
                                    .text_color(tokens::text()),
                            ),
                        ),
                )
            })
            .when(
                self.page == Page::Recent && !self.recent.is_empty(),
                |this| this.child(div().ml_auto().child(self.recent_view_toggle(cx))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{search_slot, SEARCH_WIDTH};

    #[test]
    fn the_search_is_centred_while_it_fits() {
        assert_eq!(search_slot(1400.), (520., SEARCH_WIDTH));
        assert_eq!(search_slot(200.), (20., 160.));
    }
}
