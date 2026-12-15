//! The Player's log file (spec §9.5): every line the game's scripts print,
//! warn or error, in `latest.log` under the game's log folder
//! (`content::log_dir`). The run before is kept as `previous.log`, so the
//! folder never grows. No folder, or one that can't be written: no log,
//! and the game still runs.

use std::fs::File;
use std::io::Write;
use std::path::Path;

pub const LATEST: &str = "latest.log";
pub const PREVIOUS: &str = "previous.log";

/// Where lines go, if anywhere.
#[derive(Default)]
pub struct Log {
    file: Option<File>,
}

impl Log {
    /// Starts a new `latest.log` in `dir`, moving the old one to
    /// `previous.log`.
    pub fn open(dir: Option<&Path>) -> Log {
        let file = dir.and_then(|dir| {
            std::fs::create_dir_all(dir).ok()?;
            let latest = dir.join(LATEST);
            if latest.exists() {
                let _ = std::fs::rename(&latest, dir.join(PREVIOUS));
            }
            File::create(latest).ok()
        });
        Log { file }
    }

    /// Appends `text` as a line. A failed write drops the log for the rest
    /// of the run rather than failing the game.
    pub fn line(&mut self, text: &str) {
        if let Some(file) = &mut self.file {
            if writeln!(file, "{text}").is_err() {
                self.file = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_writes_latest_and_keeps_the_one_before() {
        let dir = std::env::temp_dir().join(format!("wavey-player-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut first = Log::open(Some(&dir));
        first.line("[S] one");
        drop(first);
        let mut second = Log::open(Some(&dir));
        second.line("[C] two");
        drop(second);
        let read = |name| std::fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(read(LATEST), "[C] two\n");
        assert_eq!(read(PREVIOUS), "[S] one\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_folder_means_no_log_and_no_failure() {
        let mut log = Log::open(None);
        log.line("nowhere");
        assert!(log.file.is_none());
    }
}
