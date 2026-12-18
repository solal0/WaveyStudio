use std::sync::atomic::AtomicBool;

use crate::meta::{Include, Status};
use crate::project::tests::new_project;
use crate::{Content, Error, Project};

fn add(project: &Project, rel: &str, bytes: &[u8]) -> String {
    let path = project.path(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    project.reconcile(&AtomicBool::new(false));
    project.library().get(rel).unwrap().guid
}

fn sidecar(project: &Project, rel: &str) -> std::path::PathBuf {
    crate::meta::sidecar(&project.path(rel))
}

#[test]
fn a_move_keeps_the_guid_and_takes_the_sidecar_along() {
    let (_dir, project) = new_project();
    let guid = add(&project, "assets/a.qqq", b"payload");
    let to = project
        .move_asset("assets/a.qqq", "data/levels/a.qqq")
        .unwrap();
    assert_eq!(to, "data/levels/a.qqq");
    assert!(!project.path("assets/a.qqq").exists());
    assert!(!sidecar(&project, "assets/a.qqq").exists());
    assert!(sidecar(&project, &to).exists());
    assert_eq!(project.library().get(&to).unwrap().guid, guid);
    assert_eq!(project.library().read(&guid, None).unwrap(), b"payload");
    // A fresh open agrees: nothing new, nothing missing.
    let (again, report) = Project::open(project.root()).unwrap();
    assert!(
        report.added.is_empty() && report.missing.is_empty(),
        "{report:?}"
    );
    assert_eq!(again.library().get(&to).unwrap().guid, guid);
}

#[test]
fn renames_are_checked_and_made_legal() {
    let (_dir, project) = new_project();
    let guid = add(&project, "assets/a.qqq", b"1");
    add(&project, "assets/b.qqq", b"2");
    assert!(matches!(
        project.rename_asset("assets/a.qqq", "B.QQQ"),
        Err(Error::Exists(_))
    ));
    assert!(project.rename_asset("assets/a.qqq", "x/y").is_err());
    assert!(project.move_asset("assets/a.qqq", "scenes/a.qqq").is_err());
    assert_eq!(
        project.rename_asset("assets/a.qqq", "con.qqq").unwrap(),
        "assets/con_.qqq"
    );
    // Case only: the one file, renamed.
    assert_eq!(
        project.rename_asset("assets/con_.qqq", "CON_.qqq").unwrap(),
        "assets/CON_.qqq"
    );
    assert!(sidecar(&project, "assets/CON_.qqq").exists());
    assert_eq!(project.library().get("assets/CON_.qqq").unwrap().guid, guid);
}

#[test]
fn a_duplicate_is_a_new_asset_beside_the_old() {
    let (_dir, project) = new_project();
    let guid = add(&project, "assets/notes.txt", b"hello");
    let copy = project.duplicate_asset("assets/notes.txt").unwrap();
    assert_eq!(copy, "assets/notes (2).txt");
    let meta = project.library().get(&copy).unwrap();
    assert_ne!(meta.guid, guid);
    assert_eq!(meta.status, Status::Ok);
    assert_eq!(project.library().read(&meta.guid, None).unwrap(), b"hello");
}

#[test]
fn a_delete_goes_to_the_trash_with_its_sidecar() {
    let (_dir, project) = new_project();
    let guid = add(&project, "assets/a.qqq", b"keep me");
    let bin = project.delete_asset("assets/a.qqq").unwrap();
    assert!(project.library().get("assets/a.qqq").is_none());
    assert!(project.library().read(&guid, None).is_err());
    assert_eq!(std::fs::read(bin.join("assets/a.qqq")).unwrap(), b"keep me");
    assert!(crate::meta::sidecar(&bin.join("assets/a.qqq")).exists());
    // The trash is not an asset root: a reconcile doesn't bring it back.
    let report = project.reconcile(&AtomicBool::new(false));
    assert!(report.added.is_empty(), "{report:?}");
}

#[test]
fn replace_keeps_the_guid_and_options_stick() {
    let (dir, project) = new_project();
    let guid = add(&project, "assets/a.txt", b"old");
    let new = dir.path().join("new.txt");
    std::fs::write(&new, b"brand new").unwrap();
    let meta = project.replace_source("assets/a.txt", &new).unwrap();
    assert_eq!(meta.guid, guid);
    assert_eq!(meta.source.sha256, crate::sha256(b"brand new"));
    assert_eq!(project.library().read(&guid, None).unwrap(), b"brand new");

    project
        .set_options("assets/a.txt", Some(Include::Always), Some(true))
        .unwrap();
    let (again, _) = Project::open(project.root()).unwrap();
    let meta = again.library().get("assets/a.txt").unwrap();
    assert_eq!((meta.include, meta.expose_source), (Include::Always, true));
}

#[test]
fn a_roblox_origin_is_kept_and_forgotten() {
    let (_dir, project) = new_project();
    add(&project, "assets/a.qqq", b"payload");
    let meta = project.set_roblox_origin("assets/a.qqq", Some("rbxassetid://42")).unwrap();
    assert_eq!(meta.roblox_origin(), Some("rbxassetid://42"));
    let again = project.set_roblox_origin("assets/a.qqq", Some("rbxassetid://7")).unwrap();
    assert_eq!(again.tags.len(), 1);
    assert_eq!(project.library().get("assets/a.qqq").unwrap().roblox_origin(), Some("rbxassetid://7"));
    let gone = project.set_roblox_origin("assets/a.qqq", None).unwrap();
    assert_eq!(gone.roblox_origin(), None);
}
