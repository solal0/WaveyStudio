//! The Asset Manager dock: source tabs, search, refresh and the asset list.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{kind_label, matching, status_label, Filter, AssetRow, Load, Source};
use crate::launcher::ui;
use crate::shell::asset_previews::PreviewKey;
use crate::shell::menu::MenuId;
use crate::shell::toolbox::view::{segment, segments};
use crate::shell::{chrome, menu, tooltip, Panel, Shell};
use crate::tokens;

fn cell(text: impl Into<SharedString>, strong: bool) -> Div {
    div()
        .w_full()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .text_color(if strong {
            tokens::text()
        } else {
            tokens::text2()
        })
        .child(text.into())
}

impl Shell {
    pub(in crate::shell) fn asset_manager_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, Option<AnyElement>) {
        self.ensure_asset_query(window, cx);
        self.start_asset_rename(window, cx);
        let overflow = menu::dropdown(
            self,
            menu::MenuId::AssetManagerOverflow,
            chrome::dock_options_trigger(
                "assets-overflow",
                IconName::Ellipsis,
                16.,
                t!("assetmanager-options"),
            ),
            // wavey: Refresh lives here; the Filter button took its place.
            [
                menu::item(t!("assetmanager-refresh"))
                    .icon(IconName::RefreshCw)
                    .on_click(|shell, cx| shell.refresh_assets(cx)),
                menu::separator(),
            ]
            .into_iter()
            .chain(self.move_items(Panel::AssetManager))
            .collect(),
            cx,
        );
        let manager = &self.asset_manager;
        let source = manager.source;
        let in_project = manager.in_project;
        let tabs = segments(
            Source::ALL
                .into_iter()
                .filter(|option| *option != Source::Project || in_project)
                .map(|option| {
                    segment(
                        format!("assets-source-{option:?}"),
                        option.label(),
                        option == source,
                    )
                    .on_click(
                        cx.listener(move |shell, _, _, cx| shell.set_asset_source(option, cx)),
                    )
                }),
        );
        let field = manager.query.clone().map(|query| {
            h_flex()
                .flex_1()
                .h(px(28.))
                .px(px(10.))
                .gap(px(8.))
                .items_center()
                .rounded(tokens::radius())
                .bg(tokens::field_select())
                .border_1()
                .border_color(tokens::border())
                .text_color(tokens::text3())
                .child(ui::icon("search", 13.).flex_none())
                .child(
                    div().flex_1().min_w_0().h_full().child(
                        Input::new(&query)
                            .appearance(false)
                            .h_full()
                            .px(px(0.))
                            .text_size(tokens::text_sm())
                            .text_color(tokens::text()),
                    ),
                )
        });
        let actions = Some(
            h_flex()
                .gap(px(6.))
                .child(
                    chrome::button("assets-import", t!("wavey-assets-import"), false)
                        .on_click(cx.listener(|shell, _, _, cx| shell.choose_project_import(cx))),
                )
                .child(
                    chrome::button("assets-import-roblox", t!("wavey-assets-roblox"), false)
                        .on_click(cx.listener(|shell, _, window, cx| shell.open_roblox_import(window, cx))),
                )
                .when(in_project, |this| {
                    this.child(
                        chrome::button("assets-open-folder", t!("wavey-assets-open-folder"), false)
                            .on_click(cx.listener(|shell, _, _, cx| shell.open_project_folder(cx))),
                    )
                }),
        );
        let filter = (source == Source::Project).then(|| self.asset_filter_menu(cx));
        let query = self.asset_query_text(cx);
        let manager = &self.asset_manager;
        let (rows, status): (Vec<&AssetRow>, Option<(String, bool)>) = match source {
            Source::Project => match &manager.project_load {
                Load::Idle | Load::Loading => (
                    Vec::new(),
                    Some((t!("assetmanager-project-loading").to_owned(), false)),
                ),
                Load::Failed(err) => (Vec::new(), Some((err.clone(), true))),
                Load::Ready => {
                    let empty = self.shown_files(&query).is_empty();
                    let status = empty.then(|| {
                        if manager.project.is_empty() {
                            (t!("assetmanager-project-empty").to_owned(), false)
                        } else {
                            (t!("assetmanager-no-match", query = query.trim()), false)
                        }
                    });
                    (Vec::new(), status)
                }
            },
            Source::Place => {
                let rows = matching(&manager.place, &query);
                let status = rows.is_empty().then(|| {
                    if manager.place.is_empty() {
                        (t!("assetmanager-place-empty").to_owned(), false)
                    } else {
                        (t!("assetmanager-no-match", query = query.trim()), false)
                    }
                });
                (rows, status)
            }
        };
        let import_strip = self
            .asset_manager
            .import
            .clone()
            .filter(|_| source == Source::Project)
            .map(|job| {
                let (text, fraction) = job.describe();
                let cancelling = job.cancel.load(std::sync::atomic::Ordering::Relaxed);
                v_flex()
                    .gap(px(4.))
                    .px(px(8.))
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .items_center()
                            .child(
                                cell(text, true)
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(tokens::text_xs()),
                            )
                            .child(
                                div()
                                    .id("assets-import-cancel")
                                    .flex_none()
                                    .px(px(6.))
                                    .text_size(tokens::text_sm())
                                    .rounded(tokens::radius_tiny())
                                    .text_color(tokens::accent_line())
                                    .when(!cancelling, |this| {
                                        this.cursor_pointer()
                                            .hover(|this| {
                                                tokens::hover_fx(this).bg(tokens::hover())
                                            })
                                            .on_click(cx.listener(|shell, _, _, cx| {
                                                shell.cancel_project_import(cx)
                                            }))
                                    })
                                    .child(if cancelling {
                                        t!("assetmanager-import-cancelling")
                                    } else {
                                        t!("assetmanager-import-cancel")
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(4.))
                            .rounded(px(2.))
                            .bg(tokens::border())
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(fraction))
                                    .rounded(px(2.))
                                    .bg(tokens::accent_line()),
                            ),
                    )
            });
        let count = match source {
            Source::Place => rows.len(),
            Source::Project => self.shown_files(&query).len(),
        };
        let list_query = query.clone();
        let body = v_flex()
            .size_full()
            .p(px(10.))
            .gap(px(8.))
            .child(tabs)
            .children(actions)
            .child(h_flex().gap(px(6.)).children(field).children(filter))
            .children(import_strip)
            .map(|this| match status {
                Some((text, error)) => this.child(
                    div()
                        .px(px(8.))
                        .whitespace_normal()
                        .text_size(tokens::text_sm())
                        .text_color(if error {
                            tokens::text_error()
                        } else {
                            tokens::text2()
                        })
                        .child(text),
                ),
                // Only the rows on screen are built, and only theirs get
                // previews: a project with thousands of files opens at once.
                None => this.child(
                    uniform_list(
                        "assets-list",
                        count,
                        cx.processor(move |shell, range: std::ops::Range<usize>, _, cx| {
                            shell.asset_list_rows(source, &list_query, range, cx)
                        }),
                    )
                    .flex_1()
                    .min_h_0(),
                ),
            })
            .into_any_element();
        (Some(overflow.into_any_element()), Some(body))
    }

    /// The Project tab's Filter menu: one kind, problems only, unused only.
    fn asset_filter_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.asset_manager.filter;
        let mut items = vec![menu::item(t!("wavey-assets-filter-all"))
            .checked(current.kind.is_none())
            .on_click(move |shell, cx| {
                shell.set_asset_filter(Filter { kind: None, ..current }, cx)
            })];
        for kind in wavey_project::Kind::ALL {
            items.push(
                menu::item(kind_label(kind.name()))
                    .checked(current.kind == Some(kind))
                    .on_click(move |shell, cx| {
                        shell.set_asset_filter(Filter { kind: Some(kind), ..current }, cx)
                    }),
            );
        }
        items.push(menu::separator());
        items.push(
            menu::item(t!("wavey-assets-filter-problems"))
                .checked(current.problems)
                .on_click(move |shell, cx| {
                    shell.set_asset_filter(Filter { problems: !current.problems, ..current }, cx)
                }),
        );
        items.push(
            menu::item(t!("wavey-assets-filter-unused"))
                .checked(current.unused)
                .on_click(move |shell, cx| {
                    shell.set_asset_filter(Filter { unused: !current.unused, ..current }, cx)
                }),
        );
        let active = current != Filter::default();
        menu::dropdown(
            self,
            MenuId::AssetFilter,
            chrome::Trigger::new(chrome::icon_button(
                "assets-filter",
                if active { IconName::FunnelPlus } else { IconName::Funnel },
                t!("wavey-assets-filter"),
            )),
            items,
            cx,
        )
        .into_any_element()
    }

    /// The rows of `range` in the list `source` shows, asking for their
    /// previews.
    fn asset_list_rows(
        &mut self,
        source: Source,
        query: &str,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (keys, rows) = match source {
            Source::Place => {
                let rows: Vec<AssetRow> = matching(&self.asset_manager.place, query)
                    .into_iter()
                    .skip(range.start)
                    .take(range.len())
                    .cloned()
                    .collect();
                let keys = rows.iter().map(|row| PreviewKey::Id(row.id)).collect();
                let start = range.start;
                (
                    keys,
                    rows.iter()
                        .enumerate()
                        .map(|(i, row)| self.place_row(start + i, row, cx))
                        .collect(),
                )
            }
            Source::Project => {
                let keys = self
                    .shown_files(query)
                    .into_iter()
                    .skip(range.start)
                    .take(range.len())
                    .filter(|row| {
                        use wavey_project::Kind;
                        matches!(row.kind, Kind::Texture | Kind::Mesh | Kind::Model)
                    })
                    .map(|row| PreviewKey::File(row.path.clone()))
                    .collect();
                (keys, self.project_list(query, range, cx))
            }
        };
        self.want_previews(keys, cx);
        rows
    }

    /// A This place row: its preview, name over id, kind and use, and its
    /// menu ("…", or a right-click).
    fn place_row(&self, index: usize, row: &AssetRow, cx: &mut Context<Self>) -> AnyElement {
                let id = row.id;
                let last = tn!(row.users.len(), "assetmanager-instances");
                // Two lines, name over its id, kind and use, so the list
                // reads the same in a narrow side dock as in a wide one.
                h_flex()
                    .id(SharedString::from(format!("assets-row-{id}")))
                    .px(px(8.))
                    .py(px(4.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(tokens::radius_tiny())
                    .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                    .cursor_pointer()
                    .tooltip(|window, cx| {
                        tooltip::text(t!("assetmanager-select-users"), window, cx)
                    })
                    .on_click(cx.listener(move |shell, _, _, cx| shell.select_asset_users(id, cx)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |shell, _, _, cx| {
                            shell.open_menu = Some(MenuId::AssetPlaceRow(index));
                            shell.menu_nav.cursor = None;
                            cx.notify();
                        }),
                    )
                    .on_drag(
                        crate::shell::asset_drop::DraggedAsset {
                            uri: format!("rbxassetid://{id}"),
                            kind: row.kind.clone(),
                            label: SharedString::from(row.name.clone()),
                        },
                        |asset, _, _, cx| cx.new(|_| asset.clone()),
                    )
                    .child(preview_tile(
                        self.asset_previews.get(&PreviewKey::Id(id)),
                        match row.kind.as_str() {
                            "Mesh" => "box",
                            "Audio" => "music",
                            "Animation" => "person-standing",
                            "Video" => "film",
                            "Font" => "type",
                            _ => "image",
                        },
                    ))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(cell(row.name.clone(), true).text_size(tokens::text_sm()))
                            .child(
                                cell(
                                    format!(
                                        "{id} \u{00b7} {} \u{00b7} {last}",
                                        kind_label(&row.kind)
                                    ),
                                    false,
                                )
                                .text_size(tokens::text_xs()),
                            ),
                    )
                    .child(self.place_row_menu(index, id, cx))
                    .into_any_element()
            }

    /// The "…" menu of the `index`-th This place row: Select Users, and
    /// Save into project › one row per folder of the project's `assets/`.
    fn place_row_menu(&self, index: usize, id: u64, cx: &mut Context<Self>) -> impl IntoElement + 'static {
        let menu = MenuId::AssetPlaceRow(index);
        // Read from disk only while this row's menu is open.
        let folders = if self.open_menu == Some(menu) {
            super::roblox::asset_folders(wavey_project::Project::find(&self.path).as_deref())
        } else {
            Vec::new()
        };
        let targets = folders
            .into_iter()
            .map(|folder| {
                menu::item(folder.clone()).on_click(move |shell, cx| {
                    shell.save_roblox_asset(id, folder.clone(), true, cx)
                })
            })
            .collect();
        let items = vec![
            menu::item(t!("assetmanager-select-users"))
                .on_click(move |shell, cx| shell.select_asset_users(id, cx)),
            menu::submenu(t!("wavey-assets-save-into-project"), targets),
        ];
        menu::dropdown_at(
            self,
            menu,
            chrome::Trigger::new(chrome::icon_button(
                ("assets-place-more", index),
                IconName::Ellipsis,
                t!("assetmanager-more"),
            )),
            items,
            Anchor::TopRight,
            cx,
        )
    }

    /// wavey: the Project tab's rows: file name over kind, folder and any
    /// problem, with Copy (its `wavey://` reference) and, for a model,
    /// Insert.
    fn project_list(
        &self,
        query: &str,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let button = |id: String, label: &'static str| {
            div()
                .id(SharedString::from(id))
                .flex_none()
                .px(px(6.))
                .text_size(tokens::text_sm())
                .rounded(tokens::radius_tiny())
                .cursor_pointer()
                .text_color(tokens::accent_line())
                .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                .child(label)
        };
        self.shown_files(query)
            .into_iter()
            .enumerate()
            .skip(range.start)
            .take(range.len())
            .map(|(index, row)| {
                let (folder, name) = row.path.rsplit_once('/').unwrap_or(("", &row.path));
                let mut detail = vec![kind_label(row.kind.name()).to_owned()];
                if !row.facts.is_empty() {
                    detail.push(row.facts.clone());
                }
                if !folder.is_empty() {
                    detail.push(folder.to_owned());
                }
                let problem = status_label(row.status);
                let renaming = self
                    .asset_manager
                    .renaming
                    .as_ref()
                    .filter(|(path, _)| *path == row.path)
                    .map(|(_, input)| input.clone());
                let copy_guid = row.guid.clone();
                let copy = button(format!("assets-copy-{}", row.guid), t!("assetmanager-copy"))
                    .tooltip(|window, cx| tooltip::text(t!("assetmanager-copy-tip"), window, cx))
                    .on_click(
                        cx.listener(move |shell, _, _, cx| shell.copy_project_link(&copy_guid, cx)),
                    );
                let insert = (row.kind == wavey_project::Kind::Model
                    && row.status == wavey_project::meta::Status::Ok)
                    .then(|| {
                        let (guid, path) = (row.guid.clone(), row.path.clone());
                        button(
                            format!("assets-place-{}", row.guid),
                            t!("assetmanager-insert"),
                        )
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            shell.insert_project_model(guid.clone(), path.clone(), cx)
                        }))
                    });
                let retry = matches!(
                    row.status,
                    wavey_project::meta::Status::ImportFailed
                        | wavey_project::meta::Status::PendingImport
                        | wavey_project::meta::Status::Stale
                )
                .then(|| {
                    let path = row.path.clone();
                    button(
                        format!("assets-retry-{}", row.guid),
                        t!("assetmanager-retry"),
                    )
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.retry_project_file(path.clone(), cx)
                    }))
                });
                let tip = match &row.message {
                    Some(message) => format!("{message}\n{}", row.details),
                    None => row.details.clone(),
                };
                let thumb = preview_tile(
                    self.asset_previews.get(&PreviewKey::File(row.path.clone())),
                    kind_icon(row.kind),
                );
                h_flex()
                    .id(SharedString::from(format!("assets-file-{}", row.guid)))
                    .px(px(8.))
                    .py(px(4.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(tokens::radius_tiny())
                    .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                    .tooltip(move |window, cx| tooltip::text(tip.clone(), window, cx))
                    .on_drag(
                        crate::shell::asset_drop::DraggedAsset {
                            uri: wavey_assets::project::uri(&row.guid, None),
                            kind: crate::shell::asset_drop::kind_name(row.kind).to_owned(),
                            label: SharedString::from(name.to_owned()),
                        },
                        |asset, _, _, cx| cx.new(|_| asset.clone()),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |shell, _, _, cx| {
                            shell.open_menu = Some(MenuId::AssetRow(index));
                            shell.menu_nav.cursor = None;
                            cx.notify();
                        }),
                    )
                    .child(thumb)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(match renaming {
                                Some(input) => div()
                                    .on_key_down(cx.listener(
                                        |shell, event: &KeyDownEvent, _, cx| {
                                            if event.keystroke.key == "escape" {
                                                shell.cancel_asset_rename(cx);
                                                cx.stop_propagation();
                                            }
                                        },
                                    ))
                                    .child(Input::new(&input).text_size(tokens::text_sm()))
                                    .into_any_element(),
                                None => cell(name.to_owned(), true)
                                    .text_size(tokens::text_sm())
                                    .into_any_element(),
                            })
                            .child(
                                h_flex()
                                    .gap(px(4.))
                                    .min_w_0()
                                    .child(
                                        cell(detail.join(" \u{00b7} "), false)
                                            .text_size(tokens::text_xs()),
                                    )
                                    .when_some(problem, |this, (label, error)| {
                                        this.child(
                                            div()
                                                .flex_none()
                                                .text_size(tokens::text_xs())
                                                .text_color(if error {
                                                    tokens::text_error()
                                                } else {
                                                    tokens::text3()
                                                })
                                                .child(label),
                                        )
                                    }),
                            ),
                    )
                    .children(insert)
                    .children(retry)
                    .child(copy)
                    .child(self.asset_row_menu(index, row, cx))
                    .into_any_element()
            })
            .collect()
    }

    /// The "…" menu of the `index`-th project row (also its right-click).
    fn asset_row_menu(
        &self,
        index: usize,
        row: &super::ProjectRow,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + 'static {
        use wavey_project::meta::Include;
        let path = row.path.clone();
        let p = move || path.clone();
        let guid = row.guid.clone();
        let mut items = vec![
            menu::item(t!("assetmanager-rename")).on_click({
                let p = p.clone();
                move |shell, cx| shell.request_asset_rename(p(), cx)
            }),
            menu::item(t!("assetmanager-move")).on_click({
                let p = p.clone();
                move |shell, cx| shell.move_asset(p(), cx)
            }),
            menu::item(t!("assetmanager-duplicate")).on_click({
                let p = p.clone();
                move |shell, cx| shell.duplicate_asset(p(), cx)
            }),
            menu::item(t!("assetmanager-replace")).on_click({
                let p = p.clone();
                move |shell, cx| shell.replace_asset(p(), cx)
            }),
            menu::item(t!("assetmanager-delete"))
                .icon(IconName::Trash)
                .on_click({
                    let p = p.clone();
                    move |shell, cx| shell.delete_asset(p(), cx)
                }),
            menu::separator(),
            menu::item(t!("assetmanager-reimport")).on_click({
                let p = p.clone();
                move |shell, cx| shell.retry_project_file(p(), cx)
            }),
            menu::item(t!("assetmanager-copy-tip")).on_click({
                let guid = guid.clone();
                move |shell, cx| shell.copy_project_link(&guid, cx)
            }),
            menu::item(t!("assetmanager-select-users"))
                .on_click(move |shell, cx| shell.select_project_asset_users(&guid, cx)),
            menu::item(t!("assetmanager-copy-path")).on_click({
                let p = p.clone();
                move |shell, cx| shell.copy_asset_path(p(), cx)
            }),
            menu::item(t!("assetmanager-reveal")).on_click({
                let p = p.clone();
                move |shell, cx| shell.reveal_asset(p(), cx)
            }),
            menu::separator(),
        ];
        for (include, label) in [
            (Include::Auto, t!("assetmanager-include-auto")),
            (Include::Always, t!("assetmanager-include-always")),
            (Include::Never, t!("assetmanager-include-never")),
        ] {
            let p = p.clone();
            items.push(
                menu::item(label)
                    .checked(row.include == include)
                    .on_click(move |shell, cx| shell.set_asset_include(p(), include, cx)),
            );
        }
        let exposed = row.expose_source;
        items.push(
            menu::item(t!("assetmanager-expose-source"))
                .checked(exposed)
                .on_click(move |shell, cx| shell.set_asset_exposed(p(), !exposed, cx)),
        );
        menu::dropdown_at(
            self,
            MenuId::AssetRow(index),
            chrome::Trigger::new(chrome::icon_button(
                ("assets-more", index),
                IconName::Ellipsis,
                t!("assetmanager-more"),
            )),
            items,
            Anchor::TopRight,
            cx,
        )
    }
}

/// A row's 32px square: its preview, else `icon`.
pub(crate) fn preview_tile(
    picture: Option<&crate::shell::asset_previews::Picture>,
    icon: &'static str,
) -> Div {
    div()
        .flex_none()
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius_tiny())
        .bg(tokens::tile())
        .text_color(tokens::text3())
        .map(|this| match picture {
            Some(picture) => this.child(picture.element(32.)),
            None => this.child(ui::icon(icon, 14.)),
        })
}

/// The icon a project row without a thumbnail shows.
fn kind_icon(kind: wavey_project::Kind) -> &'static str {
    use wavey_project::Kind;
    match kind {
        Kind::Texture => "image",
        Kind::Audio => "music",
        Kind::Font => "type",
        Kind::Mesh | Kind::Model => "box",
        Kind::Script => "code",
        Kind::Text => "file-text",
        Kind::Scene => "map",
        _ => "file",
    }
}
