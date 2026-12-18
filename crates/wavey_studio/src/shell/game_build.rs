//! wavey: Build in Studio (spec §10.9), the Build menu: Build (Ctrl+B) and
//! Build and Run (Ctrl+Shift+B) make the `development` profile of the
//! project the open scene belongs to; Build Release makes `release` and
//! opens its folder; Play Build runs the last good development build in its
//! own window; Cancel Build stops the build under way before its next stage,
//! keeping the last good one; Verify Build checks that build's pack; Open
//! Output Folder shows `build/`.
//!
//! The open scene is saved first, since a build reads the project from
//! disk. `wavey_build` runs off the UI thread; its messages and result go to
//! the Output, the way `wavey build` prints them.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use futures::StreamExt as _;
use gpui_kit::{Context, Task};
use wavey_build::{Failure, Options, Outcome, Progress, Severity};

use super::Shell;
use crate::command_bar::Feedback;

const DEVELOPMENT: &str = "development";
const RELEASE: &str = "release";

#[derive(Default)]
pub(crate) struct GameBuild {
    /// The build under way; dropping it would cancel the wait, not the
    /// build, so it is kept until the build reports.
    running: Option<Task<()>>,
    /// Set by Cancel Build; `wavey_build` reads it between stages.
    cancel: Option<Arc<AtomicBool>>,
}

/// What happens after a build that passed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum After {
    Nothing,
    Run,
    OpenFolder,
}

/// Starts the program of a Game Build in its own window and process.
fn launch(program: &Path) -> Result<(), String> {
    std::process::Command::new(program)
        .current_dir(program.parent().unwrap_or(Path::new(".")))
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("{}: {err}", program.display()))
}

