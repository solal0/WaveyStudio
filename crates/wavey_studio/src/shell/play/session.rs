//! The pure half of a Play session: why it ended, the stats lines, and the
//! viewport rect a client window is embedded at. No GPUI here.

use wavey_dom::Ref;
use wavey_play::protocol::Side;

pub(crate) const PLAY_SOURCE: &str = "Play";

/// A script published with debugger hooks (`wavey_play::instrument`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DebugScript {
    /// The id its hooks report, from 1.
    pub(crate) id: u32,
    /// The script in the edited place (the copy keeps its refs).
    pub(crate) script: Ref,
    /// Where a breakpoint can stop (`Instrumented::lines`).
    pub(crate) lines: Vec<u32>,
}

/// Why a session ended; shown in Output as `PLAY_SOURCE` Output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StopReason {
    /// Stop pressed.
    Stopped,
}

impl StopReason {
    pub(crate) fn message(&self) -> String {
        match self {
            StopReason::Stopped => t!("play2-stopped").to_owned(),
        }
    }
}

/// `wavey_play::embed::Rect` exists on Linux and Windows only; elsewhere an identical
/// local struct stands in so this module builds everywhere.
pub(crate) mod rbx_play_rect {
    #[cfg(any(target_os = "linux", windows))]
    pub(crate) use wavey_play::embed::Rect;

    #[cfg(not(any(target_os = "linux", windows)))]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) struct Rect {
        pub x: i32,
        pub y: i32,
        pub width: u32,
        pub height: u32,
    }
}

/// The Test ribbon's one-line summary of a side's `Metrics`, the most
/// telling numbers first; parts the side did not report are left out.
/// Client: "60 fps · 45 ms ping · 812 MB"; server: "60 Hz · 1 player · 412 MB".
pub(crate) fn stats_line(side: Side, metrics: &wavey_play::protocol::Metrics) -> String {
    let mut parts = Vec::new();
    if let Some(fps) = metrics.fps {
        parts.push(match side {
            Side::Client => t!("play2-stats-fps", value = fps.round()),
            Side::Server => format!("{} Hz", fps.round()),
        });
    }
    if let Some(ping) = metrics.ping_ms {
        parts.push(t!("play2-stats-ping-short", value = ping.round()));
    }
    if let Some(players) = metrics.players {
        parts.push(tn!(players, "play2-stats-player-count"));
    }
    if let Some(memory) = metrics.memory_mb {
        parts.push(t!("play2-stats-memory-short", value = memory.round()));
    }
    if parts.is_empty() {
        "\u{2014}".to_owned()
    } else {
        parts.join(" \u{b7} ")
    }
}

/// Every reported number of a side, one per line, for the readout's tooltip.
pub(crate) fn stats_details(metrics: &wavey_play::protocol::Metrics) -> String {
    let mut lines = Vec::new();
    let mut push = |label: &str, value: Option<f64>, unit: &str| {
        if let Some(value) = value {
            let value = format!("{value:.1}{unit}");
            lines.push(t!("play2-stats-entry", label = label, value = value));
        }
    };
    let megabytes = format!(" {}", t!("play2-unit-megabytes"));
    let rate = format!(" {}", t!("play2-unit-kilobytes-per-second"));
    push(t!("play2-stats-frame-rate"), metrics.fps, "/s");
    push(t!("play2-stats-physics-rate"), metrics.physics_fps, "/s");
    push(t!("play2-stats-frame-time"), metrics.frame_ms, " ms");
    push(t!("play2-stats-ping"), metrics.ping_ms, " ms");
    push(t!("play2-stats-memory"), metrics.memory_mb, &megabytes);
    push(t!("play2-stats-sent"), metrics.send_kbps, &rate);
    push(t!("play2-stats-received"), metrics.receive_kbps, &rate);
    if let Some(instances) = metrics.instances {
        lines.push(t!("play2-stats-instances", count = instances));
    }
    if let Some(players) = metrics.players {
        lines.push(t!("play2-stats-players", count = players));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests;
