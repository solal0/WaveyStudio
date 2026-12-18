use wavey_dom::{Content, Variant, WeakDom};

use super::{asset_id, kind_of, matching, place_assets};

#[test]
fn asset_ids_read_from_both_url_shapes_and_nothing_else() {
    assert_eq!(asset_id("rbxassetid://12345"), Some(12345));
    assert_eq!(asset_id("http://www.roblox.com/asset/?id=987"), Some(987));
    assert_eq!(asset_id("rbxasset://textures/face.png"), None);
    assert_eq!(asset_id("rbxassetid://0"), None);
    assert_eq!(asset_id(""), None);
}

#[test]
fn kinds_follow_the_property_name() {
    assert_eq!(kind_of("MeshId"), "Mesh");
    assert_eq!(kind_of("SoundId"), "Audio");
    assert_eq!(kind_of("AnimationId"), "Animation");
    assert_eq!(kind_of("TextureID"), "Image");
    assert_eq!(kind_of("Image"), "Image");
}

#[test]
fn the_place_lists_each_asset_once_with_everything_using_it() {
    let mut dom = WeakDom::new();
    let ws = dom.new_instance("Workspace", "Workspace", None);
    let a = dom.new_instance("Decal", "Logo", Some(ws));
    let b = dom.new_instance("Decal", "Logo2", Some(ws));
    let mesh = dom.new_instance("MeshPart", "Rock", Some(ws));
    let _ = dom.set_property(
        a,
        "Texture",
        Variant::Content(Content::Uri("rbxassetid://5".into())),
    );
    let _ = dom.set_property(b, "Texture", Variant::String("rbxassetid://5".into()));
    let _ = dom.set_property(
        mesh,
        "MeshId",
        Variant::Content(Content::Uri("rbxassetid://9".into())),
    );
    let _ = dom.set_property(
        mesh,
        "TextureID",
        Variant::Content(Content::Uri("rbxasset://x.png".into())),
    );
    let rows = place_assets(&dom);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id, 5);
    assert_eq!(rows[0].kind, "Image");
    assert_eq!(rows[0].users.len(), 2);
    assert!(rows[0].users.contains(&a) && rows[0].users.contains(&b));
    assert_eq!(rows[1].id, 9);
    assert_eq!(rows[1].kind, "Mesh");
    assert_eq!(rows[1].users, vec![mesh]);
    assert_eq!(matching(&rows, "mesh").len(), 1);
    assert_eq!(matching(&rows, "9").len(), 1);
    assert_eq!(matching(&rows, "").len(), 2);
}

