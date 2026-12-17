use std::path::Path;

use wavey_dom::{Ref, WeakDom};

use super::{is_image, place_meshes, place_model};

fn imported(roots: &[(&str, &str)]) -> WeakDom {
    let mut dom = WeakDom::new();
    for &(class, name) in roots {
        let root = dom.new_instance(class, name, None);
        dom.new_instance("MeshPart", "Body", Some(root));
    }
    dom
}

fn names_under(dom: &WeakDom, parent: Ref) -> Vec<String> {
    dom.get(parent)
        .unwrap()
        .children()
        .iter()
        .map(|&c| dom.get(c).unwrap().name().to_string())
        .collect()
}

#[test]
fn a_single_model_lands_renamed_with_its_meshparts() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let root = place_model(
        &mut dom,
        &imported(&[("Model", "Model")]),
        "chair",
        workspace,
    )
    .unwrap();
    assert_eq!(dom.get(root).unwrap().name(), "chair");
    assert_eq!(dom.get(root).unwrap().class(), "Model");
    assert_eq!(names_under(&dom, root), ["Body"]);
    assert_eq!(dom.parent(root), Some(workspace));
}

#[test]
fn several_top_level_instances_are_held_in_a_model() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let source = imported(&[("MeshPart", "A"), ("MeshPart", "B")]);
    let root = place_model(&mut dom, &source, "pair", workspace).unwrap();
    assert_eq!(dom.get(root).unwrap().class(), "Model");
    assert_eq!(names_under(&dom, root), ["A", "B"]);
}

#[test]
fn an_empty_import_places_nothing() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    assert!(place_model(&mut dom, &WeakDom::new(), "x", workspace).is_none());
}

#[test]
fn files_are_told_apart_by_extension() {
    assert!(is_image(Path::new("a/Tex.PNG")));
    assert!(!is_image(Path::new("a.fbx")));
}

#[test]
fn meshes_land_alone_or_in_a_model() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let one = place_meshes(
        &mut dom,
        &imported(&[("Model", "Model")]),
        "chair",
        workspace,
    )
    .unwrap();
    assert_eq!(dom.get(one).unwrap().class(), "MeshPart");
    assert_eq!(dom.get(one).unwrap().name(), "chair");
    let two = place_meshes(
        &mut dom,
        &imported(&[("Model", "A"), ("Folder", "B")]),
        "set",
        workspace,
    )
    .unwrap();
    assert_eq!(dom.get(two).unwrap().class(), "Model");
    assert_eq!(dom.get(two).unwrap().children().len(), 2);
    assert!(place_meshes(&mut dom, &WeakDom::new(), "none", workspace).is_none());
}

/// In a Wavey project a model file is imported locally: its meshes become
/// `waveyasset://` assets, and importing the same file again reuses them.
#[test]
fn a_model_imports_into_the_scenes_project() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Game");
    wavey_project::Project::create(&root, "Game", b"<wavey!>").unwrap();
    let scene = root.join("scenes/Main.wavey");
    let obj = dir.path().join("Ramp.obj");
    std::fs::write(
        &obj,
        "o Ramp\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 2 3\nf 1 3 4\nf 1 4 2\nf 2 4 3\n",
    )
    .unwrap();
    let mesh_ids = |dom: &WeakDom| -> Vec<String> {
        let mut ids = Vec::new();
        let mut pending = dom.root_refs().to_vec();
        while let Some(next) = pending.pop() {
            let instance = dom.get(next).unwrap();
            pending.extend(instance.children());
            match instance.properties().get("MeshId") {
                Some(wavey_dom::Variant::Content(wavey_dom::Content::Uri(uri)))
                | Some(wavey_dom::Variant::String(uri)) => ids.push(uri.clone()),
                _ => {}
            }
        }
        ids.sort();
        ids
    };
    let first = super::upload_model(&scene, &obj, "Ramp", None).unwrap().dom;
    let ids = mesh_ids(&first);
    assert!(!ids.is_empty(), "the prefab holds MeshParts");
    assert!(ids.iter().all(|id| id.starts_with("waveyasset://")), "{ids:?}");
    assert!(root.join("assets/Ramp.obj").is_file());
    let again = super::upload_model(&scene, &obj, "Ramp", None).unwrap().dom;
    assert_eq!(mesh_ids(&again), ids, "the second import reuses the first");
    // Outside a project there is nowhere to keep it.
    let loose = dir.path().join("Loose.wavey");
    assert!(super::upload_model(&loose, &obj, "Ramp", None).is_err());
}
