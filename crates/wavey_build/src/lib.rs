//! Wavey Build (spec §10): a saved project and a build profile in, a Game
//! Build out: the Player renamed for the game, `data/game.wavepack`,
//! licences, README and `build-info.json`, plus a report and, for release,
//! a zip. Local, offline and repeatable: it never uploads, never downloads,
//! never touches the project's sources, and never invokes a compiler (the
//! Player is a prebuilt template). The previous build stays where it was
//! until the new one has passed every stage.
//!
//! Entry point: [`build`]. Studio and the `wavey` CLI both call it.

mod bundle;
mod icon;
pub use icon::{logo, BRAND};
pub mod diagnostic;
mod package;
pub mod profile;
mod report;
mod resolve;
mod roblox;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

pub use diagnostic::{Diagnostic, Severity};
pub use profile::Profile;

use resolve::Plan;
use roblox::Kept;

/// One build's inputs.
#[derive(Clone, Debug)]
pub struct Options {
    /// The project folder (or any path inside it).
    pub project: PathBuf,
    pub profile: String,
    /// The Player runtime template (spec §10.7): the `waveyplayer.exe`
    /// shipped beside Studio and the CLI.
    pub player: PathBuf,
    /// The asset cache the kept Roblox content is read from (`None`: the
    /// user's, `%LOCALAPPDATA%\wavey\assets`).
    pub cache: Option<PathBuf>,
    /// Set from another thread to stop the build before its next stage; the
    /// last good build stays in place (see [`Failure::cancelled`]).
    pub cancel: Option<Arc<AtomicBool>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Preflight,
    Resolve,
    Validate,
    Package,
    Bundle,
    Verify,
    Smoke,
    Emit,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Stage::Preflight => "preflight",
            Stage::Resolve => "resolve",
            Stage::Validate => "validate",
            Stage::Package => "package",
            Stage::Bundle => "bundle",
            Stage::Verify => "verify",
            Stage::Smoke => "smoke-test",
            Stage::Emit => "emit",
        }
    }
}

/// What a build tells its caller as it goes: each stage as it starts, and
/// a line about what it found or made.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Stage(Stage),
    Note(String),
}

/// A finished build.
#[derive(Debug)]
pub struct Outcome {
    /// The Game Build folder.
    pub output: PathBuf,
    pub program: PathBuf,
    pub archive: Option<PathBuf>,
    /// `build-report.json`, beside the output folder.
    pub report: PathBuf,
    pub diagnostics: Vec<Diagnostic>,
    pub assets: usize,
    pub roblox_files: usize,
    pub pack_bytes: u64,
}

/// A build that stopped.
#[derive(Debug)]
pub struct Failure {
    pub stage: Stage,
    pub diagnostics: Vec<Diagnostic>,
    /// The report of the failed build, when it got far enough to write one.
    pub report: Option<PathBuf>,
}

/// The diagnostic code of a build stopped by [`Options::cancel`].
pub const CANCELLED: &str = "cancelled";

impl Failure {
    /// Whether the build stopped because it was cancelled.
    pub fn cancelled(&self) -> bool {
        self.diagnostics.iter().any(|d| d.rule == CANCELLED)
    }

    /// The `wavey build` exit code (spec §10.9): 3 when the output failed
    /// verification, 4 when it failed its smoke test, else 1.
    pub fn exit_code(&self) -> u8 {
        match self.stage {
            Stage::Verify => 3,
            Stage::Smoke => 4,
            _ => 1,
        }
    }
}

