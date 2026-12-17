//! wavey: an Asset Manager row dragged onto an instance, an Explorer row or
//! a part in the viewport, goes into that instance's property that takes
//! it: an image into `TextureID`/`Texture`/`Image`, a mesh into `MeshId`, a
//! sound into `SoundId`, an animation into `AnimationId`, a video into
//! `Video`. One undo step, through the Properties panel's own commit.

use gpui_kit::*;
use wavey_dom::{Ref, WeakDom};
use wavey_reflection::ReflectionDatabase;
use wavey_viewer::pick::{self, Ray};

use super::Shell;
pub(crate) use crate::workspace_view::DraggedAsset;

/// The properties an asset of `kind` (`asset_manager::kind_of`'s names) can
/// go in, the most usual first.
fn properties_for(kind: &str) -> &'static [&'static str] {
    match kind {
        "Image" => &["TextureID", "TextureId", "Texture", "Image", "ColorMap"],
        "Mesh" => &["MeshId"],
        "Audio" => &["SoundId"],
        "Animation" => &["AnimationId"],
        "Video" => &["Video"],
        _ => &[],
    }
}

/// `kind_of`'s name for a project file's kind; empty for one no property
/// takes.
pub(super) fn kind_name(kind: wavey_project::Kind) -> &'static str {
    use wavey_project::Kind;
    match kind {
        Kind::Texture => "Image",
        Kind::Mesh => "Mesh",
        Kind::Audio => "Audio",
        Kind::Animation => "Animation",
        Kind::Video => "Video",
        _ => "",
    }
}

/// The property of `target` an asset of `kind` would be written to.
pub(super) fn property_for(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    target: Ref,
    kind: &str,
) -> Option<&'static str> {
    let class = dom.get(target)?.class();
    properties_for(kind).iter().copied().find(|name| {
        database
            .resolve_property(class, name)
            .is_some_and(|property| !property.is_read_only())
    })
}

impl Shell {
    pub(super) fn accepts_asset(&self, asset: &DraggedAsset, target: Ref) -> bool {
        property_for(&self.dom, &self.database, target, &asset.kind).is_some()
    }

    /// Selects `target` and writes the asset into its property, as the
    /// panel would; nothing when no property of it takes the asset.
    pub(super) fn drop_asset(&mut self, asset: &DraggedAsset, target: Ref, cx: &mut Context<Self>) {
        let Some(property) = property_for(&self.dom, &self.database, target, &asset.kind) else {
            return;
        };
        self.select(target, cx);
        self.commit_row(property, &asset.uri, cx);
    }

    /// A drop on the viewport: the nearest part along `ray`, or the nearest
    /// one whose ancestors hold something that takes it (a `SpecialMesh`'s
    /// part, a `Decal`'s), gets the asset.
    pub(super) fn drop_asset_in_viewport(&mut self, asset: &DraggedAsset, ray: Ray, cx: &mut Context<Self>) {
        let meshes = self.viewport.read(cx).meshes().clone();
        let posed = self.pose_in();
        let hits = pick::parts_along(&self.dom, &self.database, &meshes, ray);
        self.pose_out(posed);
        let target = hits.iter().find_map(|&hit| {
            if self.accepts_asset(asset, hit) {
                return Some(hit);
            }
            // A mesh or decal inside the part: its first child that takes it.
            self.dom.get(hit)?.children().iter().copied().find(|&child| self.accepts_asset(asset, child))
        });
        if let Some(target) = target {
            self.drop_asset(asset, target, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{property_for, WeakDom};

    #[test]
    fn each_kind_lands_in_the_property_its_class_has() {
        let database = wavey_reflection::ReflectionDatabase::embedded();
        let mut dom = WeakDom::new();
        let part = dom.new_instance("MeshPart", "MeshPart", None);
        let decal = dom.new_instance("Decal", "Decal", Some(part));
        let label = dom.new_instance("ImageLabel", "ImageLabel", None);
        let sound = dom.new_instance("Sound", "Sound", None);
        assert_eq!(property_for(&dom, &database, part, "Image"), Some("TextureID"));
        assert_eq!(property_for(&dom, &database, part, "Mesh"), Some("MeshId"));
        assert_eq!(property_for(&dom, &database, decal, "Image"), Some("Texture"));
        assert_eq!(property_for(&dom, &database, label, "Image"), Some("Image"));
        assert_eq!(property_for(&dom, &database, sound, "Audio"), Some("SoundId"));
        assert_eq!(property_for(&dom, &database, sound, "Image"), None);
        assert_eq!(property_for(&dom, &database, decal, ""), None);
    }
}
