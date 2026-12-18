//! wavey: what the Asset Manager's rows do beyond selecting: a double-click
//! inserts, Edit, Reset to original, Copy id, Move to, and the Shared tab.

use std::io::Read as _;

use gpui_kit::*;
use wavey_assets::{AssetCache, AssetKind, AssetRef};
use wavey_dom::{Ref, WeakDom};
use wavey_reflection::ReflectionDatabase;

use super::{AssetRow, Load};
use crate::explorer;
use crate::shell::Shell;

/// The kind a Shared row shows, from its file's first bytes.
fn kind_of_file(kind: &AssetKind) -> &'static str {
    match kind {
        AssetKind::Png | AssetKind::Jpeg | AssetKind::Webp | AssetKind::Bmp | AssetKind::Tga | AssetKind::Dds => {
            "Image"
        }
        AssetKind::RobloxMesh { .. } => "Mesh",
        AssetKind::RobloxBinaryModel | AssetKind::RobloxXmlModel => "Model",
        AssetKind::Ogg | AssetKind::Mp3 => "Audio",
        AssetKind::Webm => "Video",
        AssetKind::Unknown => "",
    }
}

/// The Shared tab: every Roblox file this computer keeps, ids then
/// built-in files. Reads only each file's head.
pub(super) fn shared_rows(cache: &AssetCache) -> Vec<AssetRow> {
    let ids = cache
        .ids()
        .into_iter()
        .map(|id| (id, format!("rbxassetid://{id}"), id.to_string()));
    let natives = cache.natives().into_iter().map(|path| {
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        (0, format!("rbxasset://{path}"), name)
    });
    ids.chain(natives)
        .map(|(id, uri, name)| {
            let mut head = Vec::with_capacity(64);
            if let Some(file) = AssetRef::parse(&uri).ok().and_then(|r| cache.file_of(&r)) {
                if let Ok(file) = std::fs::File::open(file) {
                    let _ = file.take(64).read_to_end(&mut head);
                }
            }
            AssetRow {
                id,
                uri,
                name,
                kind: kind_of_file(&wavey_assets::sniff(&head)).to_owned(),
                users: Vec::new(),
                copy: None,
            }
        })
        .collect()
}

/// One Roblox file a place names: its reference, the first
/// `Instance.Property` that names it, its kind and how many values do.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::shell) struct RobloxUse {
    pub(in crate::shell) uri: String,
    pub(in crate::shell) name: String,
    pub(in crate::shell) kind: &'static str,
    pub(in crate::shell) uses: usize,
}

/// Every Roblox file (`rbxassetid://`, Roblox asset links, `rbxasset://`)
/// the place's content values name, each once, in reference order.
pub(in crate::shell) fn roblox_uses(dom: &WeakDom) -> Vec<RobloxUse> {
    let mut found: std::collections::BTreeMap<String, RobloxUse> = Default::default();
    for r in dom.all_refs() {
        let Some(instance) = dom.get(r) else { continue };
        for (property, value) in instance.properties() {
            let text = match value {
                wavey_dom::Variant::Content(wavey_dom::Content::Uri(uri)) => uri.as_str(),
                wavey_dom::Variant::String(uri) if property.as_str() != "Source" => uri.as_str(),
                _ => continue,
            };
            let uri = match super::asset_id(text) {
                Some(id) => format!("rbxassetid://{id}"),
                None => match super::roblox::roblox_native(text) {
                    Some(path) if !path.is_empty() => format!("rbxasset://{path}"),
                    _ => continue,
                },
            };
            found
                .entry(uri.clone())
                .or_insert_with(|| RobloxUse {
                    uri,
                    name: format!("{}.{property}", instance.name()),
                    kind: super::kind_of(property),
                    uses: 0,
                })
                .uses += 1;
        }
    }
    found.into_values().collect()
}