/// Builds `options.project` with `options.profile`; `progress` hears each
/// stage as it starts and a line about each step.
pub fn build(options: &Options, progress: &dyn Fn(Progress)) -> Result<Outcome, Failure> {
    let mut run = Run {
        diags: Vec::new(),
        timings: Vec::new(),
        clock: Instant::now(),
        stage: Stage::Preflight,
        notify: progress,
        cancel: options.cancel.as_deref(),
    };
    let started = std::time::SystemTime::now();
    run.enter(Stage::Preflight)?;
    let (project, profile) = run.preflight(options)?;
    run.note(format!(
        "project {} at {}, profile {}, gameId {}",
        package::title(&project),
        project.root().display(),
        profile.name,
        project.manifest().game_id
    ));
    run.enter(Stage::Resolve)?;
    let plan = resolve::resolve(&project, &profile, &mut run.diags);
    let cache = wavey_assets::AssetCache::new(options.cache.clone()).ok();
    let kept = match &cache {
        Some(cache) if profile.carry_roblox => roblox::collect(cache, plan.roblox.clone()),
        _ => Kept::default(),
    };
    run.note(format!(
        "{} scene(s), {} asset(s) ({} left out), {} Roblox file(s) used, {} kept here",
        plan.scenes.len(),
        plan.assets.len(),
        plan.excluded.len(),
        plan.roblox.len(),
        kept.ids.len() + kept.native.len()
    ));
    run.enter(Stage::Validate)?;
    run.validate(&project, &profile, &kept);
    let count = |severity| run.diags.iter().filter(|d| d.severity == severity).count();
    let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
    run.note(format!("{errors} error(s), {warnings} warning(s)"));
    run.check()?;

    let root = project.root().to_path_buf();
    let work = root.join("build/.work").join(&profile.name);
    let staged = work.join("game");
    run.enter(Stage::Package)?;
    let _ = std::fs::remove_dir_all(&work);
    let data = staged.join("data");
    std::fs::create_dir_all(&data).map_err(|err| run.fail(format!("{}: {err}", data.display())))?;
    let pack_path = data.join("game.wavepack");
    let manifest =
        package::write(&project, &plan, &kept, &pack_path).map_err(|err| run.fail(err))?;
    if let Ok(meta) = std::fs::metadata(&pack_path) {
        run.note(format!("pack written: {} KiB", meta.len() / 1024));
    }

    run.enter(Stage::Bundle)?;
    let pack_bytes = std::fs::read(&pack_path).map_err(|err| run.fail(err.to_string()))?;
    let pack_sha = wavey_pack::sha256(&pack_bytes);
    let title = package::title(&project);
    let exe = bundle::exe_name(profile.exe_name.as_deref().unwrap_or(&title));
    let info = bundle::build_info(&manifest, &pack_sha);
    let readme = bundle::readme(&title, &manifest.game.version, &exe, &manifest.game.game_id);
    let program = bundle::lay_out(&staged, &options.player, &exe, &info, &readme)
        .map_err(|err| run.fail(err))?;
    run.note(format!("program: {exe}.exe, window title \"{title}\""));
    match icon::stamp(&project, &program, &title, &exe) {
        Ok(source) => run.note(format!("icon: {source}")),
        Err(why) => run
            .diags
            .push(Diagnostic::warning("icon", "identity.icon", why)),
    }

    run.enter(Stage::Verify)?;
    run.verify(&pack_path, &plan)?;
    run.note("every payload matches its hash".to_owned());

    let final_dir = root.join(&profile.directory);
    let report_path = PathBuf::from(format!("{}.report.json", final_dir.display()));
    let mut smoke = None;
    if let Some(frames) = profile.smoke_frames {
        run.enter(Stage::Smoke)?;
        let tried = bundle::smoke_test(&program, &work.join("sandbox"), frames)
            .map_err(|err| run.fail(err))?;
        if !tried.ok {
            let errors: Vec<String> = tried.report["errors"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|e| e.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let why = match (errors.first(), tried.stderr.lines().last()) {
                (Some(error), _) => format!(
                    "the game reported {} error(s), first: {error}",
                    errors.len()
                ),
                (None, Some(line)) if !line.is_empty() => line.to_owned(),
                _ => "the game did not start a player".to_owned(),
            };
            run.diags.push(Diagnostic::error("smoke-test", "", why));
            smoke = Some(tried.report);
            let report = run.report(&report::Inputs {
                project: &project,
                profile: &profile,
                plan: &plan,
                kept: &kept,
                manifest: &manifest,
                started,
                pack_sha: &pack_sha,
                smoke: smoke.as_ref(),
                output: None,
            });
            return Err(Failure {
                stage: Stage::Smoke,
                diagnostics: run.diags,
                report: report::write(&report_path, &report)
                    .ok()
                    .map(|()| report_path),
            });
        }
        smoke = Some(tried.report);
        run.note(format!("the game started and ran {frames} frames without an error"));
    } else {
        run.diags.push(Diagnostic::warning(
            "smoke-test",
            "",
            "the profile turns the smoke test off: this build was never started",
        ));
    }

    run.enter(Stage::Emit)?;
    bundle::swap_in(&staged, &final_dir).map_err(|err| run.fail(err))?;
    let program = final_dir.join(format!("{exe}.exe"));
    let archive = if profile.zip {
        let name = format!("{exe}-{}-{}", manifest.game.version, bundle::TARGET);
        let out = final_dir.with_file_name(format!("{name}.zip"));
        bundle::zip_folder(&final_dir, &name, &out).map_err(|err| run.fail(err))?;
        Some(out)
    } else {
        None
    };
    let _ = std::fs::remove_dir_all(&work);
    run.note(format!("output: {}", final_dir.display()));
    if let Some(archive) = &archive {
        run.note(format!("zipped: {}", archive.display()));
    }
    let report = run.report(&report::Inputs {
        project: &project,
        profile: &profile,
        plan: &plan,
        kept: &kept,
        manifest: &manifest,
        started,
        pack_sha: &pack_sha,
        smoke: smoke.as_ref(),
        output: Some((&final_dir, &program, archive.as_deref())),
    });
    report::write(&report_path, &report).map_err(|err| run.fail(err))?;
    Ok(Outcome {
        output: final_dir,
        program,
        archive,
        report: report_path,
        diagnostics: run.diags,
        assets: plan.assets.len(),
        roblox_files: kept.ids.len() + kept.native.len(),
        pack_bytes: pack_bytes.len() as u64,
    })
}

struct Run<'a> {
    diags: Vec<Diagnostic>,
    timings: Vec<(Stage, f64)>,
    clock: Instant,
    stage: Stage,
    notify: &'a dyn Fn(Progress),
    cancel: Option<&'a AtomicBool>,
}

