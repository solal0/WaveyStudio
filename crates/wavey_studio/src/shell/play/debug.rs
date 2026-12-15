//! Script debugging inside a Play session: the editor's half.
//!
//! A game script can't be stopped from outside or read its own locals
//! (Roblox's `debug` library has no `getlocal`), so when Play publishes,
//! every script with breakpoints is rewritten with hooks
//! (`wavey_play::instrument`, through `session::instrument_scripts`). A hook
//! reports to the probe's `__rbxnative_debug` module, which stops that
//! thread at an active breakpoint or after a step and waits for the editor.
//! Other threads, physics and rendering keep going: only the stopped
//! script waits, where Studio freezes the whole session.
//!
//! - **Breakpoints** active when Play starts are built into the published
//!   copy, so code that runs at startup stops too. Turning one on or off,
//!   adding or removing one in a debugged script reaches the game at once
//!   (`play_debug_sync`, an `wavey_play::protocol::CommandBody::DebugSet` per
//!   side, filtered by each breakpoint's Trigger At contexts). Conditions
//!   and log messages are compiled into the copy, so editing one, or adding
//!   breakpoints to a script that had none, takes effect at the next Play;
//!   Output says so.
//! - **Pauses** (`Uplink::Paused`) open the script at the line and fill the
//!   Watch and Call Stack docks through `shell::debugging`'s Play backend.
//!   Only the paused frame has variables (the hook captures its locals).
//!   Watch expressions are evaluated in the game (`DebugWatch`): any Luau
//!   on the server, names and fields on the client (no `loadstring` there).

use std::collections::HashSet;

use gpui_kit::*;
use wavey_dom::Ref;
use wavey_play::instrument::resolve_line;
use wavey_play::protocol::{CommandBody, DebugLine, Side};

use super::super::Shell;
use super::session::{DebugScript, PLAY_SOURCE};
use crate::command_bar::Feedback;

#[derive(Default)]
pub(crate) struct PlayDebug {
    /// The scripts the running test was published with hooks for.
    pub(super) scripts: Vec<DebugScript>,
    /// The active lines last sent to the server and to the client.
    sent: Option<(Vec<DebugLine>, Vec<DebugLine>)>,
    /// Scripts already told "applies at the next Play" this session.
    noted: HashSet<Ref>,
}

impl PlayDebug {
    fn id_of(&self, script: Ref) -> Option<&DebugScript> {
        self.scripts.iter().find(|s| s.script == script)
    }

}

impl Shell {

    pub(in crate::shell) fn play_debug_end(&mut self, cx: &mut Context<Self>) {
        let scripts: Vec<Ref> = self.play.debug.scripts.iter().map(|s| s.script).collect();
        self.play.debug = PlayDebug::default();
        self.end_play_debugging(&scripts, cx);
    }

    /// Sends each side's active breakpoint lines when they changed. Called
    /// with every gutter refresh, which follows every breakpoint change.
    pub(in crate::shell) fn play_debug_sync(&mut self) {
        if self.play.phase != super::Phase::Running {
            return;
        }
        let mut server = Vec::new();
        let mut client = Vec::new();
        let mut late = Vec::new();
        for script in self.debug.breakpoints.scripts().collect::<Vec<_>>() {
            let Some(debugged) = self.play.debug.id_of(script) else {
                if self.debug.breakpoints.of(script).any(|s| s.enabled) {
                    late.push(script);
                }
                continue;
            };
            for stored in self.debug.breakpoints.of(script).filter(|s| s.enabled) {
                let Some(line) = resolve_line(&debugged.lines, stored.breakpoint.line) else {
                    continue;
                };
                let at = DebugLine {
                    script: debugged.id,
                    line,
                };
                if stored.contexts.server {
                    server.push(at);
                }
                if stored.contexts.client {
                    client.push(at);
                }
            }
        }
        for script in late {
            if self.play.debug.noted.insert(script) {
                let name = crate::script_editor::source::label(self.edit_dom(), script)
                    .unwrap_or_default();
                self.output.push(
                    PLAY_SOURCE,
                    Feedback::Output(format!(
                        "Breakpoints in {name} apply from the next Play: scripts are prepared \
                         for debugging when Play starts."
                    )),
                );
            }
        }
        let lines = (server, client);
        if self.play.debug.sent.as_ref() == Some(&lines) {
            return;
        }
        if let Some(link) = self.play.link.as_ref() {
            link.channel.send(CommandBody::DebugSet {
                side: Side::Server,
                lines: lines.0.clone(),
            });
            link.channel.send(CommandBody::DebugSet {
                side: Side::Client,
                lines: lines.1.clone(),
            });
            self.play.debug.sent = Some(lines);
        }
    }

    /// A breakpoint's condition or log message changed during a test: the
    /// published copy still has the old one compiled in.
    pub(in crate::shell) fn play_debug_edited(&mut self, script: Ref) {
        if self.play.phase == super::Phase::Running && self.play.debug.id_of(script).is_some() {
            self.output.push(
                PLAY_SOURCE,
                Feedback::Output(
                    "Breakpoint conditions and log messages apply from the next Play; turning \
                     breakpoints on and off applies now."
                        .to_owned(),
                ),
            );
        }
    }

}
