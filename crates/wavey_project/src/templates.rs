//! Project templates (spec §5.8): what New Project adds to a fresh scene.
//! Every template is Wavey-authored, made of plain parts and scripts, and
//! needs nothing from the network. The caller builds the base scene (its
//! services, baseplate and lighting); a template adds its parts, its
//! scripts and any data files.

use std::path::Path;

use wavey_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};

use crate::{Error, Project};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    Baseplate,
    Sandbox,
    Obby,
    Hud,
    SaveLoad,
    RawData,
}

/// `Enum.Material` values.
const PLASTIC: u32 = 256;
const SMOOTH: u32 = 272;
const NEON: u32 = 288;
const WOOD: u32 = 512;

impl Template {
    pub const ALL: [Template; 6] = [
        Template::Baseplate,
        Template::Sandbox,
        Template::Obby,
        Template::Hud,
        Template::SaveLoad,
        Template::RawData,
    ];

    /// The name `wavey new --template` takes.
    pub fn id(self) -> &'static str {
        match self {
            Template::Baseplate => "baseplate",
            Template::Sandbox => "sandbox",
            Template::Obby => "obby",
            Template::Hud => "ui",
            Template::SaveLoad => "save-load",
            Template::RawData => "raw-data",
        }
    }

    pub fn from_id(id: &str) -> Option<Template> {
        Template::ALL.into_iter().find(|t| t.id() == id)
    }

    /// Adds the template to `scene` and returns its data files, relative to
    /// the project root.
    pub fn apply(self, scene: &mut WeakDom) -> Vec<(&'static str, Vec<u8>)> {
        let workspace = service(scene, "Workspace");
        let server = service(scene, "ServerScriptService");
        match self {
            Template::Baseplate => Vec::new(),
            Template::Sandbox => {
                sandbox(scene, workspace);
                let player = service(scene, "StarterPlayer");
                let scripts = child(scene, player, "StarterPlayerScripts");
                script(
                    scene,
                    scripts,
                    "LocalScript",
                    "Sprint",
                    include_str!("templates/sprint.client.luau"),
                );
                Vec::new()
            }
            Template::Obby => {
                obby(scene, workspace);
                script(
                    scene,
                    server,
                    "Script",
                    "Course",
                    include_str!("templates/obby.server.luau"),
                );
                Vec::new()
            }
            Template::Hud => {
                script(
                    scene,
                    server,
                    "Script",
                    "Coins",
                    include_str!("templates/coins.server.luau"),
                );
                let player = service(scene, "StarterPlayer");
                let scripts = child(scene, player, "StarterPlayerScripts");
                script(
                    scene,
                    scripts,
                    "LocalScript",
                    "Hud",
                    include_str!("templates/hud.client.luau"),
                );
                Vec::new()
            }
            Template::SaveLoad => {
                script(
                    scene,
                    server,
                    "Script",
                    "Progress",
                    include_str!("templates/save_load.server.luau"),
                );
                Vec::new()
            }
            Template::RawData => {
                script(
                    scene,
                    server,
                    "Script",
                    "BuildFromData",
                    include_str!("templates/raw_data.server.luau"),
                );
                vec![
                    ("data/levels.csv", LEVELS.as_bytes().to_vec()),
                    ("data/heights.bin", heights()),
                ]
            }
        }
    }
}

/// Makes a project at `dir` from `template` over `scene`.
pub fn create(
    dir: &Path,
    name: &str,
    template: Template,
    mut scene: WeakDom,
) -> Result<Project, Error> {
    let files = template.apply(&mut scene);
    let bytes = crate::encode_scene(&scene).map_err(|e| Error::Io {
        path: dir.into(),
        source: std::io::Error::other(e),
    })?;
    let project = Project::create(dir, name, &bytes)?;
    if files.is_empty() {
        return Ok(project);
    }
    for (rel, bytes) in files {
        crate::disk::write_atomic(&project.path(rel), &bytes)?;
    }
    project.reconcile(&std::sync::atomic::AtomicBool::new(false));
    Ok(project)
}