impl Run<'_> {
    /// Starts `stage`, unless the build was cancelled: then it stops
    /// before the stage does anything.
    fn enter(&mut self, stage: Stage) -> Result<(), Failure> {
        if self.cancel.is_some_and(|cancel| cancel.load(Ordering::Relaxed)) {
            self.diags.push(Diagnostic::error(
                CANCELLED,
                "",
                "the build was cancelled; the last good build is still in place",
            ));
            return Err(Failure {
                stage: self.stage,
                diagnostics: std::mem::take(&mut self.diags),
                report: None,
            });
        }
        if stage != Stage::Preflight {
            let took = self.clock.elapsed().as_secs_f64();
            self.timings.push((self.stage, took));
            self.note(format!("{} took {took:.1} s", self.stage.name()));
        }
        self.clock = Instant::now();
        self.stage = stage;
        (self.notify)(Progress::Stage(stage));
        Ok(())
    }

    fn note(&self, line: String) {
        (self.notify)(Progress::Note(line));
    }

    /// The build stops here with `message` as the stage's error.
    fn fail(&mut self, message: String) -> Failure {
        self.diags.push(Diagnostic::error("build", "", message));
        Failure {
            stage: self.stage,
            diagnostics: std::mem::take(&mut self.diags),
            report: None,
        }
    }

    /// Stops the build if any error was found.
    fn check(&mut self) -> Result<(), Failure> {
        if self.diags.iter().any(|d| d.severity == Severity::Error) {
            return Err(Failure {
                stage: self.stage,
                diagnostics: std::mem::take(&mut self.diags),
                report: None,
            });
        }
        Ok(())
    }

    fn preflight(
        &mut self,
        options: &Options,
    ) -> Result<(wavey_project::Project, Profile), Failure> {
        let root = wavey_project::Project::find(&options.project).ok_or_else(|| {
            self.fail(format!("no Wavey project at {}", options.project.display()))
        })?;
        let (mut project, reconciled) =
            wavey_project::Project::open(&root).map_err(|err| self.fail(err.to_string()))?;
        if project.read_only() {
            return Err(self
                .fail("the project was saved by a newer Wavey; update Wavey to build it".into()));
        }
        // wavey: a new project's placeholder gameId becomes a permanent one
        // on its first build, so nobody has to know what a gameId is.
        if project.manifest().game_id.starts_with("local.") {
            let id = permanent_game_id(project.manifest());
            project
                .edit_manifest(|m| m.game_id = id.clone())
                .map_err(|err| self.fail(err.to_string()))?;
            self.diags.push(Diagnostic::info(
                "gameid-set",
                "wavey.project.json",
                format!("gameId set to {id:?}. Players' saves are kept under it, so keep it."),
            ));
        }
        for (path, why) in &reconciled.failed {
            self.diags
                .push(Diagnostic::warning("import-failed", path, why.clone()));
        }
        let profile = Profile::from_builds(&project.manifest().builds, &options.profile)
            .map_err(|err| self.fail(err))?;
        if !options.player.is_file() {
            return Err(self.fail(format!(
                "{} is missing. Reinstall Wavey Studio.",
                options.player.display()
            )));
        }
        Ok((project, profile))
    }

    fn validate(&mut self, project: &wavey_project::Project, profile: &Profile, kept: &Kept) {
        let game_id = &project.manifest().game_id;
        if let Some(problem) = game_id_problem(game_id) {
            let release = profile.kind == profile::Kind::Release;
            let message = format!("gameId {game_id:?} {problem}. Fix it in Game Settings › Build.");
            self.diags.push(if release {
                Diagnostic::error("bad-gameid", "wavey.project.json", message)
            } else {
                Diagnostic::warning("bad-gameid", "wavey.project.json", message)
            });
        }
        if roblox_terms_needed(project.manifest(), project.library()) && !project.manifest().accepts_roblox_terms() {
            self.diags.push(Diagnostic::error(
                "roblox-terms",
                "wavey.project.json",
                "This game uses Roblox files. Accept Roblox's terms in Game Settings › Roblox content, or turn on Hide Roblox assets.".to_owned(),
            ));
        }
        if !kept.missing.is_empty() {
            self.diags.push(Diagnostic::warning(
                "roblox-content-missing",
                "",
                format!(
                    "{} Roblox file(s) couldn't be included (first: {}), so they'll be missing from the game. Allow Roblox downloads in Settings › Account and build again.",
                    kept.missing.len(),
                    kept.missing[0]
                ),
            ));
        }
        if !kept.ids.is_empty() || !kept.native.is_empty() {
            // wavey: a warning, not a note: whoever shares the build shares
            // Roblox's files, which Wavey itself never ships.
            self.diags.push(Diagnostic::warning(
                "roblox-content",
                "",
                format!(
                    "Includes {} Roblox file(s) ({} MB). They belong to Roblox: share this build privately, don't sell or publish it.",
                    kept.ids.len() + kept.native.len(),
                    kept.bytes().div_ceil(1024 * 1024)
                ),
            ));
        }
    }

    /// Stage 7: the written pack opens, every payload hashes to its name,
    /// and every planned asset is in it.
    fn verify(&mut self, pack: &Path, plan: &Plan) -> Result<(), Failure> {
        let reader =
            wavey_pack::PackReader::open(pack).map_err(|err| self.fail(err.to_string()))?;
        reader
            .verify_all()
            .map_err(|err| self.fail(err.to_string()))?;
        for (guid, included) in &plan.assets {
            if reader.manifest().asset(guid).is_none() {
                return Err(self.fail(format!("{} is missing from the pack", included.path)));
            }
        }
        Ok(())
    }

    fn report(&mut self, inputs: &report::Inputs) -> serde_json::Value {
        let mut timings = self.timings.clone();
        timings.push((self.stage, self.clock.elapsed().as_secs_f64()));
        report::build(inputs, &self.diags, &timings)
    }
}

