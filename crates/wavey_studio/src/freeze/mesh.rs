//! A `MeshPart`'s turn baked into a new mesh. [`plan`] bakes the drawn
//! triangles into a one-mesh glTF; the shell uploads it as a `Model` (the
//! Assets API's only route for geometry not downloaded from Roblox, see
//! `wavey_web::create_asset`) and reads back the `MeshId` Roblox's importer
//! gave it; [`apply`] points the part at that mesh.
//!
//! The bake carries the part's `Size` too, not only its turn: a stretched
//! mesh that is then turned cannot be stretched back along the new axes, so
//! the new mesh holds the shape as drawn and its `InitialSize` is read off
//! the uploaded mesh itself, Blender's Apply › Rotation & Scale, Roblox
//! having no scale channel apart from `Size`.

use std::collections::BTreeMap;

use wavey_dom::{Content, Ref, Variant, WeakDom};
use wavey_reflection::ReflectionDatabase;

use super::{cframe_of, turned};

const MESH_PART: &str = "MeshPart";

/// A turned `MeshPart` with a mesh.
pub(super) fn freezable(dom: &WeakDom, database: &ReflectionDatabase, target: Ref) -> bool {
    let Some(instance) = dom.get(target) else {
        return false;
    };
    database.is_subclass_of(instance.class(), MESH_PART)
        && mesh_uri(instance.properties()).is_some()
        && cframe_of(database, instance, "CFrame").is_some_and(|frame| turned(&frame))
}

/// The URI of the mesh a `MeshPart` draws, empty strings counting as none.
pub(crate) fn mesh_uri(properties: &BTreeMap<String, Variant>) -> Option<&str> {
    ["MeshId", "MeshContent"].iter().find_map(|key| {
        let uri = match properties.get(*key)? {
            Variant::String(text) => text.as_str(),
            Variant::Content(Content::Uri(uri)) => uri.as_str(),
            _ => return None,
        };
        (!uri.is_empty()).then_some(uri)
    })
}

