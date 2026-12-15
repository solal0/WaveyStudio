//! Recent's per-place menu: Configure Experience (the place's Experience
//! Settings) and Remove from list; and the list/icons switch.

use gpui_kit::*;

use super::{Dialog, HomeWindow};
use crate::cli::Configure;
use crate::home::{self, RecentPlace};
use crate::settings::Settings;

/// The menu, while it is up, and where it was opened.
pub(crate) struct RecentMenu {
    pub(super) place: RecentPlace,
    pub(super) at: Point<Pixels>,
    /// Focused while the menu is up, so Escape reaches it: Home has no
    /// focused element of its own for a key to land on otherwise.
    pub(super) focus: FocusHandle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RecentAction {
    Configure,
    Remove,
}

impl RecentAction {
    /// The menu, in order.
    pub(super) const MENU: [RecentAction; 2] = [RecentAction::Configure, RecentAction::Remove];

    pub(super) fn label(self) -> &'static str {
        match self {
            RecentAction::Configure => t!("launcher-recent-configure-experience"),
            RecentAction::Remove => t!("launcher-recent-remove"),
        }
    }
}

/// `RBX_STUDIO_LAUNCHER_RECENT=list|icons`, plus `@menu` for the first
/// place's menu: Recent's opening state for a capture. Nothing is saved.
const RECENT_VARIABLE: &str = "RBX_STUDIO_LAUNCHER_RECENT";

impl HomeWindow {
    pub(super) fn set_recent_icons(&mut self, on: bool, cx: &mut Context<Self>) {
        self.recent_icons = on;
        // The editor saves the settings it booted with, so its copy has to agree.
        if let Some(boot) = self.boot.borrow_mut().as_mut() {
            boot.settings.recent_icons = on;
        }
        let mut settings = Settings::load();
        settings.recent_icons = on;
        if let Err(err) = settings.save() {
            eprintln!("waveystudio: could not save the Recent view: {err}");
        }
        cx.notify();
    }

    pub(super) fn open_recent_menu(
        &mut self,
        place: RecentPlace,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.recent_menu = Some(RecentMenu { place, at, focus });
        cx.notify();
    }

    pub(super) fn run_recent_action(&mut self, action: RecentAction, cx: &mut Context<Self>) {
        let Some(RecentMenu { place, .. }) = self.recent_menu.take() else {
            return;
        };
        cx.notify();
        match action {
            RecentAction::Configure => self.configure(&place, Configure::Experience, cx),
            RecentAction::Remove => self.forget_recent(&place),
        }
    }

    /// Game Settings lives in the editor, where the place file's own
    /// settings are, so this opens the place and the dialog on top of it.
    fn configure(&mut self, place: &RecentPlace, page: Configure, cx: &mut Context<Self>) {
        if let Some(boot) = self.boot.borrow_mut().as_mut() {
            boot.launch.configure = Some(page);
        }
        self.open_recent(place, cx);
    }

    fn forget_recent(&mut self, place: &RecentPlace) {
        match home::forget(&place.path) {
            Ok(()) => self.recent.retain(|p| p.path != place.path),
            Err(err) => {
                self.dialog = Some(Dialog::Error {
                    title: t!("launcher-update-recent-failed").to_string(),
                    reason: err.to_string(),
                })
            }
        }
    }

    pub(super) fn apply_recent_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(value) = std::env::var(RECENT_VARIABLE) else {
            return;
        };
        let (view, then) = value.split_once('@').unwrap_or((&value, ""));
        self.recent_icons = view == "icons";
        let Some(place) = self.recent.first().cloned() else {
            return;
        };
        if then == "menu" {
            let size = window.viewport_size();
            let at = point(size.width * 0.45, size.height * 0.5);
            self.open_recent_menu(place, at, window, cx);
        }
    }
}
