//! The Player as a program: a smoke test of a real scene, and the dependency
//! audit (spec §9.1(2), AC-N04).

use std::path::{Path, PathBuf};
use std::process::Command;

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../wavey_sim/tests/smoke/obby.rbxlx")
}

/// The Player's `%LOCALAPPDATA%` in these tests, so logs land in `target`.
fn appdata() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("player-appdata")
}

fn player(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_waveyplayer"))
        .args(args)
        .env("LOCALAPPDATA", appdata())
        .output()
        .expect("the player runs")
}

#[test]
fn a_scene_passes_the_smoke_test_headless() {
    let out = player(&[
        sample().to_str().unwrap(),
        "--smoke-test",
        "--frames",
        "120",
    ]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let report: serde_json::Value =
        serde_json::from_str(stdout.trim().lines().last().unwrap_or("")).unwrap_or_else(|err| {
            panic!("{err}: {stdout}\n{}", String::from_utf8_lossy(&out.stderr))
        });
    assert_eq!(report["frames"], 120, "{report}");
    assert_eq!(report["player_joined"], true, "{report}");
    assert_eq!(report["ok"], true, "{report}");
    assert!(out.status.success());
    assert!(
        appdata().join("obby/logs/latest.log").is_file(),
        "the run leaves a log"
    );
}

#[test]
fn a_missing_scene_fails_with_a_reason() {
    let out = player(&["no/such/game.wavey", "--smoke-test"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no scene"));
    let out = player(&["--version"]);
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("Wavey Player "));
}

/// The Player never links the editor, GPUI, or Roblox's online services.
/// `wavey_web` is linked for content downloads only (decision A-7): it is
/// anonymous (D-25), and the gate refuses every Roblox host but the content
/// ones (see `wavey_net::is_content_host`).
#[test]
fn the_player_depends_on_no_editor_and_no_roblox_service() {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .args([
            "tree",
            "--offline",
            "-p",
            "wavey_player",
            "-e",
            "normal",
            "--prefix",
            "none",
            "-f",
            "{p}",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo tree runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let tree = String::from_utf8_lossy(&out.stdout);
    let forbidden = [
        "gpui",
        "wavey_studio",
        "wavey_play ",
        "wavey_tc",
        "wavey_ugc",
    ];
    for line in tree.lines() {
        for name in forbidden {
            assert!(!line.starts_with(name), "the Player depends on {line}");
        }
    }
    assert!(tree.lines().any(|l| l.starts_with("wavey_sim ")), "{tree}");
}

/// wavey: a project folder runs its entry scene, and its scripts read the
/// project's files through `Wavey.Data` (spec §11.7, M3).
#[test]
fn a_project_folder_runs_with_its_files() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("player-project");
    let _ = std::fs::remove_dir_all(&root);
    let mut project = wavey_project::Project::create(&root, "Data Game", b"").unwrap();
    std::fs::write(root.join("scenes/Main.rbxlx"), SCENE).unwrap();
    project
        .edit_manifest(|m| {
            m.entry_scene = "scenes/Main.rbxlx".into();
            m.scenes = vec![m.entry_scene.clone()];
        })
        .unwrap();
    std::fs::write(root.join("data/hello.txt"), "hello from the project").unwrap();

    let out = player(&[root.to_str().unwrap(), "--smoke-test", "--frames", "60"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let log = std::fs::read_to_string(
        appdata()
            .join(wavey_player::content::sanitize(&project.manifest().game_id))
            .join("logs/latest.log"),
    )
    .unwrap();
    assert!(log.contains("data hello from the project"), "{log}");
}

/// wavey: the whole road (spec §1.3 "first proof"): a project built by
/// Wavey Build with this Player as its runtime, copied somewhere else, runs
/// offline from its pack alone, and its scripts read the project's data.
#[test]
fn a_built_game_runs_from_its_pack_alone() {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join("player-build");
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Raw Game");
    let mut project = wavey_project::templates::create(
        &root,
        "Raw Game",
        wavey_project::templates::Template::RawData,
        wavey_project::templates::plain_scene(),
    )
    .unwrap();
    project
        .edit_manifest(|m| m.game_id = "com.example.rawgame".into())
        .unwrap();
    let options = wavey_build::Options {
        project: root.clone(),
        profile: "release".into(),
        player: PathBuf::from(env!("CARGO_BIN_EXE_waveyplayer")),
        cache: Some(base.join("empty-cache")),
        cancel: None,
    };
    let outcome = wavey_build::build(&options, &|_| {}).unwrap_or_else(|failure| {
        panic!(
            "{:?}: {:?}",
            failure.stage,
            failure
                .diagnostics
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        )
    });
    // Away from the project and from any Wavey folder.
    let shipped = base.join("elsewhere/Raw Game");
    copy_dir(&outcome.output, &shipped);
    std::fs::remove_dir_all(&root).unwrap();
    let appdata = base.join("appdata");
    let run = |args: &[&str]| {
        Command::new(shipped.join("Raw Game.exe"))
            .args(args)
            .env("LOCALAPPDATA", &appdata)
            .env("APPDATA", &appdata)
            .output()
            .unwrap()
    };
    let out = run(&["--smoke-test", "--no-network", "--frames", "60"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let log = std::fs::read_to_string(appdata.join("com.example.rawgame/logs/latest.log")).unwrap();
    assert!(
        log.contains("platforms from levels.csv"),
        "the game read its data: {log}"
    );
    let verified = run(&["--verify"]);
    assert!(verified.status.success());
    assert!(String::from_utf8_lossy(&verified.stdout).contains("all sound"));
    // A shipped game plays its own pack, whatever it is named.
    let out = run(&[
        "no/such/other.wavepack",
        "--smoke-test",
        "--no-network",
        "--frames",
        "10",
    ]);
    assert!(out.status.success());
}

/// wavey: DataStores outlive the run (spec §20.4, AC-S05): kept in
/// `%APPDATA%\<gameId>\saves`, written as the game closes.
#[test]
fn saves_outlive_the_run() {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join("player-saves");
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Saver");
    let mut project = wavey_project::templates::create(
        &root,
        "Saver",
        wavey_project::templates::Template::SaveLoad,
        wavey_project::templates::plain_scene(),
    )
    .unwrap();
    project
        .edit_manifest(|m| m.game_id = "com.example.saver".into())
        .unwrap();
    let appdata = base.join("appdata");
    let run = || {
        let out = Command::new(env!("CARGO_BIN_EXE_waveyplayer"))
            .args([
                root.to_str().unwrap(),
                "--smoke-test",
                "--no-network",
                "--frames",
                "60",
            ])
            .env("LOCALAPPDATA", &appdata)
            .env("APPDATA", &appdata)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        std::fs::read_to_string(appdata.join("com.example.saver/logs/latest.log")).unwrap()
    };
    assert!(run().contains("visited 1 time(s)"));
    assert!(appdata
        .join("com.example.saver/saves/datastores/store.json")
        .is_file());
    let second = run();
    assert!(second.contains("visited 2 time(s)"), "{second}");
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

const SCENE: &str = r#"<roblox version="4">
<Item class="Workspace" referent="RBX0"><Properties><string name="Name">Workspace</string></Properties></Item>
<Item class="Players" referent="RBX1"><Properties><string name="Name">Players</string></Properties></Item>
<Item class="ServerScriptService" referent="RBX2"><Properties><string name="Name">ServerScriptService</string></Properties>
<Item class="Script" referent="RBX3"><Properties><string name="Name">S</string><ProtectedString name="Source"><![CDATA[print("data", game:GetService("Wavey").Data:ReadStringAsync("data/hello.txt"))]]></ProtectedString></Properties></Item>
</Item>
</roblox>
"#;
