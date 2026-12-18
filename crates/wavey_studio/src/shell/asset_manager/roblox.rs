//! wavey: Roblox assets into the project. The Asset Manager's From Roblox…
//! button imports one by its id; a This place row's Save into project ›
//! <folder> imports the asset it shows and points every use in the place
//! from `rbxassetid://<id>` to the project file's `waveyasset://<guid>`.

use std::path::{Path, PathBuf};

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::*;
use wavey_dom::{Content, Ref, Variant};

use super::asset_id;
use crate::launcher::ui::{self, Weight};
use crate::shell::Shell;
use crate::tokens;

/// An asset's bytes through the editor's asset cache, downloading (with
/// the connected account's key when Roblox asks for one) what it lacks.
/// Blocking.
pub(in crate::shell) fn fetch_id(id: u64) -> Result<Vec<u8>, String> {
    let cache = wavey_assets::AssetCache::new(None).map_err(|e| e.to_string())?;
    if let Some(bytes) = cache.get_id(id) {
        return Ok(bytes);
    }
    let bytes = wavey_web::Client::new().asset(id).map_err(|e| e.to_string())?.bytes;
    let _ = cache.put_id(id, &bytes);
    Ok(bytes)
}

/// The `rbxasset://` path `text` names, lower-case, `None` for anything else.
pub(super) fn native_path(text: &str) -> Option<String> {
    // Through the parser: `waveyasset://<guid>` is a project file, not one.
    match wavey_assets::AssetRef::parse(text).ok()? {
        wavey_assets::AssetRef::Native(path) => Some(path.trim_start_matches('/').to_ascii_lowercase()),
        _ => None,
    }
}

/// [`native_path`] when the file is Roblox's: Wavey's own generated
/// content (`wavey-local/`, `rbx-native-local/`) is not.
pub(in crate::shell) fn roblox_native(text: &str) -> Option<String> {
    native_path(text).filter(|p| !p.starts_with("wavey-local/") && !p.starts_with("rbx-native-local/"))
}

/// Whether content value `text` names the same Roblox file as `uri`
/// (`rbxassetid://…`, a Roblox asset link, or `rbxasset://…`).
pub(in crate::shell) fn same_roblox(text: &str, uri: &str) -> bool {
    match (asset_id(uri), asset_id(text)) {
        (Some(a), Some(b)) => a == b,
        (None, None) => match native_path(uri) {
            Some(p) => native_path(text) == Some(p),
            // Not Roblox's: the same text (a waveyasset:// id).
            None => text == uri,
        },
        _ => false,
    }
}

/// `uri`'s bytes written to a temporary file named after it, with the
/// extension its contents say, for the project importer to copy in.
pub(super) fn downloaded_file(uri: &str) -> Result<PathBuf, String> {
    let bytes = crate::shell::texture_paint::fetch(uri)?;
    let extension = wavey_assets::sniff(&bytes)
        .extension()
        .ok_or_else(|| t!("wavey-assets-roblox-unknown", id = uri))?;
    let stem = match asset_id(uri) {
        Some(id) => format!("roblox-{id}"),
        None => native_path(uri)
            .and_then(|p| Path::new(&p).file_stem().map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "roblox".to_owned()),
    };
    let dir = std::env::temp_dir()
        .join("wavey-roblox")
        .join(format!("{:x}", {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            uri.hash(&mut hasher);
            hasher.finish()
        }));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{stem}.{extension}"));
    std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
    Ok(file)
}

/// `assets` and every folder under it, project-relative with `/`, in
/// order, a parent before its children; `assets` alone outside a project.
pub(super) fn asset_folders(root: Option<&Path>) -> Vec<String> {
    let mut found = vec!["assets".to_owned()];
    let Some(root) = root else {
        return found;
    };
    let mut at = 0;
    while at < found.len() && found.len() < 200 {
        let mut children: Vec<String> = std::fs::read_dir(root.join(&found[at]))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with('.'))
            .map(|name| format!("{}/{name}", found[at]))
            .collect();
        children.sort();
        let next = at + 1;
        found.splice(next..next, children);
        at = next;
    }
    found
}

