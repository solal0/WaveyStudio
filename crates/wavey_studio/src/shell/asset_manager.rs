//! Home › Assets: the Asset Manager dock, Studio's list of the assets a
//! place uses and, in a project, its files, with search and refresh.
//!
//! "This place" is read from the place itself: every content property that
//! names an asset, grouped by asset, with the instances that use it (a
//! click selects them). Upstream's "Inventory" tab asked Open Cloud for the
//! key owner's assets; Wavey has no account, so it is gone.

#[cfg(test)]
mod tests;
pub(super) mod roblox;
pub(super) mod view;

use std::collections::BTreeMap;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use wavey_dom::{Content, Ref, Variant, WeakDom};

use super::Shell;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Source {
    /// wavey: the files of the project the scene belongs to.
    Project,
    #[default]
    Place,
}

impl Source {
    pub(super) const ALL: [Source; 2] = [Source::Project, Source::Place];

    pub(super) fn label(self) -> &'static str {
        match self {
            Source::Project => t!("assetmanager-source-project"),
            Source::Place => t!("assetmanager-source-place"),
        }
    }
}

/// One asset, a row of the list.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct AssetRow {
    pub(super) id: u64,
    pub(super) name: String,
    pub(super) kind: String,
    /// The instances that use it (This place only).
    pub(super) users: Vec<Ref>,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(super) enum Load {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed(String),
}

#[derive(Default)]
pub(crate) struct AssetManager {
    pub(super) source: Source,
    pub(super) query: Option<Entity<InputState>>,
    _query_changed: Option<Subscription>,
    pub(super) place: Vec<AssetRow>,
    /// wavey: From Roblox…'s id field, while its dialog is open.
    pub(super) roblox_prompt: Option<Entity<InputState>>,
    lang: usize,
    /// wavey: whether the scene belongs to a project, so the Project tab
    /// shows.
    pub(super) in_project: bool,
    pub(super) project: Vec<ProjectRow>,
    pub(super) project_load: Load,
    /// wavey: the import running now, shown above the Project tab's list.
    pub(super) import: Option<ImportJob>,
    /// wavey: Rename asked for from a menu (which has no window to make the
    /// field with); the dock makes it on its next draw.
    pub(super) rename_request: Option<String>,
    /// wavey: the row being renamed, and its field.
    pub(super) renaming: Option<(String, Entity<InputState>)>,
    _rename_enter: Option<Subscription>,
    /// wavey: the Project tab's Filter menu.
    pub(super) filter: Filter,
    /// wavey: the GUIDs this scene names, while "Unused" is on; read again
    /// on Refresh.
    pub(super) used: Option<std::collections::HashSet<String>>,
}

/// wavey: what the Project tab's Filter menu keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Filter {
    pub(super) kind: Option<wavey_project::Kind>,
    /// Only files that failed, wait to import or are out of date.
    pub(super) problems: bool,
    /// Only files nothing in this scene names.
    pub(super) unused: bool,
}

impl Filter {
    pub(super) fn keeps(
        &self,
        row: &ProjectRow,
        used: Option<&std::collections::HashSet<String>>,
    ) -> bool {
        self.kind.is_none_or(|kind| row.kind == kind)
            && (!self.problems || row.status != wavey_project::meta::Status::Ok)
            && (!self.unused || used.is_some_and(|used| !used.contains(&row.guid)))
    }
}

/// wavey: every project GUID (`waveyasset://<guid>`, or `wavey://<guid>`)
/// the scene's properties or scripts name.
pub(super) fn used_guids(dom: &WeakDom) -> std::collections::HashSet<String> {
    let mut used = std::collections::HashSet::new();
    let mut stack: Vec<Ref> = dom.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        let Some(instance) = dom.get(r) else { continue };
        stack.extend(instance.children().iter().copied());
        for value in instance.properties().values() {
            if let Variant::Content(Content::Uri(text)) | Variant::String(text) = value {
                let lower = text.to_ascii_lowercase();
                for scheme in ["wavey://", wavey_dom::scheme::PROJECT] {
                    for (at, _) in lower.match_indices(scheme) {
                        let rest = &lower[at + scheme.len()..];
                        if wavey_dom::scheme::starts_with_guid(rest) {
                            used.insert(rest[..36].to_owned());
                        }
                    }
                }
            }
        }
    }
    used
}

/// wavey: an import in progress: how far it got, and its Cancel.
#[derive(Clone, Default)]
pub(super) struct ImportJob {
    pub(super) cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) progress: std::sync::Arc<std::sync::Mutex<Option<wavey_project::import::Progress>>>,
}

