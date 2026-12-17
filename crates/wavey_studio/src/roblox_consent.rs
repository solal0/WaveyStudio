//! The user's answer to "download Roblox's content?", asked once, on Home,
//! the first time Wavey starts (Settings › Account changes it later). Wavey
//! ships none of Roblox's files: with a yes, the user's own copy is
//! downloaded from Roblox and kept on this computer; with a no, nothing of
//! Roblox's is fetched and Wavey's own stand-ins fill in.

use std::sync::atomic::{AtomicU8, Ordering};

const UNASKED: u8 = 0;
const NO: u8 = 1;
const YES: u8 = 2;

/// App-wide, like offline mode: every window reads and saves this one.
static ANSWER: AtomicU8 = AtomicU8::new(UNASKED);

/// Takes `answer` as the user's, and lets downloads through only on a yes.
pub(crate) fn load(answer: Option<bool>) {
    let code = match answer {
        None => UNASKED,
        Some(false) => NO,
        Some(true) => YES,
    };
    ANSWER.store(code, Ordering::Relaxed);
    wavey_net::set_roblox_content(answer == Some(true));
}

/// The user's answer, `None` until they gave one.
pub(crate) fn answer() -> Option<bool> {
    match ANSWER.load(Ordering::Relaxed) {
        NO => Some(false),
        YES => Some(true),
        _ => None,
    }
}

/// Records the user's answer and saves it; for Home, which keeps no
/// settings of its own (a `Shell` saves it with the rest of its settings).
pub(crate) fn answer_and_save(on: bool) {
    load(Some(on));
    let mut settings = crate::settings::Settings::load();
    settings.roblox_content = Some(on);
    if let Err(error) = settings.save() {
        eprintln!("[wavey] could not save the Roblox download choice: {error}");
    }
}
