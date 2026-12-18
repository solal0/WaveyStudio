//! Home: New and Recent, the sidebar, and the open flow that ends in the
//! editor. State and flows live here; the pages are drawn in `view`.

use std::path::Path;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use super::Boot;
use crate::home::{self, RecentPlace};

mod capture;
mod open;
mod recent_actions;
mod view;

use capture::PAGE_VARIABLE;
pub(super) use recent_actions::RecentMenu;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Home,
    Recent,
}

pub(super) enum Dialog {
    /// The editor is loading `name`: Home blocks while it does, so this is
    /// on screen first.
    Opening {
        name: String,
    },
    Error {
        title: String,
        reason: String,
    },
    /// The first launch's welcome: what Wavey is and whose assets a game
    /// may use; Continue asks [`Dialog::RobloxContent`].
    Welcome,
    /// The first launch's question: may Wavey download Roblox's content
    /// (`crate::roblox_consent`)?
    RobloxContent,
    /// Right-click on a user template in New, asking before it is deleted.
    DeleteTemplate {
        template: crate::place_templates::PlaceTemplate,
        error: Option<String>,
    },
}

pub(crate) struct HomeWindow {
    pub(super) boot: Boot,
    /// A place is on its way into the editor: more clicks must not make
    /// more copies of it.
    pub(super) opening: bool,
    pub(super) page: Page,
    pub(super) recent: Vec<RecentPlace>,
    /// Recent as icons rather than the list; saved in settings.
    pub(super) recent_icons: bool,
    pub(super) recent_menu: Option<RecentMenu>,
    /// The user's saved place templates, listed after the built-in ones.
    pub(super) templates: Vec<crate::place_templates::PlaceTemplate>,
    /// Auto-Recovery copies no editor owns, read as Home opens.
    pub(super) recovered: Vec<crate::recovery::Leftover>,
    pub(super) search: Entity<InputState>,
    pub(super) dialog: Option<Dialog>,
    pub(super) handle: AnyWindowHandle,
    /// Bumped by every dialog closed, so a flow still in flight notices.
    pub(super) serial: u64,
    /// Help, in the title bar (macOS has it in the system menu bar).
    #[cfg(not(target_os = "macos"))]
    pub(super) help: Entity<crate::menu_bar::MenuBar>,
    /// The language the cached input texts were made in.
    lang: usize,
    _subscriptions: Vec<Subscription>,
}

/// `RBX_STUDIO_LAUNCHER_PAGE=home|recent` (see `capture`).
impl HomeWindow {
    pub(super) fn new(boot: Boot, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("launcher-search-placeholder")));
        let subscriptions = vec![cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })];
        let recent_icons = boot
            .borrow()
            .as_ref()
            .is_some_and(|boot| boot.settings.recent_icons);
        let mut this = HomeWindow {
            boot,
            opening: false,
            page: match std::env::var(PAGE_VARIABLE).as_deref() {
                Ok("recent") => Page::Recent,
                _ => Page::Home,
            },
            recent: Vec::new(),
            recent_icons,
            recent_menu: None,
            templates: Vec::new(),
            recovered: crate::recovery::folder()
                .map(|folder| crate::recovery::leftovers(&folder))
                .unwrap_or_default(),
            search,
            dialog: crate::roblox_consent::answer()
                .is_none()
                .then_some(Dialog::Welcome),
            handle: window.window_handle(),
            serial: 0,
            #[cfg(not(target_os = "macos"))]
            help: crate::menu_bar::home_bar(cx),
            lang: crate::i18n::generation(),
            _subscriptions: subscriptions,
        };
        this.reload();
        this.follow_network(cx);
        this.apply_recent_capture(window, cx);
        this
    }

    /// (Re)reads Recent and the saved templates.
    pub(super) fn reload(&mut self) {
        self.recent = home::recent();
        self.templates = crate::place_templates::dir()
            .map(|d| crate::place_templates::list(&d))
            .unwrap_or_default();
    }

    /// Draws again whenever the network comes or goes (the Offline pill).
    /// Home opens before any editor, so it starts the network watch.
    fn follow_network(&mut self, cx: &mut Context<Self>) {
        wavey_net::watch();
        cx.spawn(async move |this, cx| {
            let mut net = wavey_net::status();
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(2))
                    .await;
                let now = wavey_net::status();
                let was = std::mem::replace(&mut net, now);
                let alive = this.update(cx, |_, cx| {
                    if was != now {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Keeps how this window is (where, how big, maximized) for the next
    /// Home, which File › Close Place opens.
    pub(super) fn follow_bounds(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        super::remember_home_bounds(window.window_bounds(), cx);
        self._subscriptions
            .push(cx.observe_window_bounds(window, |_, window, cx| {
                super::remember_home_bounds(window.window_bounds(), cx);
                crate::settings::WindowState::of(window).remember();
            }));
    }
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

impl Render for HomeWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::i18n::changed(&mut self.lang) {
            self.search.update(cx, |input, cx| {
                input.set_placeholder(t!("launcher-search-placeholder"), window, cx)
            });
        }
        self.render_view(window, cx)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_grid_follows_the_column_rule() {
        // 1440 wide: 1440 - 232 - 64 = 1144 of content, 6 columns.
        assert_eq!(super::view::columns(1144.), 6);
        assert_eq!(super::view::columns(500.), 3);
        assert_eq!(super::view::columns(3000.), 8);
    }

    #[test]
    fn a_path_under_home_reads_with_a_tilde() {
        let Ok(home) = std::env::var("HOME") else {
            return;
        };
        let path = std::path::PathBuf::from(format!("{home}/Wavey Studio/a.rbxl"));
        assert_eq!(super::view::display_path(&path), "~/Wavey Studio/a.rbxl");
    }
}