impl ImportJob {
    pub(super) fn same(&self, other: &ImportJob) -> bool {
        std::sync::Arc::ptr_eq(&self.cancel, &other.cancel)
    }

    /// "3 of 10: name", and the share of bytes done (0–1).
    pub(super) fn describe(&self) -> (String, f32) {
        let progress = self
            .progress
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        match progress {
            None => (t!("assetmanager-import-starting").to_owned(), 0.0),
            Some(p) => {
                let fraction = if p.bytes > 0 {
                    p.bytes_done as f32 / p.bytes as f32
                } else if p.items > 0 {
                    p.items_done as f32 / p.items as f32
                } else {
                    0.0
                };
                let stage = match p.stage {
                    wavey_project::import::Stage::Copying => t!("assetmanager-import-copying"),
                    wavey_project::import::Stage::Importing => t!("assetmanager-import-importing"),
                };
                let text = t!(
                    "assetmanager-import-progress",
                    stage = stage,
                    done = (p.items_done + 1).min(p.items.max(1)),
                    total = p.items,
                    name = p.current.rsplit('/').next().unwrap_or(&p.current)
                );
                (text, fraction.clamp(0.0, 1.0))
            }
        }
    }
}

/// wavey: one file of the project, a row of the Project tab.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ProjectRow {
    pub(super) guid: String,
    pub(super) path: String,
    pub(super) kind: wavey_project::Kind,
    pub(super) status: wavey_project::meta::Status,
    /// Why it failed or what its import warned about, first message only.
    pub(super) message: Option<String>,
    /// What its import found, short: `512×512`, `3.2 s`, `Inter`, `4 meshes`.
    pub(super) facts: String,
    /// The hover details: detected format, size, SHA-256.
    pub(super) details: String,
    pub(super) include: wavey_project::meta::Include,
    pub(super) expose_source: bool,
}

/// `1.5 MB`, `640 B`: decimal units, one decimal past a kilobyte.
pub(super) fn byte_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 1000.0 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// The short facts of an asset, from its import's `info`.
pub(super) fn facts(meta: &wavey_project::meta::AssetMeta) -> String {
    use wavey_project::Kind;
    let info = &meta.info;
    let number = |key: &str| info.get(key).and_then(serde_json::Value::as_f64);
    let count = |key: &str| info.get(key).and_then(serde_json::Value::as_u64);
    match meta.kind {
        Kind::Texture => match (count("width"), count("height")) {
            (Some(w), Some(h)) => format!("{w}\u{00d7}{h}"),
            _ => String::new(),
        },
        Kind::Audio => number("duration").map_or_else(String::new, |s| format!("{s:.1} s")),
        Kind::Font => info
            .get("family")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        Kind::Model => count("meshes")
            .map(|n| tn!(n as usize, "assetmanager-meshes"))
            .unwrap_or_default(),
        Kind::Mesh => count("triangles")
            .map(|n| tn!(n as usize, "assetmanager-triangles"))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// wavey: the Project tab's rows, in path order.
pub(super) fn project_rows(
    records: Vec<(String, wavey_project::meta::AssetMeta)>,
) -> Vec<ProjectRow> {
    let mut rows: Vec<ProjectRow> = records
        .into_iter()
        .map(|(path, meta)| ProjectRow {
            facts: facts(&meta),
            guid: meta.guid,
            path,
            kind: meta.kind,
            status: meta.status,
            details: format!(
                "{} \u{00b7} {} \u{00b7} SHA-256 {}",
                meta.detected.kind,
                byte_size(meta.source.size),
                meta.source.sha256.get(..12).unwrap_or(&meta.source.sha256)
            ),
            include: meta.include,
            expose_source: meta.expose_source,
            message: meta.messages.into_iter().next(),
        })
        .collect();
    rows.sort_by_cached_key(|row| row.path.to_lowercase());
    rows
}

/// The project rows `query` keeps: a path or a kind containing it.
pub(super) fn matching_files<'a>(rows: &'a [ProjectRow], query: &str) -> Vec<&'a ProjectRow> {
    let query = query.trim().to_lowercase();
    rows.iter()
        .filter(|row| {
            query.is_empty()
                || row.path.to_lowercase().contains(&query)
                || row.kind.name().to_lowercase().contains(&query)
                || kind_label(row.kind.name()).to_lowercase().contains(&query)
        })
        .collect()
}

