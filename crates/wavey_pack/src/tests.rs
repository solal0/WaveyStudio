use std::io::{Cursor, Write};

use super::*;

fn game() -> Game {
    Game {
        game_id: "com.example.test".into(),
        title: "Test".into(),
        version: "1.0.0".into(),
        hide_roblox_ui: false,
    }
}

fn sample() -> Vec<u8> {
    let mut writer = PackWriter::new(game(), "scenes/Main.wavey");
    writer.add_scene("Main", "scenes/Main.wavey", b"scene bytes, long enough to deflate: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_vec());
    let data = writer.add_payload(b"x,y\n1,2\n".to_vec());
    let mesh = writer.add_payload(vec![7; 300]);
    writer.add_asset(Asset {
        guid: "11111111-1111-1111-1111-111111111111".into(),
        path: "data/levels.csv".into(),
        kind: "Data".into(),
        payload: data.clone(),
        size: 8,
        readable: true,
        sub_assets: Vec::new(),
    });
    writer.add_asset(Asset {
        guid: "22222222-2222-2222-2222-222222222222".into(),
        path: "assets/ship.glb".into(),
        kind: "Model".into(),
        // Same bytes as the CSV: one payload, two rows.
        payload: data,
        size: 8,
        readable: false,
        sub_assets: vec![SubAsset {
            key: "mesh:Hull".into(),
            payload: mesh,
            size: 300,
        }],
    });
    writer.add_roblox_id(507766388, b"animation".to_vec());
    writer.add_roblox_native("sky/sky512_up.tex", b"sky".to_vec());
    writer
        .add_notice("THIRD-PARTY.txt", b"notices".to_vec())
        .unwrap();
    let mut out = Cursor::new(Vec::new());
    writer.write(&mut out).unwrap();
    out.into_inner()
}

#[test]
fn a_pack_reads_back_what_was_written() {
    let pack = PackReader::from_bytes(sample()).unwrap();
    assert_eq!(pack.manifest().game, game());
    assert!(pack
        .scene("scenes/Main.wavey")
        .unwrap()
        .starts_with(b"scene bytes"));
    assert_eq!(
        pack.asset("11111111-1111-1111-1111-111111111111", None)
            .unwrap(),
        b"x,y\n1,2\n"
    );
    assert_eq!(
        pack.asset("22222222-2222-2222-2222-222222222222", Some("mesh:Hull"))
            .unwrap(),
        vec![7; 300]
    );
    assert_eq!(pack.roblox_id(507766388).unwrap().unwrap(), b"animation");
    assert_eq!(
        pack.roblox_native("sky/sky512_up.tex").unwrap().unwrap(),
        b"sky"
    );
    assert!(pack.roblox_id(1).is_none());
    assert_eq!(
        pack.manifest().paths["data/levels.csv"],
        "11111111-1111-1111-1111-111111111111"
    );
    pack.verify_all().unwrap();
    // Deduplicated: scene, CSV, mesh, animation, sky.
    assert_eq!(pack.manifest().content.len(), 5);

    let content = PackContent(std::sync::Arc::new(pack));
    use wavey_assets::project::Content;
    let entries = content.entries();
    assert_eq!(entries.len(), 2);
    assert!(content.find("data/levels.csv").unwrap().readable);
}

#[test]
fn the_same_inputs_give_the_same_bytes_and_the_manifest_comes_first() {
    let (a, b) = (sample(), sample());
    assert_eq!(a, b);
    let mut zip = zip::ZipArchive::new(Cursor::new(a)).unwrap();
    let first = zip.by_index(0).unwrap();
    assert_eq!(first.name(), MANIFEST);
    assert_eq!(first.compression(), zip::CompressionMethod::Stored);
    assert_eq!(first.last_modified(), Some(zip::DateTime::default()));
}

/// Rewrites `pack` with `f` applied to each (name, bytes), keeping order.
fn rewrite(pack: &[u8], f: impl Fn(&str, Vec<u8>) -> Option<(String, Vec<u8>)>) -> Vec<u8> {
    let mut zip = zip::ZipArchive::new(Cursor::new(pack.to_vec())).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let name = entry.name().to_owned();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        let method = entry.compression();
        drop(entry);
        if let Some((name, bytes)) = f(&name, bytes) {
            let options = zip::write::SimpleFileOptions::default().compression_method(method);
            out.start_file(name, options).unwrap();
            out.write_all(&bytes).unwrap();
        }
    }
    out.finish().unwrap().into_inner()
}