/// A plain starting scene for tools without Studio's measured Baseplate
/// (the CLI): the usual services, a grey baseplate and a spawn.
pub fn plain_scene() -> WeakDom {
    let mut dom = WeakDom::new();
    for class in [
        "Workspace",
        "Players",
        "Lighting",
        "ReplicatedFirst",
        "ReplicatedStorage",
        "ServerScriptService",
        "ServerStorage",
        "StarterGui",
        "StarterPack",
        "SoundService",
    ] {
        dom.new_instance(class, class, None);
    }
    let player = dom.new_instance("StarterPlayer", "StarterPlayer", None);
    dom.new_instance("StarterPlayerScripts", "StarterPlayerScripts", Some(player));
    dom.new_instance(
        "StarterCharacterScripts",
        "StarterCharacterScripts",
        Some(player),
    );
    let workspace = service(&mut dom, "Workspace");
    Block::new(
        "Baseplate",
        [0.0, -8.0, 0.0],
        [512.0, 16.0, 512.0],
        [99, 95, 98],
    )
    .place(&mut dom, workspace);
    let mut spawn = Block::new(
        "SpawnLocation",
        [0.0, 0.5, 0.0],
        [12.0, 1.0, 12.0],
        [163, 162, 165],
    );
    spawn.class = "SpawnLocation";
    spawn.place(&mut dom, workspace);
    dom
}

const LEVELS: &str = "name,x,y,z,width,depth,color
Start,0,1,-20,10,10,#3c8dff
Hop,0,3,-34,6,6,#4fc36b
Skip,8,5,-44,6,6,#f2c230
Jump,0,7,-54,6,6,#f2683c
Top,0,9,-66,12,12,#b05cf2
";

/// 16×16 heights: a smooth hill, 0–255.
fn heights() -> Vec<u8> {
    (0..256)
        .map(|i| {
            let (x, z) = ((i % 16) as f32 - 7.5, (i / 16) as f32 - 7.5);
            let d = (x * x + z * z).sqrt() / 10.6;
            ((1.0 - d).max(0.0) * 255.0) as u8
        })
        .collect()
}

fn service(dom: &mut WeakDom, class: &str) -> Ref {
    let found = dom
        .root_refs()
        .iter()
        .copied()
        .find(|&r| dom.get(r).is_some_and(|i| i.class() == class));
    found.unwrap_or_else(|| dom.new_instance(class, class, None))
}

fn child(dom: &mut WeakDom, parent: Ref, class: &str) -> Ref {
    let found = dom.get(parent).and_then(|p| {
        p.children()
            .iter()
            .copied()
            .find(|&r| dom.get(r).is_some_and(|i| i.class() == class))
    });
    found.unwrap_or_else(|| dom.new_instance(class, class, Some(parent)))
}

fn script(dom: &mut WeakDom, parent: Ref, class: &str, name: &str, source: &str) {
    let script = dom.new_instance(class, name, Some(parent));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
}

struct Block {
    class: &'static str,
    name: &'static str,
    at: [f32; 3],
    size: [f32; 3],
    color: [u8; 3],
    material: u32,
    anchored: bool,
}

impl Block {
    fn new(name: &'static str, at: [f32; 3], size: [f32; 3], color: [u8; 3]) -> Block {
        Block {
            class: "Part",
            name,
            at,
            size,
            color,
            material: PLASTIC,
            anchored: true,
        }
    }