/// The Shared tab's rows: `place`'s (with their users), then the
/// computer's it hasn't; a Roblox file the project converted is its copy.
pub(super) fn merged_shared(place: &[AssetRow], kept: &[AssetRow], project: &[super::ProjectRow]) -> Vec<AssetRow> {
    let mut seen = std::collections::HashSet::new();
    let mut rows: Vec<AssetRow> = place
        .iter()
        .chain(kept)
        .filter(|row| seen.insert(row.uri.clone()))
        .cloned()
        .collect();
    for file in project {
        let Some(origin) = file.origin.as_deref() else { continue };
        match rows.iter_mut().find(|row| super::roblox::same_roblox(&row.uri, origin)) {
            Some(row) => row.copy = Some(file.path.clone()),
            None => rows.push(AssetRow {
                id: super::asset_id(origin).unwrap_or(0),
                uri: origin.to_owned(),
                name: file.path.rsplit('/').next().unwrap_or(&file.path).to_owned(),
                kind: crate::shell::asset_drop::kind_name(file.kind).to_owned(),
                users: Vec::new(),
                copy: Some(file.path.clone()),
            }),
        }
    }
    rows
}

/// Where a content value goes on the instance a double-click makes.
fn set_content(dom: &mut WeakDom, r: Ref, property: &str, uri: &str) {
    let _ = crate::properties::edit::commit(dom, ReflectionDatabase::shared(), r, property, uri);
}

impl Shell {
    /// The Shared tab read again, off the UI thread.
    pub(super) fn refresh_shared_assets(&mut self, cx: &mut Context<Self>) {
        if self.asset_manager.shared_load != Load::Ready {
            self.asset_manager.shared_load = Load::Loading;
        }
        cx.spawn(async move |this, cx| {
            let rows = cx
                .background_spawn(async move {
                    AssetCache::new(None)
                        .map(|cache| shared_rows(&cache))
                        .map_err(|e| e.to_string())
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                let manager = &mut shell.asset_manager;
                match rows {
                    Ok(rows) => {
                        manager.shared = rows;
                        manager.shared_load = Load::Ready;
                    }
                    Err(err) => manager.shared_load = Load::Failed(err),
                }
                shell.merge_shared_rows();
                cx.notify();
            });
        })
        .detach();
    }

    /// The Shared tab's list made again from this place's Roblox files,
    /// the computer's and the project's converted ones.
    pub(super) fn merge_shared_rows(&mut self) {
        let m = &mut self.asset_manager;
        m.shared_view = merged_shared(&m.place, &m.shared, &m.project);
    }

    /// A double-click: the asset in the place, as what shows it. A mesh
    /// becomes a MeshPart where the view looks, a sound a Sound and an
    /// animation an Animation in Workspace, an image a Decal on the
    /// selected part (else on a new part where the view looks), a video a
    /// VideoFrame on screen.
    pub(super) fn insert_asset(&mut self, uri: String, kind: &str, cx: &mut Context<Self>) {
        let workspace = explorer::find_service(&self.dom, "Workspace");
        match kind {
            "Mesh" => self.insert_part_in_view_then("MeshPart", None, cx, move |dom, r| {
                set_content(dom, r, "MeshId", &uri)
            }),
            "Audio" | "Animation" => {
                let (class, property) = if kind == "Audio" {
                    ("Sound", "SoundId")
                } else {
                    ("Animation", "AnimationId")
                };
                self.insert_instance_placed(class, None, workspace, true, cx, move |dom, r| {
                    set_content(dom, r, property, &uri)
                });
            }
            "Image" => {
                let part = self.selected().filter(|&r| {
                    self.dom
                        .get(r)
                        .is_some_and(|i| self.database.is_subclass_of(i.class(), "BasePart"))
                });
                match part {
                    Some(part) => self.insert_instance_placed("Decal", None, Some(part), true, cx, move |dom, r| {
                        set_content(dom, r, "Texture", &uri)
                    }),
                    None => self.insert_part_in_view_then("Part", None, cx, move |dom, part| {
                        let decal = dom.new_instance("Decal", "Decal", Some(part));
                        set_content(dom, decal, "Texture", &uri);
                    }),
                }
            }
            "Video" => {
                let parent = self.screen_for_insert(cx);
                self.insert_instance_placed("VideoFrame", None, parent, true, cx, move |dom, r| {
                    set_content(dom, r, "Video", &uri)
                });
            }
            _ => {}
        }
    }