fn refused(pack: Vec<u8>) -> String {
    PackReader::from_bytes(pack).unwrap_err().to_string()
}

#[test]
fn a_pack_outside_the_layout_is_refused() {
    let pack = sample();
    for evil in [
        "../evil",
        "content/../x",
        "/abs",
        "C:/x",
        "content\\aa\\x",
        "other/file",
        "wavepack/LICENSES/a/b",
    ] {
        let bad = rewrite(&pack, |name, bytes| {
            Some((
                if name.starts_with("wavepack/LICENSES/") {
                    evil.to_owned()
                } else {
                    name.to_owned()
                },
                bytes,
            ))
        });
        assert!(refused(bad).contains("outside the pack's layout"), "{evil}");
    }
    // An extra payload the manifest doesn't name.
    let extra = rewrite(&pack, |name, bytes| Some((name.to_owned(), bytes)));
    let mut zip = zip::ZipWriter::new_append(Cursor::new(extra)).unwrap();
    let ghost = sha256(b"ghost");
    zip.start_file(entry_name(&ghost), zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"ghost").unwrap();
    let extra = zip.finish().unwrap().into_inner();
    assert!(refused(extra).contains("isn't in the manifest"));
    // A missing payload.
    let missing = rewrite(&pack, |name, bytes| {
        (!name.contains(&sha256(b"sky"))).then(|| (name.to_owned(), bytes))
    });
    assert!(refused(missing).contains("missing"));
}

#[test]
fn tampering_is_caught() {
    let pack = sample();
    // An edited manifest no longer matches its hash.
    let edited = rewrite(&pack, |name, bytes| {
        let bytes = if name == MANIFEST {
            String::from_utf8(bytes)
                .unwrap()
                .replace("Test", "Evil")
                .into_bytes()
        } else {
            bytes
        };
        Some((name.to_owned(), bytes))
    });
    assert!(refused(edited).contains("doesn't match its hash"));
    // A payload swapped for other bytes of the same size opens, but reading
    // it fails.
    let sky = sha256(b"sky");
    let swapped = rewrite(&pack, |name, bytes| {
        Some((
            name.to_owned(),
            if name.ends_with(&sky) {
                b"SKY".to_vec()
            } else {
                bytes
            },
        ))
    });
    let reader = PackReader::from_bytes(swapped).unwrap();
    assert!(matches!(
        reader.roblox_native("sky/sky512_up.tex"),
        Some(Err(Error::Corrupt(_)))
    ));
    assert!(reader.verify_all().is_err());
}

#[test]
fn a_newer_pack_is_refused_with_a_reason() {
    let pack = sample();
    let mut zip = zip::ZipArchive::new(Cursor::new(pack.clone())).unwrap();
    let mut json = String::new();
    std::io::Read::read_to_string(&mut zip.by_name(MANIFEST).unwrap(), &mut json).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["requires"]["runtimeApiLevel"] = (RUNTIME_API_LEVEL + 1).into();
    value["integrity"]["manifestHash"] = Manifest::hash_json(&value).into();
    let newer = serde_json::to_vec(&value).unwrap();
    let pack = rewrite(&pack, |name, bytes| {
        Some((
            name.to_owned(),
            if name == MANIFEST {
                newer.clone()
            } else {
                bytes
            },
        ))
    });
    assert!(refused(pack).contains("newer Wavey Player"));
}

#[test]
fn a_zip_bomb_is_refused() {
    let mut writer = PackWriter::new(game(), "s");
    writer.add_scene("s", "s", vec![0; 4 * 1024 * 1024]);
    let mut out = Cursor::new(Vec::new());
    writer.write(&mut out).unwrap();
    let limits = Limits {
        ratio: 10,
        ..Limits::default()
    };
    let err = PackReader::with_limits(Cursor::new(out.into_inner()), limits).unwrap_err();
    assert!(err.to_string().contains("far more than it holds"), "{err}");
}
