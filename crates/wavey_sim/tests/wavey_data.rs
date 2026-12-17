//! wavey: M3's completion check (spec §27 M3): a file of an unknown kind,
//! dropped into a project, reads back byte for byte through `Wavey.Data`
//! in a Play session.

use std::sync::atomic::AtomicBool;

use wavey_dom::Variant;
use wavey_sim::{conformance, Session};

const SCRIPT: &str = r#"
local Data = game:GetService("Wavey").Data
local b = Data:ReadBytesAsync("assets/drop/level.qqq")
local sum = 0
for i = 0, buffer.len(b) - 1 do
    sum = (sum + (i + 1) * buffer.readu8(b, i)) % 2147483647
end
print("bytes", buffer.len(b), sum, Data:GetHash("assets/drop/level.qqq"))
print("string", #Data:ReadStringAsync("assets/drop/level.qqq") == buffer.len(b))
"#;

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().enumerate().fold(0u64, |sum, (i, &b)| {
        (sum + (i as u64 + 1) * b as u64) % 2_147_483_647
    })
}

#[test]
fn a_dropped_unknown_file_round_trips_through_wavey_data() {
    let dir = tempfile::tempdir().unwrap();
    let project =
        wavey_project::Project::create(&dir.path().join("Game"), "Game", b"<wavey!>").unwrap();
    let bytes: Vec<u8> = (0..5000u32).map(|i| (i * 7 + i / 3) as u8).collect();
    let dropped = dir.path().join("drop");
    std::fs::create_dir_all(&dropped).unwrap();
    std::fs::write(dropped.join("level.qqq"), &bytes).unwrap();

    let options = wavey_project::import::Options::new();
    let plan = wavey_project::import::plan(&project, &[dropped], "assets", &options).unwrap();
    let summary = wavey_project::import::run(
        &project,
        &plan,
        &options,
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(summary.imported[0].path, "assets/drop/level.qqq");

    let mut dom = conformance::bare_place();
    let sss = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(SCRIPT.into()));
    dom.take_changes();

    let mut session = Session::new(dom).unwrap();
    session.set_services(wavey_lua::server::Services {
        project: Some(project.content()),
        ..Default::default()
    });
    session.start();
    let mut lines = Vec::new();
    for _ in 0..200 {
        session.step();
        for (_, output) in session.take_output() {
            lines.extend(output.lines().to_vec());
        }
        if lines.iter().any(|l| l.starts_with("string")) {
            break;
        }
    }
    let want = format!(
        "bytes {} {} {}",
        bytes.len(),
        checksum(&bytes),
        wavey_project::sha256(&bytes)
    );
    assert!(lines.contains(&want), "{lines:#?}\nwant {want}");
    assert!(lines.iter().any(|l| l == "string true"), "{lines:#?}");
}

const MODEL_SCRIPT: &str = r#"
local model = game:GetService("Wavey").Assets:LoadModelAsync("assets/crate.obj")
model.Parent = workspace
local crate = model:FindFirstChild("Crate")
print("model", model.ClassName, #model:GetChildren(), crate.ClassName, crate.Size.X, crate.Size.Y,
    string.sub(crate.MeshId, 1, 13), crate.Anchored)
"#;

const OBJ: &str = "o Crate
v 0 0 0
v 2 0 0
v 2 4 0
v 0 4 0
f 1 2 3 4
o Lid
v 0 4 0
v 2 4 0
v 2 4 1
f 5 6 7
";

/// A dropped OBJ becomes a model a script places with
/// `Wavey.Assets:LoadModelAsync`.
#[test]
fn a_dropped_obj_loads_as_a_model() {
    let dir = tempfile::tempdir().unwrap();
    let project =
        wavey_project::Project::create(&dir.path().join("Game"), "Game", b"<wavey!>").unwrap();
    std::fs::write(dir.path().join("crate.obj"), OBJ).unwrap();
    let options = wavey_project::import::Options::new();
    let plan = wavey_project::import::plan(
        &project,
        &[dir.path().join("crate.obj")],
        "assets",
        &options,
    )
    .unwrap();
    let summary = wavey_project::import::run(
        &project,
        &plan,
        &options,
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(summary.imported[0].kind, wavey_project::Kind::Model);
    let _mount = wavey_assets::project::mount(project.content());

    let mut dom = conformance::bare_place();
    let sss = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(MODEL_SCRIPT.into()));
    dom.take_changes();

    let mut session = Session::new(dom).unwrap();
    session.set_services(wavey_lua::server::Services {
        project: Some(project.content()),
        ..Default::default()
    });
    session.start();
    let mut lines = Vec::new();
    for _ in 0..200 {
        session.step();
        for (_, output) in session.take_output() {
            lines.extend(output.lines().to_vec());
        }
        if lines
            .iter()
            .any(|l| l.starts_with("model") || l.contains("rror"))
        {
            break;
        }
    }
    assert!(
        lines
            .iter()
            .any(|l| l == "model Model 2 MeshPart 2 4 waveyasset:// true"),
        "{lines:#?}"
    );
}
