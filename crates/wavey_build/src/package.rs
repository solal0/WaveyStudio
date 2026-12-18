//! Stage 5 (spec §10.4): the plan written as `game.wavepack`.

use std::path::Path;

use wavey_pack::{Asset, Game, Manifest, PackWriter, SubAsset};
use wavey_project::Project;

use crate::resolve::Plan;
use crate::roblox::Kept;

const NOTICE: &str = "\
This game was made with Wavey (MIT), which is built on rbx-native by chteau
(MIT). The licences of the software in the program are in licenses/ beside
it. The game's own content belongs to its creator.
";

const ROBLOX_NOTICE: &str = "\
This pack carries files downloaded from Roblox's content service (default
textures, material packs, animations, sounds) so the game plays offline.
They remain Roblox's, under Roblox's terms; Wavey is not affiliated with
Roblox.
";

/// The game's identity as the pack states it.
pub fn game(project: &Project) -> Game {
    let manifest = project.manifest();
    Game {
        game_id: manifest.game_id.clone(),
        title: title(project),
        version: manifest.version.clone(),
        hide_roblox_ui: manifest.hides_roblox_ui(),
    }
}

/// The game's title: its identity's, else the project's name.
pub fn title(project: &Project) -> String {
    let manifest = project.manifest();
    if manifest.identity.title.trim().is_empty() {
        manifest.name.clone()
    } else {
        manifest.identity.title.clone()
    }
}

pub fn write(project: &Project, plan: &Plan, kept: &Kept, out: &Path) -> Result<Manifest, String> {
    let entry = &project.manifest().entry_scene;
    let mut pack = PackWriter::new(game(project), entry);
    for scene in &plan.scenes {
        pack.add_scene(&scene.name, &scene.path, scene.bytes.clone());
    }
    let content = project.content();
    for (guid, included) in &plan.assets {
        let read = |key: Option<&str>| {
            content
                .read(guid, key)
                .map_err(|err| format!("{}: cannot read it: {err}", included.path))
        };
        let bytes = read(None)?;
        let size = bytes.len() as u64;
        let payload = pack.add_payload(bytes);
        let mut sub_assets = Vec::new();
        for sub in &included.meta.sub_assets {
            let bytes = read(Some(&sub.key))?;
            sub_assets.push(SubAsset {
                key: sub.key.clone(),
                size: bytes.len() as u64,
                payload: pack.add_payload(bytes),
            });
        }
        pack.add_asset(Asset {
            guid: guid.clone(),
            path: included.path.clone(),
            kind: included.meta.kind.name().to_owned(),
            payload,
            size,
            readable: included.meta.readable(),
            sub_assets,
        });
    }
    for (id, bytes) in &kept.ids {
        pack.add_roblox_id(*id, bytes.clone());
    }
    for (path, bytes) in &kept.native {
        pack.add_roblox_native(path, bytes.clone());
    }
    let notice = |name: &str, text: &str, pack: &mut PackWriter| {
        pack.add_notice(name, text.as_bytes().to_vec())
            .map_err(|err| err.to_string())
    };
    notice("NOTICE.txt", NOTICE, &mut pack)?;
    if !kept.ids.is_empty() || !kept.native.is_empty() {
        notice("ROBLOX-CONTENT.txt", ROBLOX_NOTICE, &mut pack)?;
    }
    let file = std::fs::File::create(out).map_err(|err| format!("{}: {err}", out.display()))?;
    pack.write(std::io::BufWriter::new(file))
        .map_err(|err| err.to_string())
}
