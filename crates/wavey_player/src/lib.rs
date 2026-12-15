//! Wavey Player: runs a game made in Wavey with no editor, no GPUI, no Roblox
//! and no network (spec §9). The same engine as the editor's Play:
//! `wavey_sim::Session` simulates, `wavey_viewer::Headless` draws.
//!
//! It finds the game (§9.3: a Game Build's `data/game.wavepack`, else what
//! it is named), runs it as a server with one local player, draws it in a
//! window with keyboard, mouse and sound, and runs it headless for
//! `--smoke-test`. Still to come: the settings page, gamepads.

pub mod cli;
pub mod content;
pub mod game;
pub mod input;
pub mod log;
pub mod menu;
pub mod smoke;
pub mod window;

/// The Player's version, as `--version` prints it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
