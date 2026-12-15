use super::*;

fn saves() -> (tempfile::TempDir, Saves) {
    let dir = tempfile::tempdir().unwrap();
    let saves = Saves::new(dir.path().join("saves"));
    (dir, saves)
}

#[test]
fn a_slot_reads_back_what_was_written() {
    let (_dir, saves) = saves();
    assert_eq!(saves.read("main").unwrap(), None);
    let info = saves
        .write("main", ContentType::Json, br#"{"level":3}"#, 2)
        .unwrap();
    assert_eq!((info.size, info.schema_version), (11, 2));
    let loaded = saves.read("main").unwrap().unwrap();
    assert_eq!(loaded.body, br#"{"level":3}"#);
    assert_eq!(loaded.info.content_type, ContentType::Json);
    assert_eq!(loaded.recovered, None);
    assert_eq!(saves.list().len(), 1);
}

#[test]
fn bad_names_are_refused() {
    let (_dir, saves) = saves();
    for name in ["", "..", ".", "a/b", "a\\b", "c:", &"x".repeat(65)] {
        assert!(
            matches!(
                saves.write(name, ContentType::Bytes, b"", 0),
                Err(Error::InvalidName(_))
            ),
            "{name:?}"
        );
    }
    assert!(saves
        .write("slot-1.v2_x", ContentType::Bytes, b"", 0)
        .is_ok());
}

#[test]
fn overwrites_keep_three_backups_newest_first() {
    let (_dir, saves) = saves();
    for n in 1..=5u8 {
        saves.write("s", ContentType::Bytes, &[n], 0).unwrap();
    }
    let backups = saves.backups("s").unwrap();
    let ids: Vec<&str> = backups.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["backup-1", "backup-2", "backup-3"]);
    let dir = saves.root().join("slots/s");
    let body = |file: &str| std::fs::read(dir.join(file)).unwrap().last().copied();
    assert_eq!(body("backup-1.wsave"), Some(4));
    assert_eq!(body("backup-3.wsave"), Some(2));
    saves.restore("s", "backup-3").unwrap();
    assert_eq!(saves.read("s").unwrap().unwrap().body, [2]);
    assert_eq!(
        body("backup-1.wsave"),
        Some(5),
        "the restored-over save is kept"
    );
}

#[test]
fn a_damaged_save_falls_back_to_its_newest_sound_backup() {
    let (_dir, saves) = saves();
    saves.write("s", ContentType::Bytes, b"old", 0).unwrap();
    saves.write("s", ContentType::Bytes, b"new", 0).unwrap();
    let current = saves.root().join("slots/s/current.wsave");
    let mut bytes = std::fs::read(&current).unwrap();
    *bytes.last_mut().unwrap() ^= 0xff;
    std::fs::write(&current, bytes).unwrap();
    let loaded = saves.read("s").unwrap().unwrap();
    assert_eq!(loaded.body, b"old");
    let (id, why) = loaded.recovered.unwrap();
    assert_eq!(id, "backup-1");
    assert!(why.contains("checksum"), "{why}");
}

#[test]
fn a_cut_write_leaves_the_old_save_whole() {
    let (_dir, saves) = saves();
    saves.write("s", ContentType::Bytes, b"kept", 0).unwrap();
    // A crash before the rename: only the temporary file is new.
    let tmp = saves.root().join("slots/s/current.wsave.tmp");
    std::fs::write(&tmp, b"WSAVE\x10\x00").unwrap();
    assert_eq!(saves.read("s").unwrap().unwrap().body, b"kept");
    assert!(!tmp.exists(), "a stale temporary file is cleared");
}

#[test]
fn nothing_sound_is_an_error_not_empty_data() {
    let (_dir, saves) = saves();
    let dir = saves.root().join("slots/s");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("current.wsave"), b"garbage").unwrap();
    assert!(matches!(saves.read("s"), Err(Error::Corrupt(_))));
}

#[test]
fn deleting_removes_the_slot_and_its_backups() {
    let (_dir, saves) = saves();
    saves.write("s", ContentType::Bytes, b"1", 0).unwrap();
    saves.write("s", ContentType::Bytes, b"2", 0).unwrap();
    saves.delete("s").unwrap();
    saves.delete("s").unwrap();
    assert_eq!(saves.read("s").unwrap(), None);
    assert!(saves.list().is_empty());
}

#[test]
fn too_large_is_refused_before_anything_is_written() {
    let (_dir, saves) = saves();
    let big = vec![0u8; MAX_SIZE as usize + 1];
    assert!(matches!(
        saves.write("s", ContentType::Bytes, &big, 0),
        Err(Error::TooLarge(_))
    ));
    assert_eq!(saves.read("s").unwrap(), None);
}
