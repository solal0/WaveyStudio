use std::sync::atomic::AtomicBool;

use super::*;
use crate::project::tests::new_project;

fn drop_dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn import(project: &Project, sources: &[PathBuf], dest: &str, options: &Options) -> Summary {
    let plan = plan(project, sources, dest, options).unwrap();
    run(
        project,
        &plan,
        options,
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .unwrap()
}

#[test]
fn unknown_file_round_trips_byte_for_byte() {
    let (_dir, project) = new_project();
    let outside = drop_dir();
    let bytes: Vec<u8> = (0..=255u8).cycle().take(70_000).collect();
    let source = outside.path().join("level.weird-ext");
    std::fs::write(&source, &bytes).unwrap();

    let summary = import(&project, &[source], "data", &Options::new());
    assert_eq!(summary.imported.len(), 1);
    let imported = &summary.imported[0];
    assert_eq!(imported.path, "data/level.weird-ext");
    assert_eq!(imported.kind, Kind::Data);
    assert_eq!(imported.status, Status::Ok);
    let content = project.content();
    assert_eq!(content.read(&imported.guid, None).unwrap(), bytes);
    assert_eq!(
        content.find("data/level.weird-ext").unwrap().sha256,
        crate::sha256(&bytes)
    );
    // No temp file left behind.
    let names: Vec<_> = std::fs::read_dir(project.path("data"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
}

#[test]
fn folders_keep_their_shape_and_skip_junk() {
    let (_dir, project) = new_project();
    let outside = drop_dir();
    let pack = outside.path().join("Pack");
    std::fs::create_dir_all(pack.join("sub/deeper")).unwrap();
    std::fs::create_dir_all(pack.join("empty")).unwrap();
    std::fs::write(pack.join("a.txt"), b"a").unwrap();
    std::fs::write(pack.join("sub/b.csv"), b"x,y").unwrap();
    std::fs::write(pack.join("sub/deeper/c"), [0u8, 1]).unwrap();
    std::fs::write(pack.join("Thumbs.db"), b"junk").unwrap();

    let summary = import(&project, &[pack], "assets", &Options::new());
    let mut paths: Vec<_> = summary.imported.iter().map(|i| i.path.as_str()).collect();
    paths.sort();
    assert_eq!(
        paths,
        vec![
            "assets/Pack/a.txt",
            "assets/Pack/sub/b.csv",
            "assets/Pack/sub/deeper/c"
        ]
    );
    assert!(project.path("assets/Pack/empty").is_dir());
    assert!(!project.path("assets/Pack/Thumbs.db").exists());
    assert!(summary.skipped.iter().any(|(_, why)| why == "ignored"));
}

#[test]
fn collisions_keep_both_replace_or_skip() {
    let (_dir, project) = new_project();
    let outside = drop_dir();
    let source = outside.path().join("A.TXT");
    std::fs::write(&source, b"first").unwrap();
    let first = import(
        &project,
        std::slice::from_ref(&source),
        "assets",
        &Options::new(),
    );
    let guid = first.imported[0].guid.clone();

    // Differs only by case: still a collision.
    let source = outside.path().join("a.txt");
    std::fs::write(&source, b"second").unwrap();
    let both = import(
        &project,
        std::slice::from_ref(&source),
        "assets",
        &Options::new(),
    );
    assert_eq!(both.imported[0].path, "assets/a (2).txt");

    let replace = Options {
        collision: Collision::Replace,
        ..Options::new()
    };
    std::fs::write(&source, b"third!").unwrap();
    let replaced = import(&project, std::slice::from_ref(&source), "assets", &replace);
    assert_eq!(replaced.imported[0].path, "assets/A.TXT");
    assert_eq!(replaced.imported[0].guid, guid);
    assert_eq!(
        std::fs::read(project.path("assets/A.TXT")).unwrap(),
        b"third!"
    );

    let skip = Options {
        collision: Collision::Skip,
        ..Options::new()
    };
    let skipped = import(&project, &[source], "assets", &skip);
    assert!(skipped.imported.is_empty());
    assert_eq!(skipped.skipped.len(), 1);
}

#[test]
fn duplicates_can_reference_the_existing_asset() {
    let (_dir, project) = new_project();
    let outside = drop_dir();
    let one = outside.path().join("one.bin");
    let two = outside.path().join("two.bin");
    std::fs::write(&one, [5u8; 32]).unwrap();
    std::fs::write(&two, [5u8; 32]).unwrap();
    import(&project, &[one], "assets", &Options::new());
    let reference = Options {
        duplicate: Duplicate::Reference,
        ..Options::new()
    };
    let summary = import(&project, &[two], "assets", &reference);
    assert!(summary.imported.is_empty());
    assert_eq!(summary.referenced[0].1, "assets/one.bin");
    assert!(!project.path("assets/two.bin").exists());
}

#[test]
fn illegal_names_are_fixed_and_remembered() {
    let (_dir, project) = new_project();
    let outside = drop_dir();
    // A name Windows can't hold can't be made here either: plan a legal
    // file, then give its item the name a drop from elsewhere would have.
    let source = outside.path().join("legal.dat");
    std::fs::write(&source, b"x").unwrap();
    let options = Options::new();
    let mut plan = plan(&project, &[source], "data", &options).unwrap();
    plan.items[0].dest = "data/aux_.dat".into();
    plan.items[0].original_name = Some("aux.dat".into());
    let summary = run(
        &project,
        &plan,
        &options,
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    let meta = project.library().get(&summary.imported[0].path).unwrap();
    assert_eq!(meta.original_name.as_deref(), Some("aux.dat"));
}

#[test]
fn cancel_leaves_copies_pending() {
    let (_dir, project) = new_project();
    let outside = drop_dir();
    let source = outside.path().join("a.png");
    std::fs::write(&source, b"not really a png").unwrap();
    let options = Options::new();
    let plan = plan(&project, &[source], "assets", &options).unwrap();
    let cancel = AtomicBool::new(false);
    let summary = run(
        &project,
        &plan,
        &options,
        &mut |p| {
            if p.stage == Stage::Importing {
                cancel.store(true, Ordering::Relaxed);
            }
        },
        &cancel,
    )
    .unwrap();
    assert!(summary.cancelled);
    assert_eq!(summary.imported[0].status, Status::PendingImport);
    // The next open resumes it.
    let (project, _) = Project::open(project.root()).unwrap();
    let meta = project.library().get("assets/a.png").unwrap();
    assert_eq!(meta.status, Status::ImportFailed);
}

#[test]
fn destination_must_be_an_asset_root() {
    let (_dir, project) = new_project();
    assert!(plan(&project, &[], "scenes", &Options::new()).is_err());
    assert!(plan(&project, &[], "../x", &Options::new()).is_err());
    assert!(plan(&project, &[], "assets/deep/er", &Options::new()).is_ok());
}

#[test]
fn progress_counts_items_and_bytes() {
    let (_dir, project) = new_project();
    let outside = drop_dir();
    let a = outside.path().join("a.bin");
    let b = outside.path().join("b.bin");
    std::fs::write(&a, [1u8; 10]).unwrap();
    std::fs::write(&b, [2u8; 20]).unwrap();
    let options = Options::new();
    let plan = plan(&project, &[a, b], "assets", &options).unwrap();
    assert_eq!(plan.bytes, 30);
    let mut last = None;
    run(
        &project,
        &plan,
        &options,
        &mut |p| last = Some(p.clone()),
        &AtomicBool::new(false),
    )
    .unwrap();
    let last = last.unwrap();
    assert_eq!(last.stage, Stage::Importing);
    assert_eq!((last.items_done, last.items), (2, 2));
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut out);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    out.into_inner()
}

#[test]
fn a_zip_comes_in_as_its_folder_and_nothing_escapes() {
    let (_dir, project) = new_project();
    let outside = drop_dir();
    let archive = outside.path().join("Pack.zip");
    std::fs::write(
        &archive,
        zip_of(&[
            ("levels/a.csv", b"x,y\n1,2\n"),
            ("b.bin", &[0, 1, 2, 3]),
            ("../evil.txt", b"out"),
            ("__MACOSX/._b.bin", b"junk"),
            ("con.txt", b"device name"),
        ]),
    )
    .unwrap();
    let options = Options::new();
    let plan = plan(&project, std::slice::from_ref(&archive), "assets", &options).unwrap();
    let staging = project.root().join(crate::STATE_DIR).join(STAGING);
    assert!(staging.read_dir().unwrap().next().is_some());
    let summary = run(
        &project,
        &plan,
        &options,
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    drop(plan);

    let mut paths: Vec<&str> = summary.imported.iter().map(|i| i.path.as_str()).collect();
    paths.sort();
    assert_eq!(
        paths,
        [
            "assets/Pack/b.bin",
            "assets/Pack/con_.txt",
            "assets/Pack/levels/a.csv"
        ]
    );
    assert!(summary
        .skipped
        .iter()
        .any(
            |(path, why)| path.to_string_lossy().ends_with("../evil.txt") && why.contains("leaves")
        ));
    assert!(!project.root().join("evil.txt").exists());
    assert!(!project.root().join("assets").join("evil.txt").exists());
    let guid = &summary
        .imported
        .iter()
        .find(|i| i.path.ends_with("b.bin"))
        .unwrap()
        .guid;
    assert_eq!(
        crate::Content::read(&**project.library(), guid, None).unwrap(),
        [0, 1, 2, 3]
    );
    // The unpacked copy is gone once the plan is.
    assert!(staging.read_dir().unwrap().next().is_none());
}

#[test]
fn a_broken_zip_or_extraction_off_keeps_the_file() {
    let (_dir, project) = new_project();
    let outside = drop_dir();
    let broken = outside.path().join("broken.zip");
    std::fs::write(&broken, b"PK\x03\x04 not really a zip").unwrap();
    let summary = import(
        &project,
        std::slice::from_ref(&broken),
        "assets",
        &Options::new(),
    );
    assert_eq!(summary.imported[0].path, "assets/broken.zip");
    assert!(
        summary.notes[0].1.contains("kept as a file"),
        "{:?}",
        summary.notes
    );

    let good = outside.path().join("good.zip");
    std::fs::write(&good, zip_of(&[("a.txt", b"a")])).unwrap();
    let options = Options {
        extract_archives: false,
        ..Options::new()
    };
    let summary = import(&project, &[good], "assets", &options);
    assert_eq!(summary.imported[0].path, "assets/good.zip");
}
