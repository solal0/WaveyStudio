//! wavey: small pictures of assets, for the Asset Manager's rows and the
//! content picker under TextureId/MeshId/Image fields. Each is made once,
//! off the UI thread, only when a row asking for it is on screen: a
//! texture or a mesh as itself (a mesh shaded from above), a project model
//! as its meshes. Project files go through `wavey_project::thumbs`, which
//! caches them on disk; a Roblox id is read from the asset cache, never
//! downloaded for a preview.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::*;

use super::Shell;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PreviewKey {
    /// A project file, project-relative.
    File(String),
    /// A Roblox asset id the place uses.
    Id(u64),
}

#[derive(Clone)]
pub(crate) enum Picture {
    File(PathBuf),
    Image(Arc<RenderImage>),
}

impl Picture {
    pub(crate) fn element(&self, size: f32) -> AnyElement {
        match self {
            Picture::File(path) => img(path.clone()).max_w(px(size)).max_h(px(size)),
            Picture::Image(image) => img(image.clone()).max_w(px(size)).max_h(px(size)),
        }
        .into_any_element()
    }
}

/// Previews made so far (`None`: there is no picture to make), and those
/// on their way.
#[derive(Default)]
pub(crate) struct Previews {
    made: HashMap<PreviewKey, Option<Picture>>,
    asked: HashSet<PreviewKey>,
}

impl Previews {
    pub(crate) fn get(&self, key: &PreviewKey) -> Option<&Picture> {
        self.made.get(key).and_then(Option::as_ref)
    }

    /// Forgets the project's previews (their files changed); ids stay.
    pub(crate) fn forget_files(&mut self) {
        self.made.retain(|key, _| matches!(key, PreviewKey::Id(_)));
    }
}

/// A Roblox id's picture from the asset cache: an image shrunk, or a mesh
/// drawn. Blocking.
fn picture_of_id(id: u64) -> Option<Picture> {
    let bytes = wavey_assets::AssetCache::new(None).ok()?.get_id(id)?;
    let kind = wavey_assets::sniff(&bytes);
    let picture = match kind {
        wavey_assets::AssetKind::RobloxMesh { .. } => {
            let mesh = wavey_mesh::parse(&bytes).ok()?;
            wavey_project::thumbs::mesh_picture(&[mesh], wavey_project::thumbs::SIZE)?
        }
        _ => {
            let image = wavey_assets::decode_image(&wavey_assets::Asset { kind, bytes }).ok()?;
            let size = wavey_project::thumbs::SIZE;
            image::imageops::thumbnail(&image, size, size)
        }
    };
    let (width, height) = picture.dimensions();
    crate::render_image::to_render_image(picture.into_raw(), width, height).map(Picture::Image)
}

impl Shell {
    /// Starts making the previews of `keys` not made or asked for yet.
    pub(crate) fn want_previews(&mut self, keys: Vec<PreviewKey>, cx: &mut Context<Self>) {
        let previews = &mut self.asset_previews;
        let keys: Vec<_> = keys
            .into_iter()
            .filter(|key| !previews.made.contains_key(key) && previews.asked.insert(key.clone()))
            .collect();
        if keys.is_empty() {
            return;
        }
        let place = self.path.clone();
        cx.spawn(async move |this, cx| {
            let made = cx
                .background_spawn(async move {
                    let open = keys
                        .iter()
                        .any(|key| matches!(key, PreviewKey::File(_)))
                        .then(|| crate::wavey::project::of_place(&place))
                        .flatten();
                    keys.into_iter()
                        .map(|key| {
                            let picture = match &key {
                                PreviewKey::File(rel) => open.as_ref().and_then(|open| {
                                    wavey_project::thumbs::thumbnail(open.project(), rel)
                                        .map(Picture::File)
                                }),
                                PreviewKey::Id(id) => picture_of_id(*id),
                            };
                            (key, picture)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                for (key, picture) in made {
                    shell.asset_previews.asked.remove(&key);
                    shell.asset_previews.made.insert(key, picture);
                }
                cx.notify();
            });
        })
        .detach();
    }
}