#[test]
fn project_files_sort_by_path_and_match_by_path_or_kind() {
    use wavey_project::detect::detect;
    use wavey_project::meta::{AssetMeta, Status};
    use wavey_project::Kind;

    let meta = |kind: Kind, status: Status, message: Option<&str>| {
        let mut meta = AssetMeta::new(&detect("x", b"x"), "00".into(), 1);
        meta.kind = kind;
        meta.status = status;
        meta.messages = message.into_iter().map(str::to_owned).collect();
        meta
    };
    let rows = super::project_rows(vec![
        (
            "assets/b/Ship.glb".into(),
            meta(Kind::Model, Status::Ok, None),
        ),
        (
            "assets/a.qqq".into(),
            meta(Kind::Data, Status::ImportFailed, Some("bad")),
        ),
    ]);
    assert_eq!(rows[0].path, "assets/a.qqq");
    assert_eq!(rows[0].message.as_deref(), Some("bad"));
    assert!(super::status_label(rows[0].status).is_some_and(|(_, error)| error));
    assert_eq!(super::status_label(rows[1].status), None);
    let paths = |q: &str| {
        super::matching_files(&rows, q)
            .iter()
            .map(|r| r.path.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(paths("ship"), ["assets/b/Ship.glb"]);
    assert_eq!(paths("model"), ["assets/b/Ship.glb"]);
    assert_eq!(paths(""), ["assets/a.qqq", "assets/b/Ship.glb"]);
}

#[test]
fn the_import_strip_counts_items_and_fills_by_bytes() {
    use wavey_project::import::{Progress, Stage};
    let job = super::ImportJob::default();
    assert_eq!(job.describe().1, 0.0);
    *job.progress.lock().unwrap() = Some(Progress {
        stage: Stage::Copying,
        current: "assets/drop/big.bin".into(),
        items_done: 1,
        items: 4,
        bytes_done: 250,
        bytes: 1000,
    });
    let (text, fraction) = job.describe();
    assert!(
        text.contains("2") && text.contains("4") && text.contains("big.bin"),
        "{text}"
    );
    assert!(!text.contains("assets/drop"), "{text}");
    assert_eq!(fraction, 0.25);
    assert!(job.same(&job.clone()));
    assert!(!job.same(&super::ImportJob::default()));
}

#[test]
fn rows_say_size_and_what_the_import_found() {
    use wavey_project::detect::detect;
    use wavey_project::meta::AssetMeta;
    use wavey_project::Kind;

    assert_eq!(super::byte_size(640), "640 B");
    assert_eq!(super::byte_size(1_500_000), "1.5 MB");
    let mut meta = AssetMeta::new(&detect("a.png", b"x"), "ab".repeat(32), 2048);
    meta.kind = Kind::Texture;
    meta.info.insert("width".into(), 512.into());
    meta.info.insert("height".into(), 256.into());
    assert_eq!(super::facts(&meta), "512\u{00d7}256");
    meta.kind = Kind::Audio;
    meta.info.insert("duration".into(), 3.25.into());
    assert_eq!(super::facts(&meta), "3.2 s");
    let rows = super::project_rows(vec![("assets/a.png".into(), meta)]);
    assert!(rows[0].details.contains("2.0 KB"), "{}", rows[0].details);
    assert!(
        rows[0].details.contains("abababababab"),
        "{}",
        rows[0].details
    );
}

#[test]
fn project_asset_users_are_found_by_reference_and_in_scripts() {
    let guid = "6f1d7c2a-3b9e-4a52-8d07-1c4e9b3a5f10";
    let mut dom = WeakDom::new();
    let ws = dom.new_instance("Workspace", "Workspace", None);
    let mesh = dom.new_instance("MeshPart", "Rock", Some(ws));
    let script = dom.new_instance("Script", "Load", Some(ws));
    let other = dom.new_instance("Decal", "Other", Some(ws));
    let _ = dom.set_property(
        mesh,
        "MeshId",
        Variant::Content(Content::Uri(format!("wavey://{guid}/mesh:Rock"))),
    );
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(format!("local m = \"WAVEY://{}\"", guid.to_uppercase())),
    );
    let _ = dom.set_property(
        other,
        "Texture",
        Variant::Content(Content::Uri(
            "wavey://00000000-0000-4000-8000-000000000000".into(),
        )),
    );
    let mut users = super::project_asset_users(&dom, guid);
    users.sort();
    let mut want = vec![mesh, script];
    want.sort();
    assert_eq!(users, want);
}

#[test]
fn the_filter_keeps_one_kind_problems_and_unused_files() {
    use super::{used_guids, Filter, ProjectRow};
    use wavey_project::meta::{Include, Status};
    use wavey_project::Kind;
    let guid = "6f1d7c2a-3b9e-4a52-8d07-1c4e9b3a5f10";
    let row = |guid: &str, kind, status| ProjectRow {
        guid: guid.into(),
        path: "assets/x".into(),
        kind,
        status,
        message: None,
        facts: String::new(),
        details: String::new(),
        include: Include::Auto,
        expose_source: false,
        origin: None,
    };
    let mut dom = WeakDom::new();
    let part = dom.new_instance("MeshPart", "Part", None);
    dom.set_property(
        part,
        "MeshId",
        Variant::Content(Content::Uri(format!("WAVEY://{}", guid.to_uppercase()))),
    )
    .unwrap();
    let used = used_guids(&dom);
    assert!(used.contains(guid));

    let mesh = row(guid, Kind::Mesh, Status::Ok);
    let broken = row("11111111-2222-3333-4444-555555555555", Kind::Texture, Status::ImportFailed);
    let all = Filter::default();
    assert!(all.keeps(&mesh, None) && all.keeps(&broken, None));
    let meshes = Filter { kind: Some(Kind::Mesh), ..all };
    assert!(meshes.keeps(&mesh, None) && !meshes.keeps(&broken, None));
    let problems = Filter { problems: true, ..all };
    assert!(!problems.keeps(&mesh, None) && problems.keeps(&broken, None));
    let unused = Filter { unused: true, ..all };
    assert!(!unused.keeps(&mesh, Some(&used)) && unused.keeps(&broken, Some(&used)));
}

#[test]
fn a_converted_roblox_file_takes_its_rows_place_in_shared() {
    use super::actions::merged_shared;
    use super::{AssetRow, ProjectRow};
    use wavey_project::meta::{Include, Status};
    use wavey_project::Kind;
    let roblox = |id: u64| AssetRow {
        id,
        uri: format!("rbxassetid://{id}"),
        name: format!("Asset {id}"),
        kind: "Image".into(),
        users: Vec::new(),
        copy: None,
    };
    let copy = |path: &str, origin: &str| ProjectRow {
        guid: "6f1d7c2a-3b9e-4a52-8d07-1c4e9b3a5f10".into(),
        path: path.into(),
        kind: Kind::Texture,
        status: Status::Ok,
        message: None,
        facts: String::new(),
        details: String::new(),
        include: Include::Auto,
        expose_source: false,
        origin: Some(origin.into()),
    };
    // The place's row and the computer's of the same id are one row.
    let rows = merged_shared(
        &[roblox(1)],
        &[roblox(1), roblox(2)],
        &[copy("assets/one.png", "rbxassetid://1"), copy("assets/three.png", "rbxassetid://3")],
    );
    let uris: Vec<&str> = rows.iter().map(|r| r.uri.as_str()).collect();
    assert_eq!(uris, ["rbxassetid://1", "rbxassetid://2", "rbxassetid://3"]);
    assert_eq!(rows[0].copy.as_deref(), Some("assets/one.png"));
    assert_eq!(rows[1].copy, None);
    assert_eq!((rows[2].copy.as_deref(), rows[2].name.as_str()), (Some("assets/three.png"), "three.png"));
}