/// What a row's status says, `None` when all is well.
pub(super) fn status_label(status: wavey_project::meta::Status) -> Option<(&'static str, bool)> {
    use wavey_project::meta::Status;
    match status {
        Status::Ok => None,
        Status::Stale | Status::PendingImport => Some((t!("assetmanager-status-pending"), false)),
        Status::ImportFailed => Some((t!("assetmanager-status-failed"), true)),
        Status::Missing => Some((t!("assetmanager-status-missing"), true)),
    }
}

/// The asset number in `rbxassetid://N` and `…/asset/?id=N` alike, `None`
/// for anything else (`rbxasset://` files, `rbxthumb://`, empty).
pub(super) fn asset_id(text: &str) -> Option<u64> {
    let lower = text.to_ascii_lowercase();
    let tail = if let Some(tail) = wavey_dom::scheme::strip(&lower, "rbxassetid") {
        tail
    } else if lower.contains("roblox.com/asset") {
        lower.rsplit("id=").next()?
    } else {
        return None;
    };
    let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|&id| id != 0)
}

/// What kind of asset `property` holds, by its name as Studio's classes
/// spell it.
pub(super) fn kind_of(property: &str) -> &'static str {
    let p = property.to_ascii_lowercase();
    if p.contains("mesh") {
        "Mesh"
    } else if p.contains("sound") || p.contains("audio") {
        "Audio"
    } else if p.contains("animation") {
        "Animation"
    } else if p.contains("video") {
        "Video"
    } else if p.contains("font") {
        "Font"
    } else {
        "Image"
    }
}

/// Every asset the place's content properties name, each once with the
/// instances that use it, in id order.
pub(super) fn place_assets(dom: &WeakDom) -> Vec<AssetRow> {
    let mut found: BTreeMap<u64, AssetRow> = BTreeMap::new();
    let mut stack: Vec<Ref> = dom.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        let Some(instance) = dom.get(r) else { continue };
        stack.extend(instance.children().iter().copied());
        for (property, value) in instance.properties() {
            let text = match value {
                Variant::Content(Content::Uri(uri)) | Variant::String(uri) => uri.as_str(),
                _ => continue,
            };
            let Some(id) = asset_id(text) else { continue };
            let row = found.entry(id).or_insert_with(|| AssetRow {
                id,
                name: format!("{}.{property}", instance.name()),
                kind: kind_of(property).to_owned(),
                users: Vec::new(),
            });
            if !row.users.contains(&r) {
                row.users.push(r);
            }
        }
    }
    found.into_values().collect()
}

/// wavey: the instances whose content properties name `wavey://<guid>`
/// (or one of its sub-assets), or whose script source does.
pub(super) fn project_asset_users(dom: &WeakDom, guid: &str) -> Vec<Ref> {
    let needles = [wavey_assets::project::uri(guid, None), format!("wavey://{guid}")];
    let mut found = Vec::new();
    let mut stack: Vec<Ref> = dom.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        let Some(instance) = dom.get(r) else { continue };
        stack.extend(instance.children().iter().copied());
        let uses = instance.properties().values().any(|value| match value {
            Variant::Content(Content::Uri(text)) | Variant::String(text) => {
                let text = text.to_ascii_lowercase();
                needles.iter().any(|needle| text.contains(needle.as_str()))
            }
            _ => false,
        });
        if uses {
            found.push(r);
        }
    }
    found
}

/// A row's kind in the interface language; unknown Open Cloud types pass through.
pub(super) fn kind_label(kind: &str) -> &str {
    match kind {
        "Mesh" => t!("assetmanager-kind-mesh"),
        "Audio" => t!("assetmanager-kind-audio"),
        "Animation" => t!("assetmanager-kind-animation"),
        "Video" => t!("assetmanager-kind-video"),
        "Font" => t!("assetmanager-kind-font"),
        "Image" | "Texture" => t!("assetmanager-kind-image"),
        "Material" => t!("assetmanager-kind-material"),
        "Scene" => t!("assetmanager-kind-scene"),
        "Data" => t!("assetmanager-kind-data"),
        "Text" => t!("assetmanager-kind-text"),
        "Script" => t!("assetmanager-kind-script"),
        "Model" => t!("assetmanager-kind-model"),
        "Package" => t!("assetmanager-kind-package"),
        "Decal" => t!("assetmanager-kind-decal"),
        "Plugin" => t!("assetmanager-kind-plugin"),
        other => other,
    }
}

