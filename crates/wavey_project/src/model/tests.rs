use std::sync::atomic::AtomicBool;

use base64::Engine;
use wavey_dom::{Content as Uri, Variant};

use super::PREFAB;
use crate::meta::Status;
use crate::project::tests::new_project;
use crate::{Content, Kind, Project};

fn write(project: &Project, rel: &str, bytes: &[u8]) {
    let path = project.path(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn png() -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 10, 10, 255]))
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

fn reconcile(project: &Project) {
    let report = project.reconcile(&AtomicBool::new(false));
    assert!(report.errors.is_empty(), "{report:?}");
}

/// A prefab part: name, MeshId, TextureID, colour, size.
type Part = (String, String, Option<String>, Variant, [f32; 3]);

fn parts(project: &Project, guid: &str) -> Vec<Part> {
    let bytes = project.library().read(guid, Some(PREFAB)).unwrap();
    let dom = wavey_binary::deserialize(&bytes).unwrap();
    let model = dom.get(dom.root_refs()[0]).unwrap();
    assert_eq!(model.class(), "Model");
    let uri = |v: Option<&Variant>| match v {
        Some(Variant::Content(Uri::Uri(u))) => Some(u.clone()),
        Some(Variant::String(u)) => Some(u.clone()),
        _ => None,
    };
    model
        .children()
        .iter()
        .map(|&r| {
            let part = dom.get(r).unwrap();
            assert_eq!(part.class(), "MeshPart");
            let p = part.properties();
            let Some(Variant::Vector3(size)) = p.get("size") else {
                panic!("no size")
            };
            (
                part.name().to_string(),
                uri(p.get("MeshId")).unwrap(),
                uri(p.get("TextureID")),
                p.get("Color3uint8").cloned().unwrap(),
                [size.x, size.y, size.z],
            )
        })
        .collect()
}

fn mesh_of(project: &Project, uri: &str) -> wavey_mesh::Mesh {
    let rest = uri.strip_prefix("waveyasset://").unwrap();
    let (guid, key) = rest.split_once('/').unwrap();
    wavey_mesh::parse(&project.library().read(guid, Some(key)).unwrap()).unwrap()
}

const OBJ: &str = "mtllib crate.mtl
o Crate
v 0 0 0
v 2 0 0
v 2 4 0
v 0 4 0
vt 0 0
vt 1 0
vt 1 1
vt 0 1
usemtl Wood
f 1/1 2/2 3/3 4/4
o Lid
v 0 4 0
v 2 4 0
v 2 4 1
usemtl Red
f 5 6 7
";

const MTL: &str = "newmtl Wood
Kd 1 0.5 0
map_Kd wood.png
newmtl Red
Kd 1 0 0
d 0.25
";

#[test]
fn an_obj_becomes_meshes_a_texture_and_a_prefab() {
    let (_dir, project) = new_project();
    write(&project, "assets/crate/crate.obj", OBJ.as_bytes());
    write(&project, "assets/crate/crate.mtl", MTL.as_bytes());
    write(&project, "assets/crate/wood.png", &png());
    reconcile(&project);

    let meta = project.library().get("assets/crate/crate.obj").unwrap();
    assert_eq!(meta.status, Status::Ok, "{:?}", meta.messages);
    assert_eq!(meta.kind, Kind::Model);
    assert_eq!(meta.importer.id, "wavey.importer.model");
    assert_eq!(meta.info["meshes"], 2);
    assert_eq!(meta.info["triangles"], 3);
    let keys: Vec<&str> = meta.sub_assets.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["texture:wood", "mesh:Crate", "mesh:Lid", PREFAB]);
    // Sub-asset GUIDs are derived, so a reimport keeps them.
    assert_eq!(
        meta.sub_assets[0].guid,
        crate::sub_asset_guid(&meta.guid, "texture:wood")
    );

    let parts = parts(&project, &meta.guid);
    assert_eq!(parts.len(), 2);
    let (name, mesh, texture, color, size) = &parts[0];
    assert_eq!(name, "Crate");
    assert_eq!(mesh, &format!("waveyasset://{}/mesh:Crate", meta.guid));
    assert_eq!(
        texture.as_deref(),
        Some(&*format!("waveyasset://{}/texture:wood", meta.guid))
    );
    assert_eq!(
        color,
        &Variant::Color3uint8 {
            r: 255,
            g: 128,
            b: 0
        }
    );
    assert_eq!(size[..2], [2.0, 4.0]);
    // No texture: absent, or empty where the file format stores one for all.
    assert!(parts[1].2.as_deref().unwrap_or_default().is_empty());

    let crate_mesh = mesh_of(&project, mesh);
    assert_eq!(crate_mesh.triangle_count(), 2);
    // Centred on the part; v flipped to the engine's top-left origin.
    assert_eq!(crate_mesh.bounds.min, [-1.0, -2.0, 0.0]);
    assert_eq!(crate_mesh.vertices[0].uv, [0.0, 1.0]);
    assert_eq!(
        project
            .library()
            .read(&meta.guid, Some("texture:wood"))
            .unwrap(),
        png()
    );
}