    /// The first ScreenGui in StarterGui, made when there is none.
    fn screen_for_insert(&mut self, cx: &mut Context<Self>) -> Option<Ref> {
        let starter = explorer::find_service(&self.dom, "StarterGui")?;
        let found = self.dom.get(starter)?.children().iter().copied().find(|&r| {
            self.dom.get(r).is_some_and(|i| i.class() == "ScreenGui")
        });
        if found.is_some() {
            return found;
        }
        let made = std::cell::Cell::new(None);
        self.insert_instance_placed("ScreenGui", None, Some(starter), true, cx, |_, r| made.set(Some(r)));
        made.get()
    }

    /// A project row's double-click.
    pub(super) fn insert_project_asset(&mut self, row: &super::ProjectRow, cx: &mut Context<Self>) {
        if row.kind == wavey_project::Kind::Model {
            self.insert_project_model(row.guid.clone(), row.path.clone(), cx);
        } else {
            let uri = wavey_assets::project::uri(&row.guid, None);
            self.insert_asset(uri, crate::shell::asset_drop::kind_name(row.kind), cx);
        }
    }

    /// Edit: an image in the Texture Painter, a mesh (or a model's first
    /// mesh) in the Mesh Editor; any other file in the app the system opens
    /// it with.
    pub(super) fn edit_asset(&mut self, path: String, kind: wavey_project::Kind, cx: &mut Context<Self>) {
        let Some(file) = self.asset_file(&path) else {
            return;
        };
        let guid = self.asset_manager.project.iter().find(|r| r.path == path).map(|r| r.guid.clone());
        let name = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        match (kind, guid) {
            (wavey_project::Kind::Texture, _) => self.edit_image_file(file, cx),
            (wavey_project::Kind::Mesh, Some(guid)) => {
                let rel = path.to_ascii_lowercase().ends_with(".mesh").then_some(path);
                self.edit_mesh(name, wavey_assets::project::uri(&guid, None), rel, None, cx);
            }
            (wavey_project::Kind::Model, Some(guid)) => {
                let key = crate::wavey::project::of_place(&self.path)
                    .and_then(|open| open.project().library().get(&path))
                    .and_then(|meta| meta.sub_assets.into_iter().find(|s| s.kind == wavey_project::Kind::Mesh))
                    .map(|sub| sub.key);
                match key {
                    Some(key) => self.edit_mesh(name, wavey_assets::project::uri(&guid, Some(&key)), None, None, cx),
                    None => cx.open_with_system(&file),
                }
            }
            _ => cx.open_with_system(&file),
        }
    }