/// The rows `query` keeps: a name or an id containing it, case aside.
pub(super) fn matching<'a>(rows: &'a [AssetRow], query: &str) -> Vec<&'a AssetRow> {
    let query = query.trim().to_ascii_lowercase();
    rows.iter()
        .filter(|row| {
            query.is_empty()
                || row.name.to_ascii_lowercase().contains(&query)
                || row.id.to_string().contains(&query)
                || row.kind.to_ascii_lowercase().contains(&query)
                || kind_label(&row.kind).to_ascii_lowercase().contains(&query)
        })
        .collect()
}

impl Shell {
    /// Home › Assets: opens the dock, reading the place's assets afresh.
    pub(super) fn ensure_asset_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(query) = self.asset_manager.query.clone() {
            if crate::i18n::changed(&mut self.asset_manager.lang) {
                query.update(cx, |state, cx| {
                    state.set_placeholder(t!("assetmanager-search"), window, cx)
                });
            }
            return;
        }
        self.asset_manager.lang = crate::i18n::generation();
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(t!("assetmanager-search")));
        let changed = cx.subscribe_in(&query, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.asset_manager.query = Some(query);
        self.asset_manager._query_changed = Some(changed);
        // wavey: a project scene opens on its files.
        if crate::wavey::project::belongs(&self.path) {
            self.asset_manager.source = Source::Project;
        }
        self.refresh_assets(cx);
    }

    pub(super) fn asset_query_text(&self, cx: &App) -> String {
        self.asset_manager
            .query
            .as_ref()
            .map(|q| q.read(cx).value().to_string())
            .unwrap_or_default()
    }

    pub(super) fn set_asset_source(&mut self, source: Source, cx: &mut Context<Self>) {
        self.asset_manager.source = source;
        cx.notify();
    }

    /// Refresh: the place and the project's files read again.
    /// wavey: the Project tab's rows `query` and the Filter menu keep.
    pub(super) fn shown_files(&self, query: &str) -> Vec<&ProjectRow> {
        let manager = &self.asset_manager;
        matching_files(&manager.project, query)
            .into_iter()
            .filter(|row| manager.filter.keeps(row, manager.used.as_ref()))
            .collect()
    }

    pub(super) fn set_asset_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let manager = &mut self.asset_manager;
        manager.filter = filter;
        manager.used = filter.unused.then(|| used_guids(&self.dom));
        cx.notify();
    }

    pub(super) fn refresh_assets(&mut self, cx: &mut Context<Self>) {
        if self.asset_manager.filter.unused {
            self.asset_manager.used = Some(used_guids(&self.dom));
        }
        self.asset_manager.place = place_assets(&self.dom);
        self.refresh_project_files(cx);
        cx.notify();
    }

    /// A place row's click: the instances using it, selected.
    pub(super) fn select_asset_users(&mut self, id: u64, cx: &mut Context<Self>) {
        let users = self
            .asset_manager
            .place
            .iter()
            .find(|row| row.id == id)
            .map(|row| row.users.clone())
            .unwrap_or_default();
        let users: Vec<Ref> = users
            .into_iter()
            .filter(|&r| self.dom.get(r).is_some())
            .collect();
        if !users.is_empty() {
            self.reselect(users, cx);
        }
    }

    /// wavey: Find References: everything in the scene that names the
    /// project asset `guid`, selected; Output says when nothing does.
    pub(super) fn select_project_asset_users(&mut self, guid: &str, cx: &mut Context<Self>) {
        let users = project_asset_users(&self.dom, guid);
        if users.is_empty() {
            self.output.push(
                t!("assetmanager-source-project"),
                crate::command_bar::Feedback::Output(t!("assetmanager-no-users").to_owned()),
            );
            cx.notify();
        } else {
            self.reselect(users, cx);
        }
    }

    /// wavey: the Project tab re-read from the project's library, off the
    /// UI thread (the first call may wait for the project to open).
    pub(super) fn refresh_project_files(&mut self, cx: &mut Context<Self>) {
        let manager = &mut self.asset_manager;
        manager.in_project = crate::wavey::project::belongs(&self.path);
        if !manager.in_project {
            if manager.source == Source::Project {
                manager.source = Source::Place;
            }
            return;
        }
        if manager.project_load != Load::Ready {
            manager.project_load = Load::Loading;
        }
        let place = self.path.clone();
        cx.spawn(async move |this, cx| {
            let rows = cx
                .background_spawn(async move {
                    let open = crate::wavey::project::of_place(&place)
                        .ok_or_else(|| t!("waveyproject-not-open").to_owned())?;
                    let project = open.project();
                    // Previews come later, a row at a time as it shows.
                    Ok::<_, String>(project_rows(project.library().records()))
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                let manager = &mut shell.asset_manager;
                match rows {
                    Ok(rows) => {
                        manager.project = rows;
                        manager.project_load = Load::Ready;
                        shell.asset_previews.forget_files();
                    }
                    Err(err) => manager.project_load = Load::Failed(err),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// wavey: a project row's Copy: its `wavey://` reference on the
    /// clipboard, and in Output.
    pub(super) fn copy_project_link(&mut self, guid: &str, cx: &mut Context<Self>) {
        let uri = wavey_assets::project::uri(guid, None);
        cx.write_to_clipboard(ClipboardItem::new_string(uri.clone()));
        self.output.push(
            t!("assetmanager-source-project"),
            crate::command_bar::Feedback::Output(t!("assetmanager-link-copied", uri = uri)),
        );
        cx.notify();
    }

    /// wavey: a model row's Insert: its prefab, where a Toolbox insert
    /// lands.
    pub(super) fn insert_project_model(
        &mut self,
        guid: String,
        path: String,
        cx: &mut Context<Self>,
    ) {
        let place = self.path.clone();
        cx.spawn(async move |this, cx| {
            let prefab = cx
                .background_spawn(async move {
                    let open = crate::wavey::project::of_place(&place)?;
                    super::insert_file::prefab(open.project(), &guid, &path)
                })
                .await;
            let _ = this.update(cx, |shell, cx| match prefab {
                Some(prefab) => shell.insert_prefabs(vec![prefab], cx),
                None => shell.output.push_warning(t!("assetmanager-insert-failed")),
            });
        })
        .detach();
    }

    /// wavey: a project row's Retry: imports the file again (Resume after
    /// a cancel), then refreshes the list.
    pub(super) fn retry_project_file(&mut self, path: String, cx: &mut Context<Self>) {
        let place = self.path.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let open = crate::wavey::project::of_place(&place)
                        .ok_or_else(|| t!("waveyproject-not-open").to_owned())?;
                    open.retry(&path)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                if let Err(err) = result {
                    shell.output.push_warning(&err);
                }
                shell.refresh_project_files(cx);
            });
        })
        .detach();
    }

    /// wavey: Cancel on the import strip.
    pub(super) fn cancel_project_import(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = &self.asset_manager.import {
            job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        cx.notify();
    }

    /// wavey: runs `op` on the open project off the UI thread; what it
    /// returns goes to Output (a warning when it fails), then the list is
    /// read again.
    fn project_op(
        &mut self,
        op: impl FnOnce(&crate::wavey::project::Open) -> Result<String, String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let place = self.path.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let open = crate::wavey::project::of_place(&place)
                        .ok_or_else(|| t!("waveyproject-not-open").to_owned())?;
                    op(&open)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                match result {
                    Ok(line) if !line.is_empty() => shell.output.push(
                        t!("assetmanager-source-project"),
                        crate::command_bar::Feedback::Output(line),
                    ),
                    Ok(_) => {}
                    Err(err) => shell.output.push_warning(&err),
                }
                shell.refresh_project_files(cx);
            });
        })
        .detach();
    }

    /// Rename: a field in place of the row's name on the next draw.
    pub(super) fn request_asset_rename(&mut self, path: String, cx: &mut Context<Self>) {
        self.asset_manager.rename_request = Some(path);
        cx.notify();
    }

    /// Makes the rename field asked for, focused, with the file's name.
    pub(super) fn start_asset_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.asset_manager.rename_request.take() else {
            return;
        };
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        input.update(cx, |state, cx| state.focus(window, cx));
        let enter = cx.subscribe(&input, |shell, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                let name = input.read(cx).value().trim().to_owned();
                shell.commit_asset_rename(name, cx);
            }
        });
        self.asset_manager.renaming = Some((path, input));
        self.asset_manager._rename_enter = Some(enter);
        cx.notify();
    }

    fn commit_asset_rename(&mut self, name: String, cx: &mut Context<Self>) {
        let Some((path, _)) = self.asset_manager.renaming.take() else {
            return;
        };
        self.asset_manager._rename_enter = None;
        if name.is_empty() || path.rsplit('/').next() == Some(name.as_str()) {
            cx.notify();
            return;
        }
        self.project_op(
            move |open| {
                open.with(|project| project.rename_asset(&path, &name))
                    .map(|to| t!("assetmanager-renamed", from = path, to = to))
            },
            cx,
        );
    }

    pub(super) fn cancel_asset_rename(&mut self, cx: &mut Context<Self>) {
        self.asset_manager.renaming = None;
        self.asset_manager._rename_enter = None;
        cx.notify();
    }

    pub(super) fn duplicate_asset(&mut self, path: String, cx: &mut Context<Self>) {
        self.project_op(
            move |open| {
                open.with(|project| project.duplicate_asset(&path))
                    .map(|copy| t!("assetmanager-duplicated", path = copy))
            },
            cx,
        );
    }

    pub(super) fn delete_asset(&mut self, path: String, cx: &mut Context<Self>) {
        // AC-I07: deleting says what in the scene still names it.
        let users = self
            .asset_manager
            .project
            .iter()
            .find(|row| row.path == path)
            .map_or(0, |row| project_asset_users(&self.dom, &row.guid).len());
        if users > 0 {
            self.output.push(
                t!("assetmanager-source-project"),
                crate::command_bar::Feedback::Warning(tn!(
                    users,
                    "assetmanager-still-used",
                    path = path.clone()
                )),
            );
        }
        self.project_op(
            move |open| {
                open.with(|project| project.delete_asset(&path))
                    .map(|bin| t!("assetmanager-deleted", path = path, trash = bin.display()))
            },
            cx,
        );
    }

    pub(super) fn set_asset_include(
        &mut self,
        path: String,
        include: wavey_project::meta::Include,
        cx: &mut Context<Self>,
    ) {
        self.project_op(
            move |open| {
                open.with(|project| project.set_options(&path, Some(include), None))
                    .map(|_| String::new())
            },
            cx,
        );
    }

    pub(super) fn set_asset_exposed(&mut self, path: String, expose: bool, cx: &mut Context<Self>) {
        self.project_op(
            move |open| {
                open.with(|project| project.set_options(&path, None, Some(expose)))
                    .map(|_| String::new())
            },
            cx,
        );
    }

    /// Move…: a folder picked inside the project's asset roots.
    pub(super) fn move_asset(&mut self, path: String, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("assetmanager-move-prompt").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(folders))) = picked.await else {
                return;
            };
            let Some(folder) = folders.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |shell, cx| {
                shell.project_op(
                    move |open| {
                        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
                        let dest = open
                            .project()
                            .relative(&folder)
                            .ok_or_else(|| t!("assetmanager-outside-project").to_owned())?;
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

    /// Replace…: another file's bytes, keeping the asset's identity.
    pub(super) fn replace_asset(&mut self, path: String, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("assetmanager-replace-prompt").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(files))) = picked.await else {
                return;
            };
            let Some(file) = files.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |shell, cx| {
                shell.project_op(
                    move |open| {
                        open.with(|project| project.replace_source(&path, &file))
                            .map(|_| t!("assetmanager-replaced", path = path))
                    },
                    cx,
                );
            });
        })
        .detach();
    }

    /// Copy Path and Reveal need the file's place on disk.
    pub(super) fn asset_file(&self, path: &str) -> Option<std::path::PathBuf> {
        wavey_project::Project::find(&self.path).map(|root| root.join(path))
    }

    pub(super) fn copy_asset_path(&mut self, path: String, cx: &mut Context<Self>) {
        if let Some(file) = self.asset_file(&path) {
            cx.write_to_clipboard(ClipboardItem::new_string(file.display().to_string()));
        }
    }

    /// The Import… button: any files, copied into the project and imported.
    pub(super) fn choose_project_import(&mut self, cx: &mut Context<Self>) {
        if !self.require_project(t!("wavey-assets-import-action"), Shell::choose_project_import, cx) {
            return;
        }
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(t!("wavey-assets-import-prompt").into()),
        });
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(paths))) = prompt.await {
                let _ = shell.update(cx, |shell, cx| shell.import_into_project(paths, cx));
            }
        })
        .detach();
    }

    /// The Open folder button: the project's `assets/` folder (its root if
    /// that folder isn't there yet) in the system's file browser.
    pub(super) fn open_project_folder(&mut self, cx: &mut Context<Self>) {
        if let Some(root) = wavey_project::Project::find(&self.path) {
            let assets = root.join("assets");
            cx.open_with_system(if assets.is_dir() { &assets } else { &root });
        }
    }

    pub(super) fn reveal_asset(&mut self, path: String, cx: &mut Context<Self>) {
        if let Some(file) = self.asset_file(&path) {
            cx.reveal_path(&file);
        }
    }
}
