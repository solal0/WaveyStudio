//! The splash a bare `waveystudio` shows while start-up reads the keychain:
//! a wave rolls in from the lower left and the Wavey tile pops up on its
//! crest. `main` opens it before loading starts, awaits [`Splash::finished`]
//! once loading is done, and the splash closes itself as soon as the next
//! window's root view exists, so the app never has zero windows (GPUI's
//! Linux back ends quit then).

use std::cell::Cell;
use std::f32::consts::PI;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use gpui_kit::component::{Icon, Root};
use gpui_kit::*;

use crate::tokens;

/// The wave behind it, painted as a mask in the brand blue.
const WAVE: &[u8] = br#"<svg viewBox="0 0 64 24" xmlns="http://www.w3.org/2000/svg"><path d="M0 24V14C8 14 12 4 22 4C30 4 32 12 27 14C34 15 40 8 48 9C56 10 60 14 64 14V24Z" fill="white"/></svg>"#;
const WAVE_SIZE: (f32, f32) = (240., 90.);
const BRAND: u32 = 0x1a9bf0;
const TILE_SIZE: f32 = 120.;
const WINDOW_SIZE: (f32, f32) = (300., 220.);

/// The motion, then a short rest on the finished mark so it registers
/// before the window goes. Together they stay under Chee's one second.
const MOTION: Duration = Duration::from_millis(820);
const REST: Duration = Duration::from_millis(120);
/// A splash that never painted (no compositor frame, a hung GPU) must not
/// hold start-up hostage.
const GIVE_UP: Duration = Duration::from_secs(2);

static TILE: LazyLock<Option<Arc<RenderImage>>> = LazyLock::new(|| {
    // The app icon, in colour: GPUI paints an SVG as a one-colour mask.
    let tile = image::imageops::resize(
        crate::shell::chrome::app_icon(),
        256,
        256,
        image::imageops::FilterType::Lanczos3,
    );
    let (width, height) = tile.dimensions();
    crate::render_image::to_render_image(tile.into_raw(), width, height)
});

/// Cubic ease-in-out: slow away from the distance, slow into place.
fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    if t < 0.5 {
        4. * t * t * t
    } else {
        1. - (-2. * t + 2.).powi(3) / 2.
    }
}

/// Where the wave is `t` of the way through: rolling up from the lower
/// left with a tilt that straightens as it lands.
fn wave_pose(t: f32) -> Transformation {
    let e = ease_in_out((t / 0.7).min(1.));
    let away = 1. - e;
    Transformation::rotate(radians(-0.12 * PI * away)).with_translation(point(
        px(-WAVE_SIZE.0 * 0.9 * away),
        px(WAVE_SIZE.1 * 0.8 * away),
    ))
}

/// How big the tile is `t` of the way through, as a share of its size: it
/// waits for the wave, then springs up past full size and settles.
fn tile_scale(t: f32) -> f32 {
    let u = ((t - 0.3) / 0.7).clamp(0., 1.);
    // easeOutBack: overshoots by about a tenth before it settles.
    let (c1, c3) = (1.70158, 2.70158);
    1. + c3 * (u - 1.).powi(3) + c1 * (u - 1.).powi(2)
}

struct SplashView {
    /// Set on the first paint, not at open: mapping the window takes a
    /// moment, and the motion should start where it can be seen.
    started: Option<Instant>,
    done: Rc<Cell<bool>>,
    _close_on_next_window: Subscription,
}

impl Render for SplashView {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let started = *self.started.get_or_insert_with(Instant::now);
        let elapsed = started.elapsed();
        let reduced = tokens::reduced_motion();
        let t = if reduced {
            1.
        } else {
            elapsed.as_secs_f32() / MOTION.as_secs_f32()
        };
        if reduced || elapsed >= MOTION + REST {
            self.done.set(true);
        } else {
            window.request_animation_frame();
        }

        let wave = Icon::empty()
            .data(WAVE)
            .w(px(WAVE_SIZE.0))
            .h(px(WAVE_SIZE.1))
            .text_color(rgb(BRAND))
            .transform(wave_pose(t));
        let side = px(TILE_SIZE * tile_scale(t).max(0.));
        let tile = match TILE.as_ref() {
            Some(tile) => img(tile.clone()).size(side).into_any_element(),
            None => div()
                .size(side)
                .bg(rgb(BRAND))
                .rounded(px(12.))
                .into_any_element(),
        };
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(tokens::dock())
            .border_1()
            .border_color(tokens::border())
            .rounded(tokens::radius())
            .child(
                div()
                    .absolute()
                    .left(px((WINDOW_SIZE.0 - WAVE_SIZE.0) / 2.))
                    .bottom(px(-12.))
                    .opacity(0.35)
                    .child(wave),
            )
            .child(
                div()
                    .absolute()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(tile),
            )
    }
}

/// The open splash. [`open`] gives `None` if the window could not open,
/// and start-up simply goes on without it.
pub(crate) struct Splash {
    done: Rc<Cell<bool>>,
}

impl Splash {
    /// Resolves once the logo has landed (at once under reduced motion).
    pub(crate) async fn finished(self, cx: &AsyncApp) {
        let deadline = Instant::now() + GIVE_UP;
        while !self.done.get() && Instant::now() < deadline {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
        }
    }
}

pub(crate) fn open(cx: &mut App) -> Option<Splash> {
    let size = gpui_kit::size(
        tokens::scaled_width(WINDOW_SIZE.0),
        tokens::scaled_width(WINDOW_SIZE.1),
    );
    let options = WindowOptions {
        app_id: Some(crate::APP_ID.to_owned()),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size, cx))),
        titlebar: None,
        is_resizable: false,
        is_movable: false,
        window_decorations: Some(WindowDecorations::Client),
        window_background: crate::theme::active().effects.window,
        ..Default::default()
    };
    let done = Rc::new(Cell::new(false));
    let shared = done.clone();
    cx.open_window(options, move |window, cx| {
        let splash = window.window_handle();
        // Every window after this one is built on a `Root`; deferred so the
        // new window is fully open before this, the last other one, goes.
        let close = cx.observe_new(move |_: &mut Root, _, cx| {
            cx.defer(move |cx| {
                let _ = splash.update(cx, |_, window, _| window.remove_window());
            });
        });
        cx.new(|_| SplashView {
            started: None,
            done: shared,
            _close_on_next_window: close,
        })
    })
    .ok()?;
    Some(Splash { done })
}

#[cfg(test)]
mod tests {
    use super::{ease_in_out, tile_scale, wave_pose, MOTION, REST, TILE};
    use gpui_kit::Transformation;
    use std::time::Duration;

    #[test]
    fn the_motion_lands_exactly_on_the_mark() {
        assert_eq!(wave_pose(1.), Transformation::default());
        assert_eq!(tile_scale(0.), 0.);
        assert!((tile_scale(1.) - 1.).abs() < 1e-6);
        assert!(
            (0..100).any(|i| tile_scale(i as f32 / 100.) > 1.05),
            "it springs past full size"
        );
        assert_eq!(ease_in_out(0.5), 0.5);
    }

    #[test]
    fn the_tile_decodes() {
        assert!(TILE.is_some());
    }

    #[test]
    fn it_lasts_under_a_second() {
        assert!(MOTION + REST <= Duration::from_secs(1));
    }
}
