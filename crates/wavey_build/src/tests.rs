use std::path::{Path, PathBuf};

use serde_json::json;
use wavey_dom::Variant;
use wavey_project::templates::{self, Template};

use super::*;

/// A project from `template` in `dir`, its builds without a smoke test
/// (these tests have no real Player: `wavey_player`'s own tests run one).
fn project(dir: &Path, template: Template) -> PathBuf {
    let root = dir.join("Game");
    let mut project =
        templates::create(&root, "Raw Game", template, templates::plain_scene()).unwrap();
    project
        .edit_manifest(|m| {
            m.game_id = "com.example.rawgame".into();
            m.builds = json!({
                "development": {"smokeTest": {"enabled": false}},
                "release": {"smokeTest": {"enabled": false}},
            });
            m.capabilities["roblox"] = json!({"termsAccepted": true});
        })
        .unwrap();
    root
}

/// wavey: Roblox's files go in a build only once their terms are accepted;
/// with Hide Roblox assets on, there is nothing of Roblox's to accept.
#[test]
fn roblox_files_need_the_terms_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path(), Template::RawData);
    let edit = |caps: serde_json::Value| {
        let (mut project, _) = wavey_project::Project::open(&root).unwrap();
        project.edit_manifest(|m| m.capabilities["roblox"] = caps).unwrap();
    };
    edit(json!({}));
    let failure = build(&options(&root, "development"), &|_| {}).expect_err("refused");
    assert!(failure.diagnostics.iter().any(|d| d.rule == "roblox-terms"));
    edit(json!({"hideAssets": true}));
    built(&root, "development");
}

fn options(root: &Path, profile: &str) -> Options {
    let player = root.join("../fake-player.exe");
    std::fs::write(&player, b"MZ not really a player").unwrap();
    Options {
        project: root.to_path_buf(),
        profile: profile.into(),
        player,
        // An empty cache: what isn't kept is reported, never fetched.
        cache: Some(root.join("../cache")),
        cancel: None,
    }
}

fn built(root: &Path, profile: &str) -> Outcome {
    build(&options(root, profile), &|_| {}).unwrap_or_else(|failure| {
        panic!(
            "{:?}: {}",
            failure.stage,
            failure
                .diagnostics
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        )
    })
}

#[test]
fn a_project_becomes_a_folder_a_player_can_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path(), Template::RawData);
    std::fs::write(root.join("assets/unused.txt"), "nobody reads me").unwrap();
    let outcome = built(&root, "release");
    let out = &outcome.output;
    assert_eq!(out, &root.join("build/release"));
    assert!(out.join("Raw Game.exe").is_file());
    for file in [
        "data/game.wavepack",
        "licenses/LICENSE-Wavey-and-rbx-native.txt",
        "README.txt",
        "build-info.json",
    ] {
        assert!(out.join(file).is_file(), "{file}");
    }
    let pack = wavey_pack::PackReader::open(&out.join("data/game.wavepack")).unwrap();
    let manifest = pack.manifest();
    assert_eq!(manifest.game.game_id, "com.example.rawgame");
    assert_eq!(manifest.entry_scene, "scenes/Main.wavey");
    let paths: Vec<&str> = manifest.assets.iter().map(|a| a.path.as_str()).collect();
    assert!(paths.contains(&"data/levels.csv"), "{paths:?}");
    assert!(
        !paths.contains(&"assets/unused.txt"),
        "unused assets stay out"
    );
    let csv = manifest
        .assets
        .iter()
        .find(|a| a.path == "data/levels.csv")
        .unwrap();
    assert_eq!(
        pack.asset(&csv.guid, None).unwrap(),
        std::fs::read(root.join("data/levels.csv")).unwrap(),
        "raw data ships byte for byte"
    );
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&outcome.report).unwrap()).unwrap();
    assert_eq!(report["ok"], true);
    assert!(report["excluded"].to_string().contains("assets/unused.txt"));
    let archive = outcome.archive.expect("release zips");
    assert!(
        archive.ends_with("Raw Game-0.1.0-windows-x86_64.zip"),
        "{}",
        archive.display()
    );
}

