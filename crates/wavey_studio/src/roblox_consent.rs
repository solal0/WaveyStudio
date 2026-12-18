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

/// The Roblox defaults download ([`download_defaults`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Download {
    Idle,
    Running,
    Done { kept: usize, failed: usize },
}

static DOWNLOAD: std::sync::Mutex<Download> = std::sync::Mutex::new(Download::Idle);

pub(crate) fn download_state() -> Download {
    DOWNLOAD.lock().map_or(Download::Idle, |state| *state)
}

/// Downloads, on a thread, every Roblox file Wavey's templates and Play
/// use (`wavey_build::default_roblox_seeds`) into the asset cache; what is
/// already there is skipped. `None` when downloads are off or one is
/// running already.
pub(crate) fn download_defaults() -> Option<std::thread::JoinHandle<()>> {
    if !wavey_net::roblox_content() {
        return None;
    }
    {
        let mut state = DOWNLOAD.lock().ok()?;
        if *state == Download::Running {
            return None;
        }
        *state = Download::Running;
    }
    Some(std::thread::spawn(|| {
        use wavey_assets::{AssetCache, AssetResolver, NativeContent};
        let done = AssetCache::new(None).ok().map(|cache| {
            let native = NativeContent::new(cache.native_packages_dir());
            let fetcher = wavey_assets::project::KeptFirst(wavey_viewer::web_fetcher());
            let resolver = AssetResolver::new(cache, Box::new(fetcher), native);
            wavey_sim::offline_pack::build(
                &resolver,
                "roblox-defaults",
                wavey_build::default_roblox_seeds(),
                &std::sync::atomic::AtomicBool::new(false),
                &|_| {},
            )
        });
        let (kept, failed) = done.map_or((0, 0), |m| (m.assets.len(), m.failed.len()));
        if let Ok(mut state) = DOWNLOAD.lock() {
            *state = Download::Done { kept, failed };
        }
    }))
}
