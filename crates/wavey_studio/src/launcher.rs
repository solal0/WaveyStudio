//! The launcher: Home, the window a bare `waveystudio` opens before any
//! place is loaded. What it stands on is `crate::home`.
//!
//! Home is the app's only window while it is open, so closing it quits;
//! handing over to the editor closes it without quitting.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::Root;
use gpui_kit::*;

use crate::tokens;

mod home_window;
pub(crate) mod ui;

pub(crate) use home_window::HomeWindow;
/// What the editor window needs beyond the place, held from `main` until a
/// place is picked. Taken exactly once.
pub(crate) type Boot = Rc<RefCell<Option<crate::EditorBoot>>>;

fn options(
    title: &'static str,
    size: (f32, f32),
    min: Option<(f32, f32)>,
    cx: &App,
) -> WindowOptions {
    let window_size = gpui_kit::size(tokens::scaled_width(size.0), tokens::scaled_width(size.1));
    WindowOptions {
        app_id: Some(crate::APP_ID.to_owned()),
        window_bounds: Some(WindowBounds::Windowed(crate::fit_to_screen(
            window_size,
            cx,
        ))),
        is_resizable: min.is_some(),
        window_min_size: min.map(|(w, h)| gpui_kit::size(px(w), px(h))),
        app_owns_titlebar_drag: true,
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_background: crate::theme::active().effects.window,
        ..Default::default()
    }
}

/// Home (1440×900, resizable down to 1100×700).
pub(crate) fn open_home(boot: Boot, cx: &mut App) {
    open_home_maximized(boot, false, cx);
}

/// Home's least size.
const HOME_MIN: (f32, f32) = (1100., 700.);

/// [`open_home`], maximized when `maximized` or when Home last was. A Home
/// opened again comes back where and as big as the last one was.
pub(crate) fn open_home_maximized(boot: Boot, maximized: bool, cx: &mut App) {
    let mut options = options(crate::wavey::PRODUCT, (1440., 900.), Some(HOME_MIN), cx); // wavey: name
    let last = cx.try_global::<HomeBounds>().map(|last| last.0);
    if let Some(WindowBounds::Windowed(bounds)) = last {
        options.window_bounds = Some(WindowBounds::Windowed(bounds));
    }
    // wavey: the first Home of a launch opens as the last window was.
    let saved = last
        .is_none()
        .then(|| crate::settings::Settings::load().window_state);
    if saved == Some(crate::settings::WindowState::Fullscreen) {
        let bounds = options.window_bounds.map_or_else(Bounds::default, |b| b.get_bounds());
        options.window_bounds = Some(WindowBounds::Fullscreen(bounds));
    }
    let maximized = maximized || saved == Some(crate::settings::WindowState::Maximized);
    if maximized || matches!(last, Some(WindowBounds::Maximized(_))) {
        let wanted = match last {
            Some(WindowBounds::Maximized(restore)) => restore,
            _ => options
                .window_bounds
                .map_or_else(Bounds::default, |b| b.get_bounds()),
        };
        let area = cx.primary_display().map(|display| display.visible_bounds());
        let restore = area.map_or(wanted, |area| restore_bounds(wanted, area, HOME_MIN));
        options.window_bounds = Some(WindowBounds::Maximized(restore));
    }
    let _ = cx.open_window(options, move |window, cx| {
        crate::mark_primary(window, cx);
        let view = cx.new(|cx| HomeWindow::new(boot, window, cx));
        view.update(cx, |home, cx| home.follow_bounds(window, cx));
        cx.set_global(LiveHome(view.downgrade()));
        cx.new(|cx| Root::new(crate::window_blur::wrap(view, cx), window, cx))
    });
    crate::bring_to_front(cx);
}

/// How Home's window last was, kept after it closes for the next Home.
struct HomeBounds(WindowBounds);

impl Global for HomeBounds {}

pub(super) fn remember_home_bounds(bounds: WindowBounds, cx: &mut App) {
    cx.set_global(HomeBounds(bounds));
}

/// The size a maximized Home restores to: `wanted`, unless that covers
/// (nearly) all of `area`, as a window that was never anything but
/// maximized does, where restoring would look like nothing happened. Then
/// a normal window, four fifths of the area (never under `min`), centred.
fn restore_bounds(wanted: Bounds<Pixels>, area: Bounds<Pixels>, min: (f32, f32)) -> Bounds<Pixels> {
    let full =
        wanted.size.width >= area.size.width * 0.9 || wanted.size.height >= area.size.height * 0.9;
    if !full {
        return wanted;
    }
    let fit = |share: Pixels, least: f32, most: Pixels| share.max(px(least)).min(most);
    let size = gpui_kit::size(
        fit(area.size.width * 0.8, min.0, area.size.width),
        fit(area.size.height * 0.8, min.1, area.size.height),
    );
    Bounds::new(
        point(
            area.center().x - size.width / 2.0,
            area.center().y - size.height / 2.0,
        ),
        size,
    )
}

/// The Home window last opened, while it is still open.
struct LiveHome(WeakEntity<HomeWindow>);

impl Global for LiveHome {}

/// A place file the OS asked this running app to open (Finder, `open -a`):
/// from Home as if picked there, so Home closes behind it, else in a new
/// editor window as File › Open does.
pub(crate) fn open_document(path: std::path::PathBuf, cx: &mut App) {
    let home = cx
        .try_global::<LiveHome>()
        .and_then(|live| live.0.upgrade());
    if let Some(home) = home {
        home.update(cx, |home, cx| home.open_path_later(path, cx));
        return;
    }
    if let Err(message) = crate::open_place(&path, cx) {
        eprintln!("waveystudio: {message}");
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{point, px, size, Bounds};

    use super::restore_bounds;

    /// 1920x1080 at 125 %, under the taskbar.
    fn laptop() -> Bounds<gpui_kit::Pixels> {
        Bounds::new(point(px(0.), px(0.)), size(px(1536.), px(824.)))
    }

    #[test]
    fn a_home_maximized_from_the_start_restores_to_a_smaller_window() {
        let area = laptop();
        let restored = restore_bounds(area, area, (1100., 700.));
        assert_eq!(restored.size, size(px(1228.8), px(700.)));
        assert_eq!(restored.center(), area.center());
    }

    #[test]
    fn a_home_that_was_resized_restores_to_that_size() {
        let wanted = Bounds::new(point(px(40.), px(30.)), size(px(1200.), px(720.)));
        assert_eq!(restore_bounds(wanted, laptop(), (1100., 700.)), wanted);
    }
}