    fn place(&self, dom: &mut WeakDom, parent: Ref) -> Ref {
        let part = dom.new_instance(self.class, self.name, Some(parent));
        let vector = |v: [f32; 3]| Vector3Data {
            x: v[0],
            y: v[1],
            z: v[2],
        };
        let mut set = |name: &str, value: Variant| {
            let _ = dom.set_property(part, name, value);
        };
        set("Anchored", Variant::Bool(self.anchored));
        set("size", Variant::Vector3(vector(self.size)));
        set(
            "CFrame",
            Variant::CFrame(CFrameData {
                position: vector(self.at),
                rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            }),
        );
        let [r, g, b] = self.color;
        set("Color3uint8", Variant::Color3uint8 { r, g, b });
        set("Material", Variant::Enum(self.material));
        for face in ["Top", "Bottom", "Left", "Right", "Front", "Back"] {
            set(&format!("{face}Surface"), Variant::Enum(0));
        }
        part
    }
}

/// Steps over lava, a checkpoint halfway, and a flag at the end.
fn obby(dom: &mut WeakDom, workspace: Ref) {
    let course = dom.new_instance("Model", "Course", Some(workspace));
    let colors = [
        [80, 160, 255],
        [90, 200, 120],
        [245, 200, 60],
        [240, 110, 70],
    ];
    for i in 0..10 {
        let at = [
            if i % 2 == 0 { 0.0 } else { 4.0 },
            2.0 + i as f32 * 1.5,
            -16.0 - i as f32 * 10.0,
        ];
        let name = if i == 5 { "Checkpoint" } else { "Step" };
        let mut block = Block::new(name, at, [6.0, 1.0, 6.0], colors[i % colors.len()]);
        if i == 5 {
            block.color = [255, 255, 255];
            block.material = NEON;
        }
        block.place(dom, course);
    }
    let mut lava = Block::new("Lava", [2.0, 0.6, -60.0], [24.0, 1.0, 100.0], [255, 85, 0]);
    lava.material = NEON;
    lava.place(dom, course);
    let mut finish = Block::new(
        "Finish",
        [0.0, 17.5, -122.0],
        [10.0, 1.0, 10.0],
        [255, 215, 0],
    );
    finish.material = NEON;
    finish.place(dom, course);
}

/// Ramps, crates to push and a tower to climb.
fn sandbox(dom: &mut WeakDom, workspace: Ref) {
    let playground = dom.new_instance("Model", "Playground", Some(workspace));
    for x in [-30.0f32, 30.0] {
        let mut ramp = Block::new("Ramp", [x, 3.0, -30.0], [12.0, 6.0, 20.0], [160, 165, 175]);
        ramp.class = "WedgePart";
        ramp.material = SMOOTH;
        ramp.place(dom, playground);
    }
    for i in 0..6 {
        let mut crate_ = Block::new(
            "Crate",
            [-10.0 + i as f32 * 4.5, 2.0, 20.0],
            [4.0, 4.0, 4.0],
            [150, 105, 60],
        );
        crate_.material = WOOD;
        crate_.anchored = false;
        crate_.place(dom, playground);
    }
    for level in 0..5 {
        let side = 12.0 - level as f32 * 2.0;
        Block::new(
            "Tower",
            [0.0, 1.0 + level as f32 * 2.0, -60.0],
            [side, 2.0, side],
            [120 + level as u8 * 20, 120, 200],
        )
        .place(dom, playground);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_has_an_id_and_its_files() {
        for template in Template::ALL {
            assert_eq!(Template::from_id(template.id()), Some(template));
            let mut dom = WeakDom::new();
            let files = template.apply(&mut dom);
            assert_eq!(
                files.is_empty(),
                template != Template::RawData,
                "{template:?}"
            );
        }
        assert_eq!(heights().len(), 256);
        assert_eq!(heights()[8 * 16 + 8], 237);
    }

    #[test]
    fn a_raw_data_project_imports_its_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut scene = WeakDom::new();
        scene.new_instance("Workspace", "Workspace", None);
        let project = create(&dir.path().join("Game"), "Game", Template::RawData, scene).unwrap();
        let csv = project.library().get("data/levels.csv").unwrap();
        assert_eq!(csv.kind, crate::Kind::Text);
        assert!(project.library().get("data/heights.bin").is_some());
    }
}