/// The Roblox content a build of `options` would carry, for a caller that
/// downloads what isn't kept yet before building (`wavey build --fetch`):
/// the build itself never downloads.
/// The Player runtime template (spec §10.7): `named`, else `WAVEY_PLAYER`,
/// else `waveyplayer.exe` beside the running program (Studio or the CLI)
/// or in its `runtimes\windows-x86_64\`.
pub fn find_player(named: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = named {
        return Ok(path.to_path_buf());
    }
    if let Some(path) = std::env::var_os("WAVEY_PLAYER").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let dir = exe.parent().ok_or("this program has no folder")?;
    let candidates = [
        dir.join("waveyplayer.exe"),
        dir.join("runtimes/windows-x86_64/waveyplayer.exe"),
    ];
    candidates
        .iter()
        .find(|p| p.is_file())
        .cloned()
        .ok_or_else(|| {
            format!(
                "waveyplayer.exe, which every game is built from, isn't in {}. Reinstall Wavey Studio.",
                dir.display()
            )
        })
}

/// `profile`'s last good build of the project at `project` (any path in
/// it): its folder and program, if one is there. A failed build leaves the
/// last good one in place, so this is what Play Build runs.
pub fn last_output(project: &Path, profile: &str) -> Option<(PathBuf, PathBuf)> {
    let root = wavey_project::Project::find(project)?;
    let manifest =
        wavey_project::manifest::Manifest::load(&root.join(wavey_project::MANIFEST)).ok()?;
    let profile = Profile::from_builds(&manifest.builds, profile).ok()?;
    let dir = root.join(&profile.directory);
    if !dir.join("data/game.wavepack").is_file() {
        return None;
    }
    let program = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")))?;
    Some((dir, program))
}