impl Shell {
    /// From Roblox…: asks for the asset's id.
    pub(super) fn open_roblox_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("wavey-assets-roblox-placeholder"))
        });
        state.update(cx, |state, cx| state.focus(window, cx));
        self.asset_manager.roblox_prompt = Some(state);
        cx.notify();
    }

    fn confirm_roblox_import(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.asset_manager.roblox_prompt.take() else {
            return;
        };
        let text = state.read(cx).value().trim().to_owned();
        let id = text.parse::<u64>().ok().filter(|&id| id != 0).or_else(|| asset_id(&text));
        match id {
            Some(id) => self.save_roblox_asset(format!("rbxassetid://{id}"), "assets".to_owned(), false, cx),
            None => {
                self.output.push(
                    crate::shell::insert_file::SOURCE,
                    crate::command_bar::Feedback::Error(t!("wavey-assets-roblox-bad-id", text = text)),
                );
            }
        }
        cx.notify();
    }

    /// Make it a Wavey asset: Roblox file `uri` (downloaded if needed)
    /// copied into the project's `folder`, remembering where it came from;
    /// with `repoint`, the place's uses of it then name the project file.
    pub(in crate::shell) fn save_roblox_asset(
        &mut self,
        uri: String,
        folder: String,
        repoint: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.require_project(
            t!("wavey-assets-roblox-action"),
            {
                let folder = folder.clone();
                let uri = uri.clone();
                move |shell, cx| shell.save_roblox_asset(uri.clone(), folder.clone(), repoint, cx)
            },
            cx,
        ) {
            return;
        }
        self.output.push(
            crate::shell::insert_file::SOURCE,
            crate::command_bar::Feedback::Output(t!("wavey-assets-roblox-downloading", id = uri.clone())),
        );
        cx.notify();
        let download = {
            let uri = uri.clone();
            cx.background_spawn(async move { downloaded_file(&uri) })
        };
        cx.spawn(async move |shell, cx| {
            let file = download.await;
            let _ = shell.update(cx, |shell, cx| match file {
                Ok(file) => shell.import_into_project_at(vec![file], &folder, Some((uri, repoint)), cx),
                Err(why) => {
                    shell.output.push(
                        crate::shell::insert_file::SOURCE,
                        crate::command_bar::Feedback::Error(t!("wavey-assets-roblox-failed", id = uri, why = why)),
                    );
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Every content value in the place naming Roblox file `from` now names
    /// `uri`, as one undo step. How many values changed.
    pub(in crate::shell) fn repoint_roblox_uses(&mut self, from: &str, uri: &str, cx: &mut Context<Self>) -> usize {
        let mut edits: Vec<(Ref, String, Variant)> = Vec::new();
        for referent in self.dom.all_refs() {
            let Some(instance) = self.dom.get(referent) else { continue };
            for (name, value) in instance.properties() {
                let new = match value {
                    Variant::Content(Content::Uri(text)) if same_roblox(text, from) => {
                        Variant::Content(Content::Uri(uri.to_owned()))
                    }
                    Variant::String(text) if name != "Source" && same_roblox(text, from) => {
                        Variant::String(uri.to_owned())
                    }
                    _ => continue,
                };
                edits.push((referent, name.to_string(), new));
            }
        }
        if edits.is_empty() {
            return 0;
        }
        let before = self.history_snapshot();
        for (referent, name, value) in &edits {
            let _ = self.dom.set_property(*referent, name, value.clone());
        }
        let changes = self.dom.take_changes();
        self.reflect_changes(&changes, cx);
        self.commit_history_step(before, changes);
        self.refresh_assets(cx);
        edits.len()
    }

    pub(in crate::shell) fn roblox_import_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.asset_manager.roblox_prompt.as_ref()?;
        let field = ui::field_frame(Some(360.), ui::panel2(), tokens::border(), "hash")
            .mt(px(14.))
            .ml(px(78.))
            .child(
                div().flex_1().min_w_0().h_full().child(
                    Input::new(state)
                        .appearance(false)
                        .h_full()
                        .px(px(0.))
                        .text_size(px(12.))
                        .text_color(tokens::text()),
                ),
            )
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "enter" => shell.confirm_roblox_import(cx),
                    "escape" => {
                        shell.asset_manager.roblox_prompt = None;
                        cx.notify();
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .into_any_element();
        Some(
            div()
                .absolute()
                .inset_0()
                .child(ui::dialog(
                    480.,
                    ui::dialog_glyph("download", ui::accent(), tokens::accent_soft()),
                    t!("wavey-assets-roblox-title"),
                    t!("wavey-assets-roblox-describe"),
                    Some(field),
                    vec![
                        ui::button("roblox-import-cancel", t!("wavey-project-prompt-cancel"), Weight::Ghost, false)
                            .on_click(cx.listener(|shell, _, _, cx| {
                                shell.asset_manager.roblox_prompt = None;
                                cx.notify();
                            }))
                            .into_any_element(),
                        ui::button("roblox-import-go", t!("wavey-assets-import"), Weight::Primary, false)
                            .on_click(cx.listener(|shell, _, _, cx| shell.confirm_roblox_import(cx)))
                            .into_any_element(),
                    ],
                ))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::asset_folders;

    #[test]
    fn folders_list_parents_before_children_and_skip_hidden_ones() {
        let root = std::env::temp_dir().join(format!("wavey-asset-folders-{}", std::process::id()));
        for dir in ["assets/b/inner", "assets/a", "assets/.hidden"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        assert_eq!(
            asset_folders(Some(&root)),
            ["assets", "assets/a", "assets/b", "assets/b/inner"]
        );
        assert_eq!(asset_folders(None), ["assets"]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
