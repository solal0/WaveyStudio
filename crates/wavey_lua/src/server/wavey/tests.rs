use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use wavey_assets::project::{Kind, MemoryContent};
use wavey_dom::{Ref, Variant, WeakDom};
use wavey_reflection::ReflectionDatabase;

use crate::server::{Physics, ServerVm, Services};

struct NoPhysics;

impl Physics for NoPhysics {
    fn mass(&self, _: Ref) -> Option<f64> {
        None
    }
    fn assembly_mass(&self, _: Ref) -> Option<f64> {
        None
    }
    fn apply_impulse(&self, _: Ref, _: [f64; 3], _: bool) {}
}

const PIC: &str = "11111111-2222-4333-8444-555555555555";

fn content() -> MemoryContent {
    let mut model = WeakDom::new();
    model.new_instance("Part", "Thing", None);
    let rbxm = wavey_binary::serialize(&model).unwrap();
    let mut c = MemoryContent::new();
    let level: Vec<u8> = (0..10).collect();
    c.insert(
        "6f1d7c2a-3b9e-4a52-8d07-1c4e9b3a5f10",
        "data/level.bin",
        Kind::Data,
        "abc123",
        level,
    );
    c.insert(
        "6f1d7c2a-3b9e-4a52-8d07-1c4e9b3a5f11",
        "data/notes.txt",
        Kind::Text,
        "00",
        b"hi there".to_vec(),
    );
    c.insert(PIC, "assets/pic.png", Kind::Texture, "01", vec![0x89]);
    c.insert(
        "6f1d7c2a-3b9e-4a52-8d07-1c4e9b3a5f12",
        "assets/thing.rbxm",
        Kind::Model,
        "02",
        rbxm,
    );
    c
}

fn run(source: &str, project: Option<MemoryContent>) -> Vec<String> {
    run_with(
        source,
        Services {
            project: project.map(|c| Arc::new(c) as _),
            ..Services::default()
        },
    )
}

fn run_with(source: &str, services: Services) -> Vec<String> {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let sss = dom.new_instance("ServerScriptService", "ServerScriptService", None);
    let script = dom.new_instance("Script", "Main", Some(sss));
    dom.set_property(script, "Source", Variant::String(source.into()))
        .unwrap();
    dom.take_changes();
    let db = ReflectionDatabase::shared().clone();
    let mut vm = ServerVm::new(Rc::new(RefCell::new(dom)), db, Rc::new(NoPhysics)).unwrap();
    vm.set_services(services);
    vm.start_script(script).unwrap();
    vm.resume();
    vm.take_output().lines().to_vec()
}