#[test]
fn a_gltf_places_meshes_by_their_nodes() {
    let (_dir, project) = new_project();
    // One triangle, drawn twice: once moved by 10 on x, once mirrored.
    let floats: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect();
    let data = base64::engine::general_purpose::STANDARD.encode(&floats);
    let gltf = format!(
        r#"{{
  "asset": {{"version": "2.0"}},
  "scene": 0,
  "scenes": [{{"nodes": [0]}}],
  "nodes": [
    {{"name": "Root", "translation": [10, 0, 0], "children": [1], "mesh": 0}},
    {{"name": "Mirror", "scale": [-1, 1, 1], "mesh": 0}}
  ],
  "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0}}, "material": 0}}]}}],
  "materials": [{{"pbrMetallicRoughness": {{"baseColorFactor": [0, 0, 1, 0.5]}}, "alphaMode": "BLEND"}}],
  "accessors": [{{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
                  "min": [0, 0, 0], "max": [1, 1, 0]}}],
  "bufferViews": [{{"buffer": 0, "byteLength": 36}}],
  "buffers": [{{"byteLength": 36, "uri": "data:application/octet-stream;base64,{data}"}}]
}}"#
    );
    write(&project, "assets/tri.gltf", gltf.as_bytes());
    reconcile(&project);
    let meta = project.library().get("assets/tri.gltf").unwrap();
    assert_eq!(meta.status, Status::Ok, "{:?}", meta.messages);
    assert_eq!(meta.kind, Kind::Model);

    let bytes = project.library().read(&meta.guid, Some(PREFAB)).unwrap();
    let dom = wavey_binary::deserialize(&bytes).unwrap();
    let model = dom.get(dom.root_refs()[0]).unwrap();
    let centre = |name: &str| {
        let part = model
            .children()
            .iter()
            .map(|&r| dom.get(r).unwrap())
            .find(|p| p.name() == name)
            .unwrap();
        match part.properties().get("CFrame") {
            Some(Variant::CFrame(c)) => [c.position.x, c.position.y],
            _ => panic!(),
        }
    };
    assert_eq!(centre("Root"), [10.5, 0.5]);
    // The child inherits the parent's move, then mirrors in x.
    assert_eq!(centre("Mirror"), [9.5, 0.5]);
    let parts = parts(&project, &meta.guid);
    assert_eq!(parts[0].3, Variant::Color3uint8 { r: 0, g: 0, b: 255 });

    // Mirrored faces are turned back the right way round: the normal
    // still faces +z.
    let mirror = mesh_of(&project, &parts[1].1);
    let [a, b, c] = [0, 1, 2].map(|i| mirror.vertices[mirror.indices[i] as usize].position);
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    assert!(u[0] * v[1] - u[1] * v[0] > 0.0);
}

#[test]
fn a_broken_model_fails_and_keeps_no_payloads() {
    let (_dir, project) = new_project();
    write(&project, "assets/bad.glb", b"glTF\x02\0\0\0garbage");
    reconcile(&project);
    let meta = project.library().get("assets/bad.glb").unwrap();
    assert_eq!(meta.status, Status::ImportFailed);
    assert!(meta.sub_assets.is_empty());
    assert!(!meta.messages.is_empty());
}

#[test]
fn lost_payloads_are_made_again() {
    let (_dir, project) = new_project();
    write(&project, "assets/crate.obj", OBJ.as_bytes());
    reconcile(&project);
    let guid = project.library().get("assets/crate.obj").unwrap().guid;
    let artifacts = project.root().join(crate::STATE_DIR).join("artifacts");
    std::fs::remove_dir_all(&artifacts).unwrap();
    assert!(project.library().read(&guid, Some(PREFAB)).is_err());
    reconcile(&project);
    assert!(project.library().read(&guid, Some(PREFAB)).is_ok());
}
