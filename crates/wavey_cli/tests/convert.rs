//! A real place through `convert` and back through `export`.

use std::path::{Path, PathBuf};
use std::process::Command;

use wavey_dom::scheme::{self, Spelling};
use wavey_dom::WeakDom;

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("wavey-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../wavey_sim/tests/smoke/obby.rbxlx")
}

/// Every instance's class and name, sorted: what a conversion must keep.
fn shape(dom: &WeakDom) -> Vec<(String, String)> {
    let mut all: Vec<_> = dom
        .all_refs()
        .filter_map(|r| dom.get(r))
        .map(|i| (i.class().to_owned(), i.name().to_owned()))
        .collect();
    all.sort();
    all
}

#[test]
fn a_roblox_place_converts_to_wavey_and_back_keeping_every_instance() {
    let dir = scratch("round");
    let input = dir.join("obby.rbxlx");
    std::fs::copy(sample(), &input).unwrap();
    let original = wavey_cli::read(&input).unwrap();

    let done = wavey_cli::convert(&input, None, false).unwrap();
    assert_eq!(done.output, dir.join("obby.wavey"));
    let bytes = std::fs::read(&done.output).unwrap();
    assert!(wavey_binary::wavey::is_wavey(&bytes));
    let scene = wavey_cli::read(&done.output).unwrap();
    assert_eq!(shape(&scene), shape(&original));
    assert!(
        !scheme::needs_respell(&scene, Spelling::Wavey),
        "a URI kept Roblox's spelling"
    );

    let back = dir.join("back.rbxl");
    wavey_cli::export(&done.output, &back, false).unwrap();
    let roblox = wavey_cli::read(&back).unwrap();
    assert_eq!(shape(&roblox), shape(&original));
    assert!(!scheme::needs_respell(&roblox, Spelling::Roblox));

    let err = wavey_cli::convert(&input, None, false).unwrap_err();
    assert!(err.contains("--force"), "{err}");
    wavey_cli::convert(&input, None, true).unwrap();
}

#[test]
fn the_command_converts_and_refuses_what_it_cannot_read() {
    let dir = scratch("cmd");
    let input = dir.join("obby.rbxlx");
    std::fs::copy(sample(), &input).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_wavey"))
        .args(["convert", input.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("obby.wavey"));

    let text = dir.join("notes.txt");
    std::fs::write(&text, "hello").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_wavey"))
        .args(["convert", text.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not a Roblox place"));
}