#[test]
fn data_reads_any_file_byte_for_byte() {
    let lines = run(
        r#"local W = game:GetService("Wavey")
        print(W == game:GetService("Wavey"), tostring(W))
        print(W.Data:Exists("data/level.bin"), W.Data:Exists("nope"))
        local b = W.Data:ReadBytesAsync("data/level.bin")
        print(buffer.len(b), buffer.readu8(b, 0), buffer.readu8(b, 9))
        print(W.Data:ReadStringAsync("data/notes.txt"))
        print(W.Data:GetSize("data/level.bin"), W.Data:GetHash("data/level.bin"))
        local s = W.Data:OpenAsync("data/level.bin")
        local first = s:ReadAsync(4)
        print(s.Size, buffer.len(first), s.Position, buffer.readu8(s:ReadAtAsync(7, 5), 0))
        s:Seek(8)
        print(buffer.len(s:ReadAsync(100)), s.Position)
        print(#W.Data:List(), #W.Data:List("data/n"))"#,
        Some(content()),
    );
    assert_eq!(
        lines,
        [
            "true Wavey",
            "true false",
            "10 0 9",
            "hi there",
            "10 abc123",
            "10 4 4 7",
            "2 10",
            "2 1",
        ]
    );
}

#[test]
fn errors_carry_stable_codes() {
    let lines = run(
        r#"local W = game:GetService("Wavey")
        local function code(f, ...)
            local ok, err = pcall(f, ...)
            return ok, string.match(tostring(err), "%[(WAVEY_E_[A-Z_]+)%]")
        end
        print(code(function() return W.Data:ReadBytesAsync("missing.bin") end))
        print(code(function() return W.Data:ReadBytesAsync("assets/pic.png") end))
        print(code(function() return W.Data:ReadBytesAsync(5) end))
        print(code(function() return W.Assets:LoadModelAsync("data/level.bin") end))
        print(code(function() return W.Assets:List(nil, "Hologram") end))"#,
        Some(content()),
    );
    assert_eq!(
        lines,
        [
            "false WAVEY_E_NOT_FOUND",
            "false WAVEY_E_PERMISSION",
            "false WAVEY_E_INVALID_ARGUMENT",
            "false WAVEY_E_UNSUPPORTED",
            "false WAVEY_E_INVALID_ARGUMENT",
        ]
    );
}

#[test]
fn assets_resolve_list_and_load_models() {
    let lines = run(
        r#"local W = game:GetService("Wavey")
        print(W.Assets:ResolveContent("assets/pic.png"))
        print(W.Assets:ResolveContent("assets/pic.png#mesh:Hull"))
        local info = W.Assets:GetInfo("assets/pic.png")
        print(info.Kind, info.Size, info.ExposesSource, W.Assets:GetInfo("x") == nil)
        print(#W.Assets:List(), #W.Assets:List(nil, "Texture"), #W.Assets:List("data/"))
        local calls = 0
        local result = W.Assets:PreloadAsync({"assets/pic.png", "gone.png"}, function() calls += 1 end)
        print(#result.Failed, result.Failed[1], calls)
        local m = W.Assets:LoadModelAsync("assets/thing.rbxm")
        print(m.ClassName, m.Name, m.Parent)"#,
        Some(content()),
    );
    assert_eq!(
        lines,
        [
            format!("waveyasset://{PIC}"),
            format!("waveyasset://{PIC}/mesh:Hull"),
            "Texture 1 false true".to_string(),
            "4 1 2".to_string(),
            "1 gone.png 2".to_string(),
            "Part Thing nil".to_string(),
        ]
    );
}

#[test]
fn no_project_is_empty_not_an_error() {
    let lines = run(
        r#"local W = game:GetService("Wavey")
        print(W.Data:Exists("a"), #W.Data:List(), #W.Assets:List())"#,
        None,
    );
    assert_eq!(lines, ["false 0 0"]);
}

fn saving(source: &str, root: &std::path::Path) -> Vec<String> {
    run_with(
        source,
        Services {
            saves: Some(root.to_path_buf()),
            ..Services::default()
        },
    )
}

#[test]
fn save_slots_keep_values_between_runs() {
    let dir = tempfile::tempdir().unwrap();
    let first = saving(
        r#"local Save = game:GetService("Wavey").Save
        local slot = Save:GetSlot("main")
        print(slot.Name, slot:Exists(), slot:ReadAsync())
        slot:WriteAsync({ level = 3, name = "Ada", items = { "sword", "key" }, done = false }, 2)
        local info = slot:GetInfo()
        print(slot:Exists(), info.SchemaVersion, info.Size > 0, #Save:ListSlots())
        local b = buffer.create(3)
        buffer.writeu8(b, 2, 7)
        Save:GetSlot("raw"):WriteBytesAsync(b)"#,
        dir.path(),
    );
    assert_eq!(first, ["main false nil nil", "true 2 true 1"]);
    let second = saving(
        r#"local Save = game:GetService("Wavey").Save
        local value, info = Save:GetSlot("main"):ReadAsync()
        print(value.level, value.name, value.items[2], value.done, info.SchemaVersion)
        print(buffer.readu8(Save:GetSlot("raw"):ReadBytesAsync(), 2), #Save:ListSlots())
        Save:GetSlot("main"):WriteAsync({ level = 4 })
        print(#Save:GetSlot("main"):ListBackups())
        Save:GetSlot("main"):RestoreBackupAsync("backup-1")
        print(Save:GetSlot("main"):ReadAsync().level)
        Save:DeleteSlot("raw")
        print(#Save:ListSlots())"#,
        dir.path(),
    );
    assert_eq!(second, ["3 Ada key false 2", "7 2", "1", "3", "1"]);
}

#[test]
fn save_refuses_what_json_cannot_hold() {
    let dir = tempfile::tempdir().unwrap();
    let lines = saving(
        r#"local Save = game:GetService("Wavey").Save
        local slot = Save:GetSlot("s")
        local cyclic = {}
        cyclic.self = cyclic
        for _, bad in { { f = print }, { v = Vector3.new() }, cyclic, { 1, 2, x = 3 }, 0/0 } do
            local ok, err = pcall(slot.WriteAsync, slot, bad)
            print(ok, string.match(err, "^%[WAVEY_E_%u+_?%u*%]"))
        end
        print(pcall(Save.GetSlot, Save, "../up"))
        print(slot:Exists())"#,
        dir.path(),
    );
    assert_eq!(lines.len(), 7, "{lines:#?}");
    for line in &lines[..5] {
        assert_eq!(line, "false [WAVEY_E_INVALID_ARGUMENT]");
    }
    assert!(
        lines[5].starts_with("false [WAVEY_E_INVALID_ARGUMENT]"),
        "{}",
        lines[5]
    );
    assert_eq!(lines[6], "false");
}

#[test]
fn a_failed_write_raises_and_fires_write_failed() {
    let dir = tempfile::tempdir().unwrap();
    // A file where the slot's folder should go: the write can't land.
    std::fs::create_dir_all(dir.path().join("slots")).unwrap();
    std::fs::write(dir.path().join("slots/blocked"), b"").unwrap();
    let lines = saving(
        r#"local Save = game:GetService("Wavey").Save
        Save.WriteFailed:Connect(function(name, code) print("failed", name, code) end)
        local slot = Save:GetSlot("blocked")
        print(pcall(slot.WriteAsync, slot, { 1 }))"#,
        dir.path(),
    );
    assert!(lines.iter().any(|l| l == "failed blocked IO"), "{lines:#?}");
    assert!(
        lines.iter().any(|l| l.starts_with("false [WAVEY_E_IO]")),
        "{lines:#?}"
    );
}

#[test]
fn a_damaged_slot_reads_its_backup_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let saves = wavey_save::Saves::new(dir.path());
    saves
        .write("s", wavey_save::ContentType::Json, b"1", 0)
        .unwrap();
    saves
        .write("s", wavey_save::ContentType::Json, b"2", 0)
        .unwrap();
    let current = dir.path().join("slots/s/current.wsave");
    let mut bytes = std::fs::read(&current).unwrap();
    *bytes.last_mut().unwrap() = b'9';
    std::fs::write(&current, bytes).unwrap();
    let lines = saving(
        r#"print(game:GetService("Wavey").Save:GetSlot("s"):ReadAsync())"#,
        dir.path(),
    );
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("backup-1"), "{}", lines[0]);
    assert!(lines[1].starts_with("1 table"), "{}", lines[1]);
}

#[test]
fn saving_without_a_save_folder_says_why() {
    let lines = run(
        r#"local ok, err = pcall(function() return game:GetService("Wavey").Save:ListSlots() end)
        print(ok, err)"#,
        None,
    );
    assert!(
        lines[0].starts_with("false [WAVEY_E_UNAVAILABLE]"),
        "{lines:?}"
    );
}