fn size_label(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

/// Downloads the Roblox files the build would carry and this machine
/// doesn't keep yet, once: they stay in the asset cache, pinned for the
/// game, so the next build and the game's first run need no network.
/// Blocking; off the UI thread. What it did, as one line.
fn fetch_roblox(options: &Options) -> Option<String> {
    use wavey_assets::{AssetCache, AssetResolver, NativeContent};
    let seeds = wavey_build::roblox_needs(options).ok()?;
    if seeds.is_empty() {
        return None;
    }
    let cache = AssetCache::new(None).ok()?;
    let native = NativeContent::new(cache.native_packages_dir());
    let fetcher = wavey_assets::project::KeptFirst(wavey_viewer::web_fetcher());
    let resolver = AssetResolver::new(cache, Box::new(fetcher), native);
    let key = format!(
        "build-{}",
        options.project.canonicalize().map_or_else(
            |_| "project".to_owned(),
            |p| wavey_pack::sha256(p.to_string_lossy().as_bytes())[..16].to_owned()
        )
    );
    let manifest =
        wavey_sim::offline_pack::build(&resolver, &key, seeds, &AtomicBool::new(false), &|_| {});
    Some(format!(
        "Roblox files: {} kept on this machine, {} not to be had",
        manifest.assets.len(),
        manifest.failed.len()
    ))
}

/// One Output row per message, worst first as the build sorted them.
fn diagnostic_rows(diags: &[wavey_build::Diagnostic]) -> Vec<Feedback> {
    diags
        .iter()
        .map(|d| match d.severity {
            Severity::Error => Feedback::Error(d.to_string()),
            Severity::Warning => Feedback::Warning(d.to_string()),
            Severity::Info => Feedback::Output(d.to_string()),
        })
        .collect()
}

impl Shell {
    fn build_rows(&mut self, rows: impl IntoIterator<Item = Feedback>, cx: &mut Context<Self>) {
        for row in rows {
            self.output.push(t!("wavey-output-build"), row);
        }
        cx.notify();
    }

    fn build_error(&mut self, message: String, cx: &mut Context<Self>) {
        self.build_rows([Feedback::Error(message)], cx);
    }

    /// The Wavey project the open scene is in; outside one, the offer to
    /// make it one, which then runs `retry`.
    fn build_project(
        &mut self,
        retry: impl FnOnce(&mut Shell, &mut Context<Shell>) + 'static,
        cx: &mut Context<Self>,
    ) -> Option<PathBuf> {
        let root = wavey_project::Project::find(&self.path);
        if root.is_none() {
            self.require_project(t!("wavey-build-action"), retry, cx);
        }
        root
    }

    /// Build › Build, Build and Run, Build Release.
    pub(crate) fn menu_build(&mut self, release: bool, after: After, cx: &mut Context<Self>) {
        if self.game_build.running.is_some() {
            self.build_rows([Feedback::Output(t!("wavey-build-busy").to_owned())], cx);
            return;
        }
        let Some(project) = self.build_project(move |s, cx| s.menu_build(release, after, cx), cx)
        else {
            return;
        };
        // wavey: Roblox's files need their terms accepted first: the page
        // that says so opens instead of a build that would be refused.
        let manifest = wavey_project::manifest::Manifest::load(&project.join(wavey_project::MANIFEST));
        let open = crate::wavey::project::of_place(&self.path);
        if let (Ok(manifest), Some(open)) = (manifest, open) {
            if wavey_build::roblox_terms_needed(&manifest, open.project().library())
                && !manifest.accepts_roblox_terms()
            {
                self.build_error(t!("wavey-build-roblox-terms").to_owned(), cx);
                self.show_roblox_content(cx);
                return;
            }
        }
        if let Err(why) = self.save_in_place(cx) {
            self.build_error(t!("wavey-build-not-saved", reason = why), cx);
            return;
        }
        let player = match wavey_build::find_player(None) {
            Ok(player) => player,
            Err(why) => return self.build_error(why, cx),
        };
        let profile = if release { RELEASE } else { DEVELOPMENT };
        self.build_rows(
            [Feedback::Output(t!(
                "wavey-build-started",
                profile = profile
            ))],
            cx,
        );
        let cancel = Arc::new(AtomicBool::new(false));
        self.game_build.cancel = Some(cancel.clone());
        let options = Options {
            project,
            profile: profile.to_owned(),
            player,
            cache: None,
            cancel: Some(cancel),
        };
        // The build's lines reach the Output as it goes; the channel closes
        // when the build returns.
        let (lines, mut heard) = futures::channel::mpsc::unbounded::<Progress>();
        let work = cx.background_executor().spawn(async move {
            if let Some(line) = fetch_roblox(&options) {
                let _ = lines.unbounded_send(Progress::Note(line));
            }
            wavey_build::build(&options, &|progress| {
                let _ = lines.unbounded_send(progress);
            })
        });
        self.game_build.running = Some(cx.spawn(async move |this, cx| {
            while let Some(progress) = heard.next().await {
                let row = match progress {
                    Progress::Stage(stage) => t!("wavey-build-stage", stage = stage.name()),
                    Progress::Note(line) => format!("    {line}"),
                };
                let _ = this.update(cx, |shell, cx| shell.build_rows([Feedback::Output(row)], cx));
            }
            let result = work.await;
            let _ = this.update(cx, |shell, cx| {
                shell.game_build.running = None;
                shell.game_build.cancel = None;
                shell.build_finished(result, after, cx);
            });
        }));
        cx.notify();
    }

    fn build_finished(
        &mut self,
        result: Result<Outcome, Failure>,
        after: After,
        cx: &mut Context<Self>,
    ) {
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(failure) if failure.cancelled() => {
                return self.build_rows(
                    [Feedback::Warning(t!("wavey-build-cancelled").to_owned())],
                    cx,
                );
            }
            Err(failure) => {
                let mut rows = diagnostic_rows(&failure.diagnostics);
                rows.push(Feedback::Error(t!(
                    "wavey-build-failed",
                    stage = failure.stage.name()
                )));
                return self.build_rows(rows, cx);
            }
        };
        let mut rows = diagnostic_rows(&outcome.diagnostics);
        rows.push(Feedback::Output(t!(
            "wavey-build-done",
            folder = outcome.output.display().to_string(),
            assets = outcome.assets,
            size = size_label(outcome.pack_bytes)
        )));
        if let Some(archive) = &outcome.archive {
            rows.push(Feedback::Output(t!(
                "wavey-build-archive",
                archive = archive.display().to_string()
            )));
        }
        self.build_rows(rows, cx);
        match after {
            After::Nothing => {}
            After::Run => {
                if let Err(why) = launch(&outcome.program) {
                    self.build_error(why, cx);
                }
            }
            After::OpenFolder => cx.open_with_system(&outcome.output),
        }
    }

    /// Build › Cancel Build.
    pub(crate) fn menu_cancel_build(&mut self, cx: &mut Context<Self>) {
        let row = match &self.game_build.cancel {
            Some(cancel) => {
                cancel.store(true, Ordering::Relaxed);
                t!("wavey-build-cancelling")
            }
            None => t!("wavey-build-not-running"),
        };
        self.build_rows([Feedback::Output(row.to_owned())], cx);
    }

    /// The last good development build, or why there is none.
    fn last_build(&mut self, cx: &mut Context<Self>) -> Option<(PathBuf, PathBuf)> {
        let project = self.build_project(|_, _| {}, cx)?;
        let last = wavey_build::last_output(&project, DEVELOPMENT);
        if last.is_none() {
            self.build_error(t!("wavey-build-none-yet").to_owned(), cx);
        }
        last
    }

    /// Build › Play Build.
    pub(crate) fn menu_play_build(&mut self, cx: &mut Context<Self>) {
        if let Some((_, program)) = self.last_build(cx) {
            if let Err(why) = launch(&program) {
                self.build_error(why, cx);
            }
        }
    }

    /// Build › Verify Build: every payload of the last build's pack against
    /// its hash, off the UI thread.
    pub(crate) fn menu_verify_build(&mut self, cx: &mut Context<Self>) {
        let Some((folder, _)) = self.last_build(cx) else {
            return;
        };
        let pack = folder.join("data/game.wavepack");
        let work = cx.background_executor().spawn(async move {
            let reader = wavey_pack::PackReader::open(&pack).map_err(|e| e.to_string())?;
            reader.verify_all().map_err(|e| e.to_string())?;
            Ok::<_, String>(reader.manifest().content.len())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |shell, cx| {
                let row = match result {
                    Ok(files) => Feedback::Output(t!("wavey-build-verified", files = files)),
                    Err(why) => Feedback::Error(t!("wavey-build-verify-failed", reason = why)),
                };
                shell.build_rows([row], cx);
            });
        })
        .detach();
    }

    /// Build › Open Output Folder: the project's `build/`.
    pub(crate) fn menu_open_build_folder(&mut self, cx: &mut Context<Self>) {
        if let Some(project) = self.build_project(Shell::menu_open_build_folder, cx) {
            let folder = project.join("build");
            let _ = std::fs::create_dir_all(&folder);
            cx.open_with_system(&folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_keep_their_severity() {
        let rows = diagnostic_rows(&[
            wavey_build::Diagnostic::error("script-error", "a", "b"),
            wavey_build::Diagnostic::warning("stale-asset", "c", "d"),
            wavey_build::Diagnostic::info("roblox-content", "", "e"),
        ]);
        assert!(matches!(rows[0], Feedback::Error(_)));
        assert!(matches!(rows[1], Feedback::Warning(_)));
        assert!(matches!(rows[2], Feedback::Output(_)));
    }

    #[test]
    fn sizes_read_in_megabytes() {
        assert_eq!(size_label(10 * 1024 * 1024 + 300 * 1024), "10.3 MB");
    }
}
