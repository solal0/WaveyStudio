//! `--smoke-test` (spec §9.7, §10.12): run the game headless for a bounded
//! time and report as JSON. Healthy means it loaded, a player joined and no
//! script error reached the output.

use std::time::Instant;

use wavey_sim::LineKind;

use crate::game::{format_line, Game};

pub struct Report {
    pub ok: bool,
    pub json: String,
}

/// Runs `game` for `frames` frames.
pub fn run(game: &mut Game, frames: u64) -> Report {
    let started = Instant::now();
    let mut tally = Tally::default();
    for _ in 0..frames {
        game.step();
        tally.count(game);
    }
    let joined = game
        .session
        .sim(wavey_sim::Peer::Client(0))
        .is_some_and(|sim| sim.local_player().is_some());
    // What a closing game prints or breaks counts too.
    game.session.shutdown();
    tally.count(game);
    let Tally {
        errors,
        warnings,
        prints,
    } = tally;
    let ok = joined && errors.is_empty();
    let json = serde_json::json!({
        "ok": ok,
        "game": game.name,
        "frames": game.frames(),
        "simulated_seconds": game.frames() as f64 / wavey_sim::FRAME_HZ,
        "wall_seconds": started.elapsed().as_secs_f64(),
        "player_joined": joined,
        "errors": errors,
        "warnings": warnings,
        "prints": prints,
        "player_version": crate::VERSION,
    })
    .to_string();
    Report { ok, json }
}

#[derive(Default)]
struct Tally {
    errors: Vec<String>,
    warnings: u64,
    prints: u64,
}

impl Tally {
    fn count(&mut self, game: &mut Game) {
        for line in game.take_lines() {
            match line.kind {
                LineKind::Error => self.errors.push(format_line(&line)),
                LineKind::Warn => self.warnings += 1,
                LineKind::Print => self.prints += 1,
            }
        }
    }
}
