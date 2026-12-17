use std::sync::atomic::AtomicBool;

use super::*;
use crate::meta::Include;

pub(crate) fn new_project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("My Game");
    let project = Project::create(&root, "My Game", b"<wavey!>scene").unwrap();
    (dir, project)
}

fn write(project: &Project, rel: &str, bytes: &[u8]) {
    let path = project.path(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn create_lays_out_the_project() {
    let (_dir, project) = new_project();
    let root = project.root();
    for path in [
        "wavey.project.json",
        ".gitignore",
        "scenes/Main.wavey",
        "assets",
        "data",
        ".wavey",
    ] {
        assert!(root.join(path).exists(), "{path}");
    }
    assert_eq!(
        project.entry_scene(),
        root.join("scenes").join("Main.wavey")
    );
    assert_eq!(
        Project::find(&root.join("scenes/Main.wavey")).unwrap(),
        root
    );
    assert_eq!(Project::find(root).unwrap(), root);
    let gitignore = std::fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(gitignore.contains("build/") && gitignore.contains(".wavey/"));
    // A second create in the same folder is refused.
    assert!(matches!(
        Project::create(root, "Again", b""),
        Err(Error::Exists(_))
    ));
}

#[test]
fn open_indexes_new_files_and_imports_them() {
    let (_dir, project) = new_project();
    write(&project, "data/levels/one.lvl", &[0, 1, 2, 3, 255]);
    write(&project, "assets/notes.txt", b"hello");
    write(&project, "assets/Thumbs.db", b"junk");
    let (project, report) = Project::open(project.root()).unwrap();
    assert_eq!(
        report.added,
        vec!["assets/notes.txt", "data/levels/one.lvl"]
    );

    let entry = project.content().find("data/levels/one.lvl").unwrap();
    assert_eq!(entry.kind, Kind::Data);
    assert_eq!(entry.size, 5);
    assert!(entry.readable);
    assert_eq!(entry.sha256, crate::sha256(&[0, 1, 2, 3, 255]));
    assert_eq!(
        project.content().read(&entry.guid, None).unwrap(),
        vec![0, 1, 2, 3, 255]
    );
    assert_eq!(
        project.content().read_at(&entry.guid, 3, 9).unwrap(),
        vec![3, 255]
    );
    assert_eq!(
        project.content().find("assets/notes.txt").unwrap().kind,
        Kind::Text
    );
    assert!(project.content().find("assets/Thumbs.db").is_none());

    let sidecar = project.path("data/levels/one.lvl.wavemeta");
    let meta = AssetMeta::load(&sidecar).unwrap();
    assert_eq!(meta.guid, entry.guid);
    assert_eq!(meta.status, Status::Ok);
    assert_eq!(meta.include, Include::Auto);

    // Opening again keeps every GUID and imports nothing.
    let (again, report) = Project::open(project.root()).unwrap();
    assert_eq!(report, Reconciled::default());
    assert_eq!(
        again.content().find("data/levels/one.lvl").unwrap().guid,
        entry.guid
    );
}

#[test]
fn changed_file_is_reimported_with_its_guid() {
    let (_dir, project) = new_project();
    write(&project, "assets/a.txt", b"one");
    let (project, _) = Project::open(project.root()).unwrap();
    let guid = project.content().find("assets/a.txt").unwrap().guid;
    // Different size, so the hash cache can't mistake it.
    write(&project, "assets/a.txt", b"three");
    let (project, report) = Project::open(project.root()).unwrap();
    assert_eq!(report.reimported, vec!["assets/a.txt"]);
    let entry = project.content().find("assets/a.txt").unwrap();
    assert_eq!(entry.guid, guid);
    assert_eq!(entry.sha256, crate::sha256(b"three"));
}

#[test]
fn deleting_the_state_folder_rebuilds_the_same_database() {
    let (_dir, project) = new_project();
    write(&project, "assets/a.bin", &[9; 100]);
    let (project, _) = Project::open(project.root()).unwrap();
    let before = project.content().entries();
    std::fs::remove_dir_all(project.root().join(".wavey")).unwrap();
    let (project, report) = Project::open(project.root()).unwrap();
    assert!(report.added.is_empty());
    assert_eq!(project.content().entries(), before);
}

#[test]
fn missing_files_are_reported_and_moves_relinked() {
    let (_dir, project) = new_project();
    write(&project, "assets/old/a.bin", &[7; 10]);
    let (project, _) = Project::open(project.root()).unwrap();
    let guid = project.content().find("assets/old/a.bin").unwrap().guid;

    // Moved outside Studio, without its sidecar.
    write(&project, "assets/new/a.bin", &[7; 10]);
    std::fs::remove_file(project.path("assets/old/a.bin")).unwrap();
    let (project, report) = Project::open(project.root()).unwrap();
    assert_eq!(report.missing, vec!["assets/old/a.bin"]);
    assert_eq!(
        report.moved,
        vec![(
            "assets/old/a.bin".to_string(),
            "assets/new/a.bin".to_string()
        )]
    );
    // The orphan sidecar is still there, and its asset isn't served.
    assert!(project.path("assets/old/a.bin.wavemeta").exists());
    assert!(wavey_assets::project::Content::entry(&**project.library(), &guid).is_none());

    project
        .relink("assets/old/a.bin", "assets/new/a.bin")
        .unwrap();
    assert_eq!(
        project.content().find("assets/new/a.bin").unwrap().guid,
        guid
    );
    assert!(!project.path("assets/old/a.bin.wavemeta").exists());
    let (project, report) = Project::open(project.root()).unwrap();
    assert!(report.missing.is_empty());
    assert_eq!(
        project.content().find("assets/new/a.bin").unwrap().guid,
        guid
    );
}

#[test]
fn guid_clashes_are_resolved() {
    let (_dir, project) = new_project();
    write(&project, "assets/a.bin", &[1]);
    let (project, _) = Project::open(project.root()).unwrap();
    // A copied file and sidecar: the same GUID twice.
    std::fs::copy(project.path("assets/a.bin"), project.path("assets/b.bin")).unwrap();
    std::fs::copy(
        project.path("assets/a.bin.wavemeta"),
        project.path("assets/b.bin.wavemeta"),
    )
    .unwrap();
    let (project, report) = Project::open(project.root()).unwrap();
    assert_eq!(report.regenerated, vec!["assets/b.bin"]);
    let a = project.content().find("assets/a.bin").unwrap().guid;
    let b = project.content().find("assets/b.bin").unwrap().guid;
    assert_ne!(a, b);
}

#[test]
fn broken_known_file_is_kept_as_raw_data() {
    let (_dir, project) = new_project();
    write(
        &project,
        "assets/broken.png",
        &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0],
    );
    let (project, report) = Project::open(project.root()).unwrap();
    assert_eq!(report.failed.len(), 1);
    let meta = project.library().get("assets/broken.png").unwrap();
    assert_eq!(meta.status, Status::ImportFailed);
    assert_eq!(meta.kind, Kind::Data);
    assert!(project.path("assets/broken.png").exists());
}

#[test]
fn newer_manifest_opens_read_only() {
    let (_dir, project) = new_project();
    write(&project, "assets/a.bin", &[1]);
    let path = project.root().join(MANIFEST);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replace("\"formatVersion\": 1", "\"formatVersion\": 99"),
    )
    .unwrap();
    let (mut project, _) = Project::open(project.root()).unwrap();
    assert!(project.read_only());
    // Indexed for reading, but no sidecar written.
    assert!(!project.path("assets/a.bin.wavemeta").exists());
    assert!(matches!(
        project.edit_manifest(|m| m.name = "x".into()),
        Err(Error::ReadOnly)
    ));
}

#[test]
fn not_a_project() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        Project::open(dir.path()),
        Err(Error::NotAProject(_))
    ));
    assert!(Project::find(dir.path()).is_none());
    let _ = AtomicBool::new(false);
}

#[test]
fn work_on_every_core_comes_back_in_order() {
    let items: Vec<usize> = (0..1000).collect();
    let doubled = super::on_every_core(&items, |i| i * 2);
    assert_eq!(doubled, items.iter().map(|i| i * 2).collect::<Vec<_>>());
}
