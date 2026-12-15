//! Starting the platform's shaper at Play and pushing applied conditions
//! to it (`wavey_play::netsim`): Linux runs the client inside its namespace,
//! macOS and Windows shape the client's UDP ports machine-wide.

use wavey_play::netsim::NetConditions;

use crate::command_bar::Feedback;
use crate::shell::play::session::PLAY_SOURCE;
use crate::shell::Shell;

impl Shell {
    /// Sends `conditions` to the shaper the running client is in; the
    /// reason when that failed.
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    pub(super) fn network_push(&mut self, conditions: &NetConditions) -> Option<String> {
        let shaper = self.play.network.shaper.as_mut()?;
        let error = shaper.apply(conditions).err()?;
        let text = t!("play2-shaper-change-failed", error = error);
        self.output
            .push(PLAY_SOURCE, Feedback::Warning(text.clone()));
        Some(text)
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    pub(super) fn network_push(&mut self, _conditions: &NetConditions) -> Option<String> {
        None
    }

}

/// Why this platform has no Network Simulator, for the tile's tooltip.
pub(in crate::shell) fn unsupported() -> Option<&'static str> {
    if cfg!(any(target_os = "linux", target_os = "macos", windows)) {
        None
    } else {
        Some(t!("play2-shaper-unsupported"))
    }
}

/// What the next shaped Play still asks for, as the footnote's sentence and
/// the tooltip's clause, or `None` once it won't ask. Windows starts its
/// elevated helper once per editor window and keeps it until the window goes;
/// macOS installs its helper once (and again after it changes).
pub(in crate::shell) fn elevation(helper_running: bool) -> Option<(&'static str, &'static str)> {
    if helper_running {
        None
    } else if cfg!(windows) {
        Some((
            t!("play2-net-footnote-first-windows"),
            t!("play2-net-needs-first-windows"),
        ))
    } else if cfg!(target_os = "macos") && !helper_current() {
        Some((
            t!("play2-net-footnote-first-macos"),
            t!("play2-net-needs-first-macos"),
        ))
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
fn helper_current() -> bool {
    wavey_play::netsim::dummynet::helper_current()
}

#[cfg(not(target_os = "macos"))]
fn helper_current() -> bool {
    false
}

/// What shaping needs on this platform, for the tile's tooltip.
pub(in crate::shell) fn prerequisite(helper_running: bool) -> Option<String> {
    let elevation = elevation(helper_running).map(|(_, clause)| clause);
    if cfg!(windows) {
        let shipped = t!("play2-net-needs-shipped");
        Some(match elevation {
            Some(e) => t!("play2-net-needs-both", shipped = shipped, first = e),
            None => shipped.to_owned(),
        })
    } else {
        elevation.map(str::to_owned)
    }
}
