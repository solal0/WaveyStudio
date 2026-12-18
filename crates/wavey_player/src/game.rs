//! One running game: a `wavey_sim::Session` with a server and the local
//! player, exactly as the editor's Play (local) runs it.

use std::path::Path;

use wavey_dom::WeakDom;
use wavey_sim::{Input, LineKind, Peer, Session};

/// A line a script printed, warned or errored.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub client: bool,
    pub kind: LineKind,
    pub text: String,
}

pub struct Game {
    pub session: Session,
    pub name: String,
    /// The game hides Roblox's default interface (the escape menu here).
    pub hide_roblox_ui: bool,
    frames: u64,
    /// What the local player hears, once [`Game::play_sound`] opened an
    /// output.
    sound: Option<wavey_audio::Mixer>,
    /// Every line [`Game::take_lines`] hands out is also written here.
    log: crate::log::Log,
    /// The project the scene came from, mounted while the game runs.
    _project: Option<crate::content::Project>,
}

/// The local player's id: stable, offline, never a Roblox account (§9.6).
pub const LOCAL_USER_ID: i64 = 1;

impl Game {
    /// Reads `scene` (`.wavey`, `.rbxl` or `.rbxlx`).
    pub fn load(scene: &Path) -> Result<WeakDom, String> {
        wavey_sim::load::read_place(scene)
    }

    /// Starts `dom` as a game, with `player` joined.
    pub fn start(dom: WeakDom, name: &str, player: &str) -> Result<Game, String> {
        Game::start_in(dom, name, player, None, None)
    }

    /// [`Game::start`] with the game's project files, for `Wavey.Data`,
    /// `Wavey.Assets` and `wavey://` content, and its save folder for
    /// `Wavey.Save` and DataStores (`None`: DataStores in memory only and
    /// `Wavey.Save` unavailable).
    pub fn start_in(
        dom: WeakDom,
        name: &str,
        player: &str,
        project: Option<crate::content::Project>,
        saves: Option<std::path::PathBuf>,
    ) -> Result<Game, String> {
        // The Player is always the Wavey profile: of Roblox, only content
        // is downloaded (and kept), as in Studio.
        wavey_net::set_profile(wavey_net::Profile::Wavey);
        let mut session = Session::new(dom)?;
        // A Game Build's own copy of Roblox content first (D-24).
        session.set_fetcher(std::sync::Arc::new(wavey_assets::project::KeptFirst(
            wavey_viewer::web_fetcher(),
        )));
        session.set_services(wavey_lua::server::Services {
            web_lookups: false,
            data_file: saves
                .as_ref()
                .map(|saves| saves.join("datastores").join("store.json")),
            saves,
            project: project.as_ref().map(|p| p.content.clone()),
            ..Default::default()
        });
        session.set_join_after(wavey_sim::JOIN_AFTER);
        session.start();
        // The same R15 noob Studio plays as, not the sim's R6 blocks.
        session.join(player, LOCAL_USER_ID, wavey_sim::character::noob_r15())?;
        if let Some(client) = session.sim_mut(Peer::Client(0)) {
            client.watch_view_changes();
        }
        let hide_roblox_ui = project.as_ref().is_some_and(|p| p.hide_roblox_ui);
        if hide_roblox_ui {
            session.hide_roblox_ui();
        }
        Ok(Game {
            session,
            name: name.to_owned(),
            hide_roblox_ui,
            frames: 0,
            sound: None,
            log: crate::log::Log::default(),
            _project: project,
        })
    }

    /// Writes the game's lines to `latest.log` in `dir` from now on.
    pub fn open_log(&mut self, dir: Option<&Path>) {
        self.log = crate::log::Log::open(dir);
    }

    /// Plays the local player's sound on the default output from now on
    /// (no device: silent, never an error).
    pub fn play_sound(&mut self) {
        self.sound = Some(wavey_audio::Mixer::new(1.0, None));
    }

    /// One 60 Hz frame of simulation, and what the local player hears of
    /// it. The client's rendered audio graph is taken every frame, heard or
    /// not, so it never piles up.
    pub fn step(&mut self) {
        self.session.step();
        self.frames += 1;
        if let Some(client) = self.session.sim(Peer::Client(0)) {
            let graph = client.take_audio();
            if let Some(sound) = &self.sound {
                sound.update(client.voices(), graph, true);
            }
        }
    }

    /// Ends the game as Studio's Stop does (spec §9.4 step 10): players
    /// leave, `BindToClose` runs, so what the game saves on the way out is
    /// saved. Its last lines go to the log.
    pub fn shutdown(&mut self) {
        self.session.shutdown();
        self.take_lines();
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    pub fn input(&mut self, input: Input) {
        self.session.input(0, input);
    }

    /// The local client's simulation.
    pub fn client(&self) -> Option<std::cell::Ref<'_, WeakDom>> {
        self.session.sim(Peer::Client(0)).map(|sim| sim.dom())
    }

    /// Lines scripts wrote since the last call (also written to the log).
    pub fn take_lines(&mut self) -> Vec<Line> {
        let mut lines = Vec::new();
        for (peer, output) in self.session.take_output() {
            for (text, kind) in output.lines().iter().zip(output.kinds()) {
                let line = Line {
                    client: matches!(peer, Peer::Client(_)),
                    kind: *kind,
                    text: text.clone(),
                };
                self.log.line(&format_line(&line));
                lines.push(line);
            }
        }
        lines
    }
}

/// One line as the log shows it.
pub fn format_line(line: &Line) -> String {
    let side = if line.client { "C" } else { "S" };
    let tag = match line.kind {
        LineKind::Print => "",
        LineKind::Warn => "warn: ",
        LineKind::Error => "error: ",
    };
    format!("[{side}] {tag}{}", line.text)
}