#[test]
fn the_same_project_builds_the_same_pack() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path(), Template::RawData);
    let pack =
        |outcome: &Outcome| std::fs::read(outcome.output.join("data/game.wavepack")).unwrap();
    let first = pack(&built(&root, "development"));
    let second = built(&root, "development");
    assert_eq!(first, pack(&second));
    assert!(root
        .join("build/development.previous/data/game.wavepack")
        .is_file());
}

#[test]
fn a_broken_script_stops_the_build_and_says_where() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path(), Template::Baseplate);
    let scene = root.join("scenes/Main.wavey");
    let mut dom = wavey_sim::load::read_place(&scene).unwrap();
    let service = dom
        .all_refs()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Broken", Some(service));
    dom.set_property(script, "Source", Variant::String("local x = = 1".into()))
        .unwrap();
    std::fs::write(&scene, wavey_project::encode_scene(&dom).unwrap()).unwrap();
    std::fs::create_dir_all(root.join("build/release")).unwrap();
    std::fs::write(root.join("build/release/keep.txt"), "last good build").unwrap();
    let failure = build(&options(&root, "release"), &|_| {}).unwrap_err();
    assert_eq!(failure.stage, Stage::Validate);
    assert_eq!(failure.exit_code(), 1);
    let error = failure
        .diagnostics
        .iter()
        .find(|d| d.rule == "script-error")
        .unwrap();
    assert!(
        error.location.ends_with("ServerScriptService.Broken"),
        "{error}"
    );
    assert!(
        root.join("build/release/keep.txt").is_file(),
        "a failed build leaves the last one alone"
    );
}

#[test]
fn a_placeholder_game_id_becomes_a_permanent_one_on_the_first_build() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path(), Template::Baseplate);
    let (mut project, _) = wavey_project::Project::open(&root).unwrap();
    project
        .edit_manifest(|m| m.game_id = "local.raw-game".into())
        .unwrap();
    let outcome = built(&root, "release");
    assert!(outcome.diagnostics.iter().any(|d| d.rule == "gameid-set"));
    let (project, _) = wavey_project::Project::open(&root).unwrap();
    let id = project.manifest().game_id.clone();
    assert!(id.starts_with("game.") && game_id_problem(&id).is_none(), "{id}");
    // The next build keeps it.
    built(&root, "release");
    let (project, _) = wavey_project::Project::open(&root).unwrap();
    assert_eq!(project.manifest().game_id, id);
}

#[test]
fn game_ids_are_reverse_dns() {
    assert_eq!(game_id_problem("com.example.game"), None);
    assert_eq!(game_id_problem("io.itch.my-game_2"), None);
    assert!(game_id_problem("local.game").is_some());
    assert!(game_id_problem("Game").is_some());
    assert!(game_id_problem("com..game").is_some());
    assert!(game_id_problem("com.Example").is_some());
}

#[test]
fn a_cancelled_build_stops_at_the_next_stage_and_keeps_the_last_good_one() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path(), Template::RawData);
    let good = built(&root, "development");
    let before = std::fs::read(good.output.join("data/game.wavepack")).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let options = Options {
        cancel: Some(cancel.clone()),
        ..options(&root, "development")
    };
    // Cancelled as packaging starts: the build stops before bundling.
    let failure = build(&options, &|progress| {
        if progress == Progress::Stage(Stage::Package) {
            cancel.store(true, Ordering::Relaxed);
        }
    })
    .expect_err("a cancelled build fails");
    assert!(failure.cancelled());
    assert_eq!(failure.stage, Stage::Package);
    assert_eq!(
        std::fs::read(good.output.join("data/game.wavepack")).unwrap(),
        before,
        "the last good build is untouched"
    );
    assert!(!root.join("build/development.previous").exists());
}

#[test]
fn the_default_download_covers_play_and_the_sky() {
    let seeds = default_roblox_seeds();
    assert!(seeds.len() > 20, "{}", seeds.len());
    assert!(seeds
        .iter()
        .any(|r| matches!(r, wavey_assets::AssetRef::Native(p) if p.starts_with("sky/"))));
}
