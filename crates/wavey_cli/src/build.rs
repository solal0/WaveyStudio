//! `wavey build` (spec §10.9).

use std::path::PathBuf;
use std::process::ExitCode;

use wavey_build::{Options, Severity};

/// `wavey build [--project DIR] [--profile NAME] [--player EXE] [--json] [--fetch]`.
pub fn run(args: &[String]) -> ExitCode {
    let mut project = None;
    let mut profile = "release".to_string();
    let mut named_player = None;
    let mut json = false;
    let mut fetch = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--profile" => match iter.next() {
                Some(name) => profile = name.clone(),
                None => return usage("--profile needs a name"),
            },
            "--player" => match iter.next() {
                Some(path) => named_player = Some(PathBuf::from(path)),
                None => return usage("--player needs a path"),
            },
            "--json" => json = true,
            "--fetch" => fetch = true,
            flag if flag.starts_with("--") => return usage(&format!("unknown option {flag}")),
            path if project.is_none() => project = Some(PathBuf::from(path)),
            path => return usage(&format!("one project at a time; {path:?} is a second")),
        }
    }
    let player = match wavey_build::find_player(named_player.as_deref()) {
        Ok(player) => player,
        Err(why) => {
            eprintln!("wavey: {why}");
            return ExitCode::from(1);
        }
    };
    let options = Options {
        project: project.unwrap_or_else(|| PathBuf::from(".")),
        profile,
        player,
        cache: None,
        cancel: None,
    };
    if fetch {
        if let Err(why) = fetch_roblox(&options, json) {
            eprintln!("wavey: {why}");
            return ExitCode::from(1);
        }
    }
    let stage = |progress: wavey_build::Progress| {
        if !json {
            match progress {
                wavey_build::Progress::Stage(stage) => eprintln!("  {}", stage.name()),
                wavey_build::Progress::Note(line) => eprintln!("    {line}"),
            }
        }
    };
    match wavey_build::build(&options, &stage) {
        Ok(outcome) => {
            if json {
                println!(
                    "{}",
                    std::fs::read_to_string(&outcome.report).unwrap_or_default()
                );
            } else {
                for d in &outcome.diagnostics {
                    eprintln!("{d}");
                }
                println!(
                    "built {} ({} assets, {} Roblox files, pack {} KiB)",
                    outcome.program.display(),
                    outcome.assets,
                    outcome.roblox_files,
                    outcome.pack_bytes / 1024
                );
                if let Some(archive) = &outcome.archive {
                    println!("zipped {}", archive.display());
                }
                println!("report {}", outcome.report.display());
            }
            ExitCode::SUCCESS
        }
        Err(failure) => {
            if json {
                let list: Vec<_> = failure.diagnostics.iter().map(|d| d.to_json()).collect();
                println!(
                    "{}",
                    serde_json::json!({"ok": false, "stage": failure.stage.name(), "diagnostics": list})
                );
            } else {
                for d in &failure.diagnostics {
                    eprintln!("{d}");
                }
                let errors = failure
                    .diagnostics
                    .iter()
                    .filter(|d| d.severity == Severity::Error)
                    .count();
                eprintln!(
                    "wavey: the build stopped at {} with {errors} error(s)",
                    failure.stage.name()
                );
            }
            ExitCode::from(failure.exit_code())
        }
    }
}

/// Downloads the Roblox content the build would carry and isn't kept yet,
/// into Wavey's data folder, pinned there for the game (Roblox's content
/// hosts only: the gate refuses the rest).
fn fetch_roblox(options: &Options, quiet: bool) -> Result<(), String> {
    use wavey_assets::{AssetCache, AssetResolver, NativeContent};
    let seeds = wavey_build::roblox_needs(options)?;
    let cache = AssetCache::new(None).map_err(|err| err.to_string())?;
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
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let manifest = wavey_sim::offline_pack::build(&resolver, &key, seeds, &cancel, &|_| {});
    if !quiet {
        eprintln!(
            "  fetch: {} Roblox file(s) kept, {} not to be had",
            manifest.assets.len(),
            manifest.failed.len()
        );
        for (uri, why) in manifest.failed.iter().take(5) {
            eprintln!("    {uri}: {why}");
        }
    }
    Ok(())
}

fn usage(why: &str) -> ExitCode {
    eprintln!("wavey: {why}; see `wavey --help`");
    ExitCode::from(2)
}
