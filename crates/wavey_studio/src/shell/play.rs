//! Play: starts Local Run (`shell::local_run`), Wavey's own simulation.
//! What is left here is the Play state the toolbar and the Network
//! popover read (phase, stats, network presets) and stopping a session.

pub(crate) mod debug;
pub(crate) mod live;
#[cfg(target_os = "macos")]
mod mac;
pub(in crate::shell) mod network;
mod server_authority;
pub(crate) mod session;
mod veil;

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;
use wavey_play::channel::ChannelServer;
use wavey_play::launch::ClientProcess;
use wavey_play::protocol::Token;

use super::Shell;
use crate::command_bar::Feedback;
use session::{StopReason, PLAY_SOURCE};

/// Event/health poll interval while running.
pub(super) const POLL: Duration = Duration::from_millis(100);

#[cfg(any(target_os = "linux", windows))]
const EMBED_TIMEOUT: Duration = Duration::from_secs(90);

/// Where the viewport is, for embedding: the native window it is drawn in
/// (X11 id or `HWND`) and its rect there in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EmbedTarget {
    pub(crate) window: crate::pointer_lock::WindowId,
    pub(crate) rect: session::rbx_play_rect::Rect,
    /// Corner radius to cut, in physical pixels: a simulated device's
    /// rounded screen, 0 for the whole panel.
    pub(crate) corner: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Phase {
    Idle,
    /// A start step in progress.
    Starting(&'static str),
    Running,
}

/// The channel to a running client, open from the first Play until quit.
struct Link {
    channel: Rc<ChannelServer>,
}

/// One running Play.
struct Session {
    _token: Token,
    #[cfg(any(target_os = "linux", windows))]
    embedded: Option<wavey_play::embed::Embedded>,
    /// Gives the embedded client the keyboard when it is clicked.
    #[cfg(any(target_os = "linux", windows))]
    focus: Option<wavey_play::embed::FocusFollow>,
    client: ClientProcess,
    last_rect: Option<session::rbx_play_rect::Rect>,
    /// `EmbedTarget::corner` of `last_rect`. Only an embedded client has
    /// corners to cut.
    #[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
    corner: u32,
    /// The embedded window is hidden because another document (Scripts,
    /// UI Editor, Animation) took the room the 3D view had.
    #[cfg(any(target_os = "linux", windows))]
    hidden: bool,
}

/// The latest `Uplink::Stats` of each side, shown in the Test ribbon.
#[derive(Debug, Default)]
pub(super) struct PlayStats {
    pub(super) server: Option<wavey_play::protocol::Metrics>,
    pub(super) client: Option<wavey_play::protocol::Metrics>,
}

pub(super) struct Play {
    pub(super) phase: Phase,
    /// The editor window Play was pressed in (X11 id or `HWND`); the client
    /// is embedded there, over the 3D view.
    main_window: Option<crate::pointer_lock::WindowId>,
    /// The same window as GPUI knows it, for `gpui_base::occlusion`.
    gpui_window: Option<gpui_kit::WindowId>,
    /// The running server's `game.JobId`, once its hello arrived.
    pub(super) job_id: Option<String>,
    /// The Client/Server views of the running game (`play::live`).
    pub(super) live: live::Live,
    /// The scripts debugged in this test (`play::debug`).
    pub(super) debug: debug::PlayDebug,
    /// The Network Simulator (`play::network`).
    pub(super) network: network::NetworkSim,
    /// Each side's performance, as last reported.
    pub(super) stats: PlayStats,
    /// The window's scale factor when Play was pressed, to turn popups'
    /// logical bounds into the embedded window's device pixels.
    scale: f32,
    /// The holes last cut out of the embedded window (`play_update_holes`).
    #[cfg(any(target_os = "linux", windows))]
    holes: Vec<wavey_play::embed::Rect>,
    link: Option<Link>,
    session: Option<Session>,
    poll: Option<Task<()>>,
    /// Bumped by every start and stop, so a start chain still in flight
    /// notices it was cancelled.
    attempt: u64,
    /// The window `RBX_PLAY_EMBED_TEST` embedded, once attached.
    #[cfg(windows)]
    embed_test: Option<EmbedTest>,
}

/// `Shell::play_embed_test`'s window, kept where `play_update_holes` finds
/// it like a running session's.
#[cfg(windows)]
struct EmbedTest {
    embedded: wavey_play::embed::Embedded,
    rect: session::rbx_play_rect::Rect,
    corner: u32,
}

impl Play {
    pub(super) fn new(network_presets: Vec<crate::settings::SavedNetworkPreset>) -> Self {
        Play {
            network: network::NetworkSim::new(network_presets),
            phase: Phase::Idle,
            main_window: None,
            gpui_window: None,
            live: live::Live::new(),
            debug: debug::PlayDebug::default(),
            stats: PlayStats::default(),
            scale: 1.0,
            #[cfg(any(target_os = "linux", windows))]
            holes: Vec::new(),
            job_id: None,
            link: None,
            session: None,
            poll: None,
            attempt: 0,
            #[cfg(windows)]
            embed_test: None,
        }
    }
}

impl Shell {
    /// Play: Local Run.
    pub(in crate::shell) fn play_start(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.play_local(cx);
    }

    /// wavey: the Test tab's Play tile: whatever its Mode menu picked.
    pub(in crate::shell) fn play_mode_start(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use super::local_run::PlayMode;
        match self.play.live.local.mode {
            PlayMode::Play => self.play_start(window, cx),
            PlayMode::PlayHere => self.play_here(cx),
            PlayMode::Run => self.run_local(cx),
            PlayMode::ServerClients => self.server_and_clients(cx),
        }
    }

    /// `RBX_PLAY_EMBED_TEST=<exe>` (see `wavey_play::embed::win32`): embeds
    /// that program's window over the 3D view the way Play embeds Roblox,
    /// and keeps it on the view as it moves, so the z-order against the
    /// editor's own swap chain can be checked where Roblox can't run.
    #[cfg(windows)]
    pub(in crate::shell) fn play_embed_test(&mut self, window: &Window, cx: &mut Context<Self>) {
        if std::env::var_os(wavey_play::embed::EMBED_TEST_VARIABLE).is_none() {
            return;
        }
        self.play.main_window = crate::pointer_lock::window_id(window);
        self.play.gpui_window = Some(window.window_handle().window_id());
        self.play.scale = window.scale_factor();
        cx.spawn(async move |this, cx| {
            let target = loop {
                cx.background_executor().timer(POLL).await;
                match this.update(cx, |shell, cx| shell.play_embed_target(cx)) {
                    Ok(Some(target)) => break target,
                    Ok(None) => continue,
                    Err(_) => return,
                }
            };
            let attached = cx
                .background_spawn(async move {
                    wavey_play::embed::Embedded::attach(
                        target.window,
                        target.rect,
                        &[],
                        EMBED_TIMEOUT,
                        &|| None,
                    )
                })
                .await;
            let embedded = match attached {
                Ok(embedded) => embedded,
                Err(err) => return eprintln!("waveystudio: embed test: {err}"),
            };
            eprintln!("waveystudio: embed test: attached at {:?}", target.rect);
            let _ = this.update(cx, |shell, cx| {
                shell.play.embed_test = Some(EmbedTest {
                    embedded,
                    rect: target.rect,
                    corner: target.corner,
                });
                cx.notify();
            });
            loop {
                cx.background_executor().timer(POLL).await;
                let alive = this.update(cx, |shell, cx| {
                    let target = shell.play_embed_target(cx);
                    let test = shell.play.embed_test.as_mut()?;
                    let target = target.filter(|_| test.embedded.alive())?;
                    if target.rect != test.rect {
                        let _ = test.embedded.set_rect(target.rect);
                        test.rect = target.rect;
                    }
                    test.corner = target.corner;
                    shell.play_update_holes();
                    Some(())
                });
                if !matches!(alive, Ok(Some(()))) {
                    let _ = this.update(cx, |shell, _| shell.play.embed_test = None);
                    return;
                }
            }
        })
        .detach();
    }

    /// One poll of a running session; false once it is over.
    /// Where the client goes: the 3D view's panel in the window Play was
    /// pressed in, once that panel has been laid out.
    fn play_embed_target(&self, cx: &App) -> Option<EmbedTarget> {
        let window = self.play.main_window?;
        let view = self.viewport.read(cx);
        let (x, y, width, height) = view.panel_rect();
        if width == 0 || height == 0 {
            return None;
        }
        // A simulated device's screen at 1:1 rather than the whole panel.
        let panel = crate::device_sim::Rect {
            x: i32::try_from(x).ok()?,
            y: i32::try_from(y).ok()?,
            width,
            height,
        };
        let rect = view.play_rect(panel);
        let corner = match rect == panel {
            true => 0,
            false => (crate::device_sim::SCREEN_RADIUS * self.play.scale).round() as u32,
        };
        Some(EmbedTarget {
            window,
            rect: session::rbx_play_rect::Rect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            },
            corner,
        })
    }

    /// Sends `body` down the open link; its command id, or `None` with no
    /// link.
    pub(in crate::shell) fn play_send(
        &self,
        body: wavey_play::protocol::CommandBody,
    ) -> Option<u64> {
        self.play.link.as_ref().map(|link| link.channel.send(body))
    }

    /// Presses on the keyboard cover (`cover`, client pixels: x, y, width,
    /// height; zero height while it is down) leave the keyboard with the
    /// client, see `FocusFollow::keep_client_focus_in`.
    pub(in crate::shell) fn play_keep_focus_for_cover(&self, cover: [u32; 4]) {
        #[cfg(any(target_os = "linux", windows))]
        if let Some(running) = &self.play.session {
            if let (Some(focus), Some(client)) = (&running.focus, running.last_rect) {
                let [x, y, width, height] = cover;
                let keep = (height > 0).then(|| wavey_play::embed::Rect {
                    x: client.x + x as i32,
                    y: client.y + y as i32,
                    width,
                    height,
                });
                focus.keep_client_focus_in(keep);
            }
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        let _ = cover;
    }

    /// The embedded client while it is shown over the 3D view.
    #[cfg(any(target_os = "linux", windows))]
    pub(in crate::shell) fn play_embedded(&self) -> Option<&wavey_play::embed::Embedded> {
        let running = self.play.session.as_ref()?;
        running.embedded.as_ref().filter(|_| !running.hidden)
    }

    /// What the MCP input tools reach a running playtest through: its
    /// probe, and the embedded client's window while the 3D view shows it.
    pub(in crate::shell) fn play_input(&self) -> Option<crate::mcp::PlayInput> {
        if !matches!(self.play.phase, Phase::Running) {
            return None;
        }
        // Without an embedded window (macOS) the session only gates the probe.
        #[cfg_attr(not(any(target_os = "linux", windows)), allow(unused_variables))]
        let running = self.play.session.as_ref()?;
        Some(crate::mcp::PlayInput::Client(crate::mcp::ClientInput {
            probe: self.play.link.as_ref()?.channel.requester(),
            #[cfg(any(target_os = "linux", windows))]
            window: running
                .embedded
                .as_ref()
                .filter(|_| !running.hidden)
                .map(|embedded| embedded.window()),
        }))
    }

    /// A window is embedded over the 3D view (a running Play, or
    /// `RBX_PLAY_EMBED_TEST`), so popups need cutting out of it each frame.
    #[cfg(any(target_os = "linux", windows))]
    pub(in crate::shell) fn play_embedding(&self) -> bool {
        #[cfg(windows)]
        if self.play.embed_test.is_some() {
            return true;
        }
        self.play.phase == Phase::Running
    }

    /// Nothing is ever embedded on macOS: Play runs in its own window.
    #[cfg(not(any(target_os = "linux", windows)))]
    pub(in crate::shell) fn play_embedding(&self) -> bool {
        false
    }

    /// Cuts the editor's popups out of the embedded game window, so they
    /// show above it (`gpui_base::occlusion` records where they were
    /// painted). Called after every frame while embedded and on each poll.
    #[cfg(any(target_os = "linux", windows))]
    pub(in crate::shell) fn play_update_holes(&mut self) {
        let embedded = self.play.session.as_ref().and_then(|running| {
            let embedded = running.embedded.as_ref().filter(|_| !running.hidden)?;
            Some((embedded, running.last_rect?, running.corner))
        });
        #[cfg(windows)]
        let embedded = embedded.or_else(|| {
            let test = self.play.embed_test.as_ref()?;
            Some((&test.embedded, test.rect, test.corner))
        });
        let (Some(window), Some((embedded, rect, corner))) = (self.play.gpui_window, embedded)
        else {
            return;
        };
        let scale = self.play.scale;
        let mut holes: Vec<wavey_play::embed::Rect> = gpui_base::occlusion::rects(window)
            .into_iter()
            .filter_map(|bounds| {
                let left = (f32::from(bounds.origin.x) * scale).floor() as i32 - rect.x;
                let top = (f32::from(bounds.origin.y) * scale).floor() as i32 - rect.y;
                let width = (f32::from(bounds.size.width) * scale).ceil() as i32;
                let height = (f32::from(bounds.size.height) * scale).ceil() as i32;
                let right = (left + width).min(rect.width as i32);
                let bottom = (top + height).min(rect.height as i32);
                let (left, top) = (left.max(0), top.max(0));
                (right > left && bottom > top).then(|| wavey_play::embed::Rect {
                    x: left,
                    y: top,
                    width: (right - left) as u32,
                    height: (bottom - top) as u32,
                })
            })
            .collect();
        holes.extend(
            crate::device_sim::corner_holes(rect.width, rect.height, corner)
                .into_iter()
                .map(|hole| wavey_play::embed::Rect {
                    x: hole.x,
                    y: hole.y,
                    width: hole.width,
                    height: hole.height,
                }),
        );
        if holes != self.play.holes && embedded.set_holes(&holes).is_ok() {
            self.play.holes = holes;
        }
    }

    /// The ribbon's Stop tile and every automatic stop.
    pub(in crate::shell) fn play_stop(&mut self, reason: StopReason, cx: &mut Context<Self>) {
        self.play.attempt += 1;
        self.play.poll = None;
        self.live_end(cx);
        self.play_debug_end(cx);
        self.playtests_session_end(cx);
        #[cfg(any(target_os = "linux", windows))]
        self.play.holes.clear();
        if let Some(running) = self.play.session.take() {
            // Tell that session's server to close, so the next Play can't be
            // matched into it; its probe still holds the current token.
            if let Some(link) = &self.play.link {
                link.channel
                    .send(wavey_play::protocol::CommandBody::Shutdown);
                link.channel.end_requests();
            }
            // Hidden before the client is killed and the window handed back
            // to the root, so nothing flashes on the desktop.
            #[cfg(any(target_os = "linux", windows))]
            #[cfg_attr(windows, allow(clippy::drop_non_drop))]
            drop(running.focus);
            #[cfg(any(target_os = "linux", windows))]
            if let Some(embedded) = &running.embedded {
                embedded.hide();
            }
            drop(running.client);
            #[cfg(any(target_os = "linux", windows))]
            drop(running.embedded);
            // The player on macOS is often Roblox's own tray process rather
            // than one Play started, and left alone it sits on a "kicked"
            // dialog once the server shuts down.
            #[cfg(target_os = "macos")]
            wavey_play::mac_client::quit();
        }
        // macOS: one helper connection per Play, closed here so its rules go
        // with the test. The installed helper means reconnecting costs no
        // prompt (Linux keeps its namespace). Windows keeps its elevated
        // helper for the same reason, a second UAC prompt per Play, but has
        // it let go of the WinDivert driver until the next shaped Play.
        #[cfg(target_os = "macos")]
        {
            self.play.network.shaper = None;
        }
        #[cfg(windows)]
        {
            let idled = self
                .play
                .network
                .shaper
                .as_mut()
                .map(|shaper| shaper.idle());
            if matches!(idled, Some(Err(_))) {
                self.play.network.shaper = None;
            }
        }
        self.play.job_id = None;
        self.play.stats = PlayStats::default();
        let message = reason.message();
        crate::activity::info(format_args!("Play ended: {message}"));
        self.output.push(PLAY_SOURCE, Feedback::Output(message));
        self.play.phase = Phase::Idle;
        self.device_play_changed(cx);
        cx.notify();
    }
}
