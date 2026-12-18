//! File › Experience Settings: the open place's own settings (voice, bans,
//! avatar, HTTP and free assets), on pages shaped like Studio's Experience
//! Settings. They are properties of the place's services, so edits wait
//! for Save and land in the place as one undo step. Wavey keeps no link to
//! a Roblox experience, so what Roblox keeps on its servers isn't here.
//!
//! `RBX_STUDIO_GAME_SETTINGS_TAB` names the page a new window opens on
//! (`Permissions`, `Security`…).

use std::collections::BTreeMap;

use gpui_kit::component::input::InputState;
use gpui_kit::component::Root;
use gpui_kit::*;

use crate::tokens;

use super::Shell;

mod build_tab;
mod catalog;
mod inputs;
mod model;
mod roblox_tab;
mod save;
mod view;

use catalog::Tab;
use model::LocalDraft;

const WIDTH: f32 = 860.;
const HEIGHT: f32 = 640.;
const MIN_WIDTH: f32 = 640.;
const MIN_HEIGHT: f32 = 440.;

/// The line over the footer saying how the last save went.
struct Notice {
    ok: bool,
    text: String,
}

pub(crate) struct GameSettingsWindow {
    shell: Entity<Shell>,
    tab: Tab,
    local: LocalDraft,
    notice: Option<Notice>,
    /// The number boxes, by `LOCAL_FIELDS` index.
    inputs: BTreeMap<usize, Entity<InputState>>,
    /// Inputs whose text doesn't parse, with why; Save waits for none.
    invalid: BTreeMap<usize, String>,
    /// wavey: the project's manifest, for the Build page; `None` outside
    /// a project.
    project: Option<build_tab::ProjectDraft>,
    project_inputs: Vec<(build_tab::Text, Entity<InputState>)>,
    project_invalid: Vec<(build_tab::Text, String)>,
    /// The inputs need refilling from the draft at the next render, the
    /// one place a `Window` is at hand.
    reseed: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// wavey: the project's copies of Roblox files (Roblox content page).
    roblox_copies: Vec<roblox_tab::Copy>,
    _subscriptions: Vec<Subscription>,
}

/// wavey: set by a Build that needs Roblox's terms accepted; an open
/// window turns to its Roblox content page at the editor's next change.
static SHOW_ROBLOX: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl Shell {
    /// Brings Game Settings forward, opening it if it isn't.
    pub(crate) fn open_game_settings(&mut self, cx: &mut Context<Self>) {
        self.show_game_settings(Tab::Communication, cx);
    }

    /// wavey: Game Settings on its Roblox content page, opened or turned to.
    pub(crate) fn show_roblox_content(&mut self, cx: &mut Context<Self>) {
        SHOW_ROBLOX.store(true, std::sync::atomic::Ordering::Relaxed);
        self.show_game_settings(Tab::Roblox, cx);
        cx.notify();
    }

    /// Game Settings on the page `page` asks for.
    pub(crate) fn configure_game(&mut self, page: crate::cli::Configure, cx: &mut Context<Self>) {
        let tab = match page {
            crate::cli::Configure::Experience => Tab::Permissions,
            crate::cli::Configure::Project => Tab::Build,
        };
        self.show_game_settings(tab, cx);
    }

    /// `tab` is where a newly opened window starts; one already open keeps its own.
    fn show_game_settings(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if let Some(existing) = &self.game_settings {
            if existing
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
            {
                return;
            }
        }
        // Deferred: the window's first render reads this `Shell`, which is
        // still being updated here.
        let shell = cx.entity();
        cx.defer(move |cx| {
            let opened = GameSettingsWindow::open(shell.clone(), tab, cx);
            shell.update(cx, |shell, _| shell.game_settings = opened);
        });
    }
}

impl GameSettingsWindow {
    fn open(shell: Entity<Shell>, tab: Tab, cx: &mut App) -> Option<WindowHandle<Root>> {
        let options = WindowOptions {
            app_id: Some(crate::APP_ID.to_owned()),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(tokens::scaled_width(WIDTH), tokens::scaled_width(HEIGHT)),
                cx,
            ))),
            is_resizable: true,
            window_min_size: Some(size(px(MIN_WIDTH), px(MIN_HEIGHT))),
            app_owns_titlebar_drag: true,
            titlebar: Some(TitlebarOptions {
                title: Some(t!("gamesettings-window-title").into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_decorations: Some(WindowDecorations::Client),
            window_background: crate::theme::active().effects.window,
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            let view = cx.new(|cx| GameSettingsWindow::new(shell, tab, window, cx));
            cx.new(|cx| Root::new(crate::window_blur::wrap(view, cx), window, cx))
        })
        .ok()
    }

    fn new(shell: Entity<Shell>, tab: Tab, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = vec![cx.observe(&shell, |this, shell, cx| {
            if SHOW_ROBLOX.swap(false, std::sync::atomic::Ordering::Relaxed) {
                this.tab = Tab::Roblox;
                cx.notify();
            }
            // Undo, redo and the Properties panel change the place under us.
            let fresh = {
                let s = shell.read(cx);
                LocalDraft::read(&s.dom, &s.database)
            };
            if this.local.rebase(fresh) {
                this.reseed = true;
                cx.notify();
            }
        })];
        let inputs = Self::make_inputs(window, &mut subscriptions, cx);
        let project_inputs = Self::make_project_inputs(window, &mut subscriptions, cx);
        let project = build_tab::ProjectDraft::load(&shell.read(cx).path);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let local = {
            let s = shell.read(cx);
            LocalDraft::read(&s.dom, &s.database)
        };
        let tab = std::env::var("RBX_STUDIO_GAME_SETTINGS_TAB")
            .ok()
            .and_then(|name| {
                let name = name.replace(' ', "");
                Tab::ALL.into_iter().find(|t| format!("{t:?}") == name)
            })
            .unwrap_or(tab);
        SHOW_ROBLOX.store(false, std::sync::atomic::Ordering::Relaxed);
        cx.defer_in(window, |this: &mut Self, _, cx| this.refresh_roblox_copies(cx));
        GameSettingsWindow {
            shell,
            tab,
            local,
            notice: None,
            inputs,
            invalid: BTreeMap::new(),
            project,
            project_inputs,
            project_invalid: Vec::new(),
            reseed: true,
            focus,
            scroll: ScrollHandle::new(),
            roblox_copies: Vec::new(),
            _subscriptions: subscriptions,
        }
    }

    fn set_local(&mut self, index: usize, value: wavey_dom::Variant, cx: &mut Context<Self>) {
        self.local.set(index, value);
        self.notice = None;
        cx.notify();
    }
}
