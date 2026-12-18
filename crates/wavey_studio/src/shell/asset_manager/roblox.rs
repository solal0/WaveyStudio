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

/// `id`'s bytes written to a temporary file named after it, with the
/// extension its contents say, for the project importer to copy in.
fn downloaded_file(id: u64) -> Result<PathBuf, String> {
    let bytes = fetch_id(id)?;
    let extension = wavey_assets::sniff(&bytes)
        .extension()
        .ok_or_else(|| t!("wavey-assets-roblox-unknown", id = id))?;
    let dir = std::env::temp_dir().join("wavey-roblox").join(id.to_string());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("roblox-{id}.{extension}"));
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
            Some(id) => self.save_roblox_asset(id, "assets".to_owned(), false, cx),
            None => {
                self.output.push(
                    crate::shell::insert_file::SOURCE,
                    crate::command_bar::Feedback::Error(t!("wavey-assets-roblox-bad-id", text = text)),
                );
            }
        }
        cx.notify();
    }

    /// Downloads asset `id` and imports it into the project's `folder`;
    /// with `repoint`, the place's uses of it then name the project file.
    pub(in crate::shell) fn save_roblox_asset(
        &mut self,
        id: u64,
        folder: String,
        repoint: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.require_project(
            t!("wavey-assets-roblox-action"),
            {
                let folder = folder.clone();
                move |shell, cx| shell.save_roblox_asset(id, folder, repoint, cx)
            },
            cx,
        ) {
            return;
        }
        self.output.push(
            crate::shell::insert_file::SOURCE,
            crate::command_bar::Feedback::Output(t!("wavey-assets-roblox-downloading", id = id)),
        );
        cx.notify();
        let download = cx.background_spawn(async move { downloaded_file(id) });
        cx.spawn(async move |shell, cx| {
            let file = download.await;
            let _ = shell.update(cx, |shell, cx| match file {
                Ok(file) => shell.import_into_project_at(vec![file], &folder, repoint.then_some(id), cx),
                Err(why) => {
                    shell.output.push(
                        crate::shell::insert_file::SOURCE,
                        crate::command_bar::Feedback::Error(t!("wavey-assets-roblox-failed", id = id, why = why)),
                    );
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Every content value in the place naming asset `id` now names `uri`,
    /// as one undo step. How many values changed.
    pub(in crate::shell) fn repoint_roblox_uses(&mut self, id: u64, uri: &str, cx: &mut Context<Self>) -> usize {
        let mut edits: Vec<(Ref, String, Variant)> = Vec::new();
        for referent in self.dom.all_refs() {
            let Some(instance) = self.dom.get(referent) else { continue };
            for (name, value) in instance.properties() {
                let new = match value {
                    Variant::Content(Content::Uri(text)) if asset_id(text) == Some(id) => {
                        Variant::Content(Content::Uri(uri.to_owned()))
                    }
                    Variant::String(text) if name != "Source" && asset_id(text) == Some(id) => {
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
