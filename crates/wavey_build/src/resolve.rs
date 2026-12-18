//! Stages 2 and 3 (spec §10.4): which scenes and assets the build takes,
//! what each scene's scripts look like to the compiler, and the Roblox
//! content the game will ask for.

use std::collections::{BTreeMap, BTreeSet};

use wavey_assets::AssetRef;
use wavey_dom::{Ref, Variant, WeakDom};
use wavey_project::meta::{AssetMeta, Include, Status};
use wavey_project::Project;

use crate::diagnostic::Diagnostic;
use crate::profile::{glob, Profile};

pub struct SceneIn {
    /// Project-relative.
    pub path: String,
    pub name: String,
    pub bytes: Vec<u8>,
    pub dom: WeakDom,
}

pub struct Included {
    pub path: String,
    pub meta: AssetMeta,
    /// Why it is in: `referenced`, `path`, `always`, `include`, `all`.
    pub why: &'static str,
}

pub struct Plan {
    pub scenes: Vec<SceneIn>,
    /// By GUID.
    pub assets: BTreeMap<String, Included>,
    /// Assets left out, with why (`unused`, `never`, `exclude`).
    pub excluded: Vec<(String, &'static str)>,
    /// Roblox content the game will ask for (D-24).
    pub roblox: BTreeSet<AssetRef>,
}

/// The scenes the build ships: the profile's project's `scenes`, the entry
/// scene first and always.
pub fn scene_paths(project: &Project) -> Vec<String> {
    let manifest = project.manifest();
    let mut paths = vec![manifest.entry_scene.clone()];
    for scene in &manifest.scenes {
        if !paths.contains(scene) {
            paths.push(scene.clone());
        }
    }
    paths
}

pub fn resolve(project: &Project, profile: &Profile, diags: &mut Vec<Diagnostic>) -> Plan {
    let mut scenes = Vec::new();
    for path in scene_paths(project) {
        let read = std::fs::read(project.path(&path))
            .map_err(|err| err.to_string())
            .and_then(|bytes| Ok((wavey_sim::load::parse_place(&bytes)?, bytes)));
        match read {
            Ok((dom, bytes)) => scenes.push(SceneIn {
                name: path
                    .rsplit('/')
                    .next()
                    .and_then(|file| file.split('.').next())
                    .unwrap_or("Scene")
                    .to_owned(),
                path,
                bytes,
                dom,
            }),
            Err(err) => diags.push(Diagnostic::error(
                "bad-scene",
                &path,
                format!("cannot read it: {err}"),
            )),
        }
    }
    let mut refs = BTreeSet::new();
    let mut texts = Vec::new();
    for scene in &scenes {
        refs.extend(wavey_assets::refs::in_dom(&scene.dom));
        collect_text(&scene.dom, &mut texts);
        check_scripts(scene, diags);
    }
    let referenced: BTreeSet<&str> = refs
        .iter()
        .filter_map(|r| match r {
            AssetRef::Wavey { guid, .. } => Some(guid.as_str()),
            _ => None,
        })
        .collect();
    let scene_set: BTreeSet<&str> = scenes.iter().map(|s| s.path.as_str()).collect();
    let records = project.library().records();
    let known: BTreeSet<&str> = records.iter().map(|(_, m)| m.guid.as_str()).collect();
    for guid in referenced.iter().filter(|g| !known.contains(*g)) {
        diags.push(Diagnostic::error(
            "missing-asset",
            "",
            format!("wavey://{guid} is used but no asset in the project has that GUID"),
        ));
    }
    let mut assets = BTreeMap::new();
    let mut excluded = Vec::new();
    for (path, meta) in records {
        if scene_set.contains(path.as_str()) {
            continue;
        }
        let why = if referenced.contains(meta.guid.as_str()) {
            Some("referenced")
        } else if texts.iter().any(|text| text.contains(path.as_str())) {
            Some("path")
        } else if meta.include == Include::Always {
            Some("always")
        } else if profile.include.iter().any(|g| glob(g, &path)) {
            Some("include")
        } else if profile.include_unreferenced {
            Some("all")
        } else {
            None
        };
        let left_out = if meta.include == Include::Never {
            Some("never")
        } else if profile.exclude.iter().any(|g| glob(g, &path)) {
            Some("exclude")
        } else {
            None
        };
        match (why, left_out) {
            (Some(why), None) => {
                check_status(&path, &meta, diags);
                assets.insert(meta.guid.clone(), Included { path, meta, why });
            }
            (why, Some(reason)) => {
                if matches!(why, Some("referenced" | "path")) {
                    diags.push(Diagnostic::warning(
                        "excluded-but-used",
                        &path,
                        format!("the game uses it, but it is left out ({reason})"),
                    ));
                }
                excluded.push((path, reason));
            }
            (None, None) => excluded.push((path, "unused")),
        }
    }
    let roblox = if profile.carry_roblox && !project.manifest().hides_roblox_assets() {
        roblox_seeds(scenes.iter().map(|s| &s.dom), &refs)
    } else {
        BTreeSet::new()
    };
    Plan {
        scenes,
        assets,
        excluded,
        roblox,
    }
}

fn check_status(path: &str, meta: &AssetMeta, diags: &mut Vec<Diagnostic>) {
    match meta.status {
        Status::Ok => {}
        Status::Missing => diags.push(Diagnostic::error(
            "missing-asset",
            path,
            "the file is gone from the project folder",
        )),
        Status::ImportFailed => diags.push(Diagnostic::warning(
            "import-failed",
            path,
            format!(
                "ships as raw data: {}",
                meta.messages
                    .first()
                    .map_or("the import failed", String::as_str)
            ),
        )),
        Status::Stale | Status::PendingImport => diags.push(Diagnostic::warning(
            "stale-asset",
            path,
            "its import is not up to date; it ships as last imported",
        )),
    }
}

/// Every string a scene holds (script sources, string values), for path
/// aliases such as `Wavey.Data:ReadStringAsync("data/levels.csv")`.
fn collect_text(dom: &WeakDom, into: &mut Vec<String>) {
    for r in dom.all_refs() {
        let Some(instance) = dom.get(r) else { continue };
        for value in instance.properties().values() {
            if let Variant::String(text) = value {
                if !text.is_empty() {
                    into.push(text.clone());
                }
            }
        }
    }
}

const SCRIPT_CLASSES: [&str; 3] = ["Script", "LocalScript", "ModuleScript"];

/// `script-error` (spec §10.4): every script that ships must compile.
fn check_scripts(scene: &SceneIn, diags: &mut Vec<Diagnostic>) {
    for r in scene.dom.all_refs() {
        let Some(instance) = scene.dom.get(r) else {
            continue;
        };
        if !SCRIPT_CLASSES.contains(&instance.class()) {
            continue;
        }
        let Some(Variant::String(source)) = instance.properties().get("Source") else {
            continue;
        };
        let name = full_name(&scene.dom, r);
        if let Err(err) = wavey_lua::compile_check(source, &name) {
            diags.push(Diagnostic::error(
                "script-error",
                format!("{} › {name}", scene.path),
                err.lines().next().unwrap_or("does not compile").to_owned(),
            ));
        }
    }
}

/// `Workspace.Model.Script`: names from the service down.
pub fn full_name(dom: &WeakDom, r: Ref) -> String {
    let mut names = Vec::new();
    let mut at = Some(r);
    while let Some(here) = at {
        match dom.get(here) {
            Some(instance) if instance.class() != "DataModel" => {
                names.push(instance.name().to_owned())
            }
            _ => {}
        }
        at = dom.parent(here);
    }
    names.reverse();
    names.join(".")
}

/// The default sky's six faces, sun and moon: what a scene without a
/// `Sky` draws.
const SKY: [&str; 8] = [
    "sky/sky512_bk.tex",
    "sky/sky512_dn.tex",
    "sky/sky512_ft.tex",
    "sky/sky512_lf.tex",
    "sky/sky512_rt.tex",
    "sky/sky512_up.tex",
    "sky/sun.jpg",
    "sky/moon.jpg",
];

/// What the game will ask Roblox's content for: what its scenes name, what
/// every Play needs (animations, character sounds, the R15 noob), the
/// texture packs of the materials its parts use, and the default sky.
pub(crate) fn roblox_seeds<'a>(
    scenes: impl Iterator<Item = &'a WeakDom>,
    refs: &BTreeSet<AssetRef>,
) -> BTreeSet<AssetRef> {
    let mut seeds: BTreeSet<AssetRef> = refs
        .iter()
        .filter(|r| matches!(r, AssetRef::Id(_) | AssetRef::Native(_)))
        .cloned()
        .collect();
    seeds.extend(wavey_sim::offline_pack::engine_seeds());
    if let Some(noob) = wavey_sim::character::noob_r15() {
        seeds.extend(wavey_assets::refs::in_dom(&noob));
    }
    seeds.extend(SKY.iter().map(|p| AssetRef::Native((*p).to_owned())));
    let database = wavey_reflection::ReflectionDatabase::shared();
    for dom in scenes {
        let set = material_set(dom);
        let mut names = BTreeSet::from(["Plastic".to_owned()]);
        for r in dom.all_refs() {
            let Some(instance) = dom.get(r) else {
                continue;
            };
            if let Some(&Variant::Enum(value)) = instance.properties().get("Material") {
                if let Some(name) = database.enum_name("Material", value) {
                    names.insert(name.to_owned());
                }
            }
        }
        for name in names {
            let Some(material) = wavey_materials::material(&name, set) else {
                continue;
            };
            seeds.extend(
                wavey_materials::MapKind::ALL
                    .iter()
                    .filter_map(|&kind| material.map(kind))
                    .map(AssetRef::Id),
            );
        }
    }
    seeds
}

fn material_set(dom: &WeakDom) -> wavey_materials::Set {
    let legacy = dom.all_refs().filter_map(|r| dom.get(r)).any(|i| {
        i.class() == "MaterialService"
            && i.properties().get("Use2022MaterialsXml") == Some(&Variant::Bool(false))
    });
    if legacy {
        wavey_materials::Set::Legacy
    } else {
        wavey_materials::Set::Current
    }
}