    /// Copy id: the reference a property takes, on the clipboard.
    pub(super) fn copy_asset_id(&mut self, uri: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(uri));
    }

    /// Convert to Wavey asset: Wavey's file picker, open on the project's
    /// `assets` folder, picks where Roblox file `uri` goes; the copy then
    /// takes its place everywhere this place used it.
    pub(super) fn convert_roblox_asset(&mut self, uri: String, cx: &mut Context<Self>) {
        let again = uri.clone();
        if !self.require_project(t!("wavey-assets-convert"), move |shell, cx| shell.convert_roblox_asset(again.clone(), cx), cx) {
            return;
        }
        let Some(root) = wavey_project::Project::find(&self.path) else { return };
        let assets = root.join("assets");
        let _ = std::fs::create_dir_all(&assets);
        let picked = crate::file_picker::prompt_for_paths_in(
            cx,
            gpui_kit::PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some(t!("wavey-assets-convert-prompt").into()),
            },
            assets,
        );
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(folders))) = picked.await else { return };
            let Some(folder) = folders.into_iter().next() else { return };
            let _ = this.update(cx, |shell, cx| {
                let rel = folder.strip_prefix(&root).ok().map(|r| {
                    r.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
                });
                match rel {
                    Some(rel) => shell.save_roblox_asset(uri, if rel.is_empty() { "assets".into() } else { rel }, true, cx),
                    None => {
                        shell.output.push_warning(t!("wavey-assets-outside-project"));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// Revert to Roblox asset: the place names Roblox's file `origin`
    /// again (fetched when needed) and the Wavey copy at `path` goes to the
    /// project's trash.
    pub(super) fn revert_to_roblox(&mut self, path: String, origin: String, cx: &mut Context<Self>) {
        let Some(guid) = self.asset_manager.project.iter().find(|r| r.path == path).map(|r| r.guid.clone()) else {
            return;
        };
        let copy = wavey_assets::project::uri(&guid, None);
        self.repoint_roblox_uses(&copy, &origin, cx);
        self.project_op(
            move |open| {
                open.with(|project| project.delete_asset(&path))
                    .map(|_| t!("wavey-assets-reverted", id = origin))
            },
            cx,
        );
    }

    /// Move…: Wavey's file picker, open on the asset's folder, picks
    /// another folder of the project.
    pub(super) fn move_asset(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(file) = self.asset_file(&path) else { return };
        let start = file.parent().map(std::path::Path::to_path_buf).unwrap_or(file);
        let picked = crate::file_picker::prompt_for_paths_in(
            cx,
            gpui_kit::PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some(t!("wavey-assets-move-prompt").into()),
            },
            start,
        );
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(folders))) = picked.await else { return };
            let Some(folder) = folders.into_iter().next() else { return };
            let _ = this.update(cx, |shell, cx| {
                shell.project_op(
                    move |open| {
                        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
                        let dest = open
                            .project()
                            .relative(&folder)
                            .ok_or_else(|| t!("wavey-assets-outside-project").to_owned())?;
                        let to = wavey_project::names::join(&dest, &name);
                        open.with(|project| project.move_asset(&path, &to))
                            .map(|to| t!("assetmanager-moved", from = path, to = to))
                    },
                    cx,
                );
            });
        })
        .detach();
    }

    /// Make all Wavey assets: every Roblox file the place names copied into
    /// the project's `assets` and its uses repointed, one file at a time;
    /// Output lists each that couldn't be, and why.
    pub(in crate::shell) fn convert_all_roblox(&mut self, cx: &mut Context<Self>) {
        if !self.require_project(t!("wavey-assets-roblox-action"), Shell::convert_all_roblox, cx) {
            return;
        }
        let uris: Vec<String> = roblox_uses(&self.dom).into_iter().map(|u| u.uri).collect();
        let source = crate::shell::insert_file::SOURCE;
        if uris.is_empty() {
            self.output.push(source, crate::command_bar::Feedback::Output(t!("wavey-roblox-none").to_owned()));
            cx.notify();
            return;
        }
        self.output.push(
            source,
            crate::command_bar::Feedback::Output(t!("wavey-roblox-converting", count = uris.len())),
        );
        let place = self.path.clone();
        cx.spawn(async move |shell, cx| {
            let results = cx
                .background_spawn(async move {
                    let open = crate::wavey::project::of_place(&place)
                        .ok_or_else(|| t!("waveyproject-not-open").to_owned())?;
                    let convert = |uri: &str| -> Result<String, String> {
                        let file = super::roblox::downloaded_file(uri)?;
                        let summary = open.import_once(&[file], "assets")?;
                        if let Some((_, why)) = summary.failed.first() {
                            return Err(why.clone());
                        }
                        let path = summary
                            .imported
                            .first()
                            .map(|item| item.path.clone())
                            .or_else(|| summary.referenced.first().map(|(_, path)| path.clone()))
                            .ok_or_else(|| t!("wavey-roblox-not-imported").to_owned())?;
                        let meta = open.with(|project| project.set_roblox_origin(&path, Some(uri)))?;
                        Ok(meta.guid)
                    };
                    Ok::<_, String>(uris.iter().map(|uri| (uri.clone(), convert(uri))).collect::<Vec<_>>())
                })
                .await;
            let _ = shell.update(cx, |shell, cx| {
                let results = match results {
                    Ok(results) => results,
                    Err(why) => {
                        shell.output.push(source, crate::command_bar::Feedback::Error(why));
                        cx.notify();
                        return;
                    }
                };
                let mut done = 0;
                for (uri, result) in &results {
                    match result {
                        Ok(guid) => {
                            shell.repoint_roblox_uses(uri, &wavey_assets::project::uri(guid, None), cx);
                            done += 1;
                        }
                        Err(why) => shell.output.push(
                            source,
                            crate::command_bar::Feedback::Error(t!("wavey-assets-roblox-failed", id = uri.clone(), why = why.clone())),
                        ),
                    }
                }
                shell.output.push(
                    source,
                    crate::command_bar::Feedback::Output(t!("wavey-roblox-converted", done = done, count = results.len())),
                );
                shell.refresh_project_files(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Show in folder for a Roblox row: its kept copy, when there is one.
    pub(super) fn reveal_roblox_file(&mut self, uri: &str, cx: &mut Context<Self>) {
        let file = AssetRef::parse(uri)
            .ok()
            .and_then(|r| AssetCache::new(None).ok()?.file_of(&r));
        if let Some(file) = file {
            cx.reveal_path(&file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{roblox_uses, shared_rows};
    use wavey_dom::{Content, Variant, WeakDom};

    #[test]
    fn roblox_uses_lists_ids_and_built_in_files_once_each() {
        let mut dom = WeakDom::new();
        let a = dom.new_instance("Decal", "A", None);
        let b = dom.new_instance("Decal", "B", None);
        let uri = |text: &str| Variant::Content(Content::Uri(text.to_owned()));
        let _ = dom.set_property(a, "Texture", uri("rbxassetid://5"));
        let _ = dom.set_property(b, "Texture", uri("http://www.roblox.com/asset/?id=5"));
        let _ = dom.set_property(b, "Image", uri("rbxasset://textures/face.png"));
        let _ = dom.set_property(a, "Image", uri("waveyasset://01234567-89ab-cdef-0123-456789abcdef"));
        let uses = roblox_uses(&dom);
        assert_eq!(uses.len(), 2);
        assert_eq!(uses[0].uri, "rbxasset://textures/face.png");
        assert_eq!(uses[1].uri, "rbxassetid://5");
        assert_eq!(uses[1].uses, 2);
    }

    #[test]
    fn shared_rows_name_and_sort_what_the_cache_keeps() {
        let dir = std::env::temp_dir().join(format!("wavey-shared-rows-{}", std::process::id()));
        let cache = wavey_assets::AssetCache::new(Some(dir.clone())).unwrap();
        cache.put_id(9, b"\x89PNG\r\n\x1a\n0000").unwrap();
        cache.put_native("sounds/a.ogg", b"OggS0000").unwrap();
        let rows = shared_rows(&cache);
        assert_eq!(rows[0].uri, "rbxassetid://9");
        assert_eq!(rows[0].kind, "Image");
        assert_eq!(rows[1].uri, "rbxasset://sounds/a.ogg");
        assert_eq!(rows[1].name, "a.ogg");
        assert_eq!(rows[1].kind, "Audio");
        let _ = std::fs::remove_dir_all(dir);
    }
}