/// wavey: whether a build of `project` includes anything of Roblox's, so
/// needs Roblox's terms accepted (Game Settings › Roblox content): always,
/// unless Hide Roblox assets is on and no project file is a copy of one.
pub fn roblox_terms_needed(manifest: &wavey_project::manifest::Manifest, library: &wavey_project::Library) -> bool {
    !manifest.hides_roblox_assets()
        || library
            .records()
            .iter()
            .any(|(_, meta)| meta.roblox_origin().is_some())
}

/// wavey: every Roblox file Wavey's own templates and Play need (the
/// first-launch download and Settings › Account's Download button).
pub fn default_roblox_seeds() -> std::collections::BTreeSet<wavey_assets::AssetRef> {
    let scenes: Vec<_> = wavey_project::templates::Template::ALL
        .into_iter()
        .map(|template| {
            let mut scene = wavey_project::templates::plain_scene();
            template.apply(&mut scene);
            scene
        })
        .collect();
    let refs = scenes.iter().flat_map(wavey_assets::refs::in_dom).collect();
    resolve::roblox_seeds(scenes.iter(), &refs)
}

pub fn roblox_needs(
    options: &Options,
) -> Result<std::collections::BTreeSet<wavey_assets::AssetRef>, String> {
    let root = wavey_project::Project::find(&options.project)
        .ok_or_else(|| format!("no Wavey project at {}", options.project.display()))?;
    let (project, _) = wavey_project::Project::open(&root).map_err(|err| err.to_string())?;
    let profile = Profile::from_builds(&project.manifest().builds, &options.profile)?;
    let mut ignored = Vec::new();
    let mut plan = resolve::resolve(&project, &profile, &mut ignored);
    Ok(std::mem::take(&mut plan.roblox))
}

/// Why `game_id` can't ship, if it can't: reverse-DNS, lower-case letters,
/// digits, `-` and `_`, at least two parts, not the `local.` placeholder.
/// `game.<slug>-<8 hex of projectId>`: valid reverse-DNS, unique per
/// project, and the same every time for the same project.
fn permanent_game_id(manifest: &wavey_project::manifest::Manifest) -> String {
    let slug = wavey_project::names::slug(&manifest.name).replace(['.', ' '], "-");
    let slug = if slug.is_empty() { "game".into() } else { slug };
    let tag: String = manifest
        .project_id
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(8)
        .collect::<String>()
        .to_ascii_lowercase();
    format!("game.{slug}-{tag}")
}

pub fn game_id_problem(game_id: &str) -> Option<&'static str> {
    if game_id.starts_with("local.") {
        return Some("is the placeholder a new project gets");
    }
    let parts: Vec<&str> = game_id.split('.').collect();
    let good = parts.len() >= 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        });
    (!good).then_some("is not reverse-DNS (like com.example.mygame)")
}

#[cfg(test)]
mod tests;
mod version;
