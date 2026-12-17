//! wavey: the list under a focused Content field (TextureId, MeshId,
//! Image, SoundId…): a search box over the project's files and the place's
//! assets of the field's kind, each with its preview; a click writes its
//! reference into the property.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::asset_manager::{kind_of, place_assets};
use super::asset_previews::PreviewKey;
use super::Shell;
use crate::tokens;

/// Rows listed at most: the search narrows the rest.
const MAX_ROWS: usize = 60;

#[derive(Clone)]
pub(crate) struct Choice {
    pub(crate) name: String,
    /// `project/folder` or the asset id, under the name.
    pub(crate) detail: String,
    pub(crate) uri: String,
    pub(crate) preview: PreviewKey,
}

pub(crate) struct ContentPicker {
    /// The property it is open for.
    row: String,
    search: Entity<InputState>,
    choices: Vec<Choice>,
    _search_changed: Subscription,
}

/// The project kind a Content property takes, from its name the way the
/// Asset Manager groups them.
fn project_kind(property: &str) -> wavey_project::Kind {
    use wavey_project::Kind;
    match kind_of(property) {
        "Mesh" => Kind::Mesh,
        "Audio" => Kind::Audio,
        "Animation" => Kind::Animation,
        "Video" => Kind::Video,
        "Font" => Kind::Font,
        _ => Kind::Texture,
    }
}

/// Whether property `name` names an asset the picker can list: an image,
/// a mesh, a sound, an animation or a video (`VideoFrame.Video`), as a
/// `…Id` string or a `…Content`.
pub(super) fn takes_asset(name: &str) -> bool {
    let base = name.strip_suffix("Content").unwrap_or(name);
    super::image_size::is_image_property(name)
        || matches!(base, "MeshId" | "Mesh" | "SoundId" | "Sound" | "AnimationId" | "Animation" | "Video")
}

/// `choices` whose name or detail holds every word of `query`.
pub(crate) fn matching<'a>(choices: &'a [Choice], query: &str) -> Vec<&'a Choice> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    choices
        .iter()
        .filter(|choice| {
            let text = format!("{} {}", choice.name, choice.detail).to_lowercase();
            words.iter().all(|word| text.contains(word))
        })
        .collect()
}

impl Shell {
    /// The picker for Content row `row`, given its URI `field`: opened
    /// when the field takes focus, closed once neither it nor the search
    /// has it. `None` while closed.
    pub(super) fn content_picker(
        &mut self,
        row: &str,
        field: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let field_focused = field.read(cx).focus_handle(cx).is_focused(window);
        let open = self.content_picker.as_ref().is_some_and(|p| p.row == row);
        if !open {
            if !field_focused {
                return None;
            }
            self.open_content_picker(row, window, cx);
        }
        let picker = self.content_picker.as_ref()?;
        if !field_focused && !picker.search.read(cx).focus_handle(cx).is_focused(window) {
            self.content_picker = None;
            return None;
        }
        let query = picker.search.read(cx).value().to_string();
        let shown: Vec<Choice> = matching(&picker.choices, &query)
            .into_iter()
            .take(MAX_ROWS)
            .cloned()
            .collect();
        let search = picker.search.clone();
        let empty = picker.choices.is_empty();
        let paints = project_kind(row) == wavey_project::Kind::Texture;
        self.want_previews(shown.iter().map(|c| c.preview.clone()).collect(), cx);
        let rows: Vec<AnyElement> = shown
            .into_iter()
            .enumerate()
            .map(|(index, choice)| {
                let icon = match choice.preview {
                    PreviewKey::File(_) => "file",
                    PreviewKey::Id(_) => "image",
                };
                let tile = super::asset_manager::view::preview_tile(
                    self.asset_previews.get(&choice.preview),
                    icon,
                );
                let (name, uri, field) = (row.to_owned(), choice.uri.clone(), field.clone());
                h_flex()
                    .id(("content-choice", index))
                    .px(px(6.))
                    .py(px(3.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(tokens::radius_tiny())
                    .cursor_pointer()
                    .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                    // Down, not click: the field loses focus on the way up
                    // and the list would be gone.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |shell, _, window, cx| {
                            shell.content_picker = None;
                            // The field commits what it holds on blur: it
                            // has to hold the pick, not the old value.
                            field.update(cx, |state, cx| state.set_value(uri.clone(), window, cx));
                            shell.commit_row(&name, &uri, cx);
                            window.blur(cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(tile)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(tokens::text_sm())
                                    .text_color(tokens::text())
                                    .child(choice.name),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(tokens::text_xs())
                                    .text_color(tokens::text3())
                                    .child(choice.detail),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        let note = |text: String| {
            div()
                .px(px(6.))
                .py(px(4.))
                .text_size(tokens::text_xs())
                .text_color(tokens::text3())
                .child(text)
        };
        let nothing = rows.is_empty();
        let surface = v_flex()
            .id("content-picker")
            .w(px(280.))
            .max_h(px(320.))
            .p(px(6.))
            .gap(px(4.))
            .rounded(tokens::radius())
            .border_1()
            .border_color(tokens::border())
            .bg(tokens::dock())
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .gap(px(4.))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&search)
                                .text_size(tokens::text_sm())
                                .h(tokens::input_height()),
                        ),
                    )
                    .when(paints, |this| {
                        this.child(
                            super::chrome::button("content-picker-new", t!("wavey-content-picker-new"), false)
                                .h(tokens::input_height())
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|shell, _, window, cx| {
                                        shell.content_picker = None;
                                        window.blur(cx);
                                        shell.paint_new_for_selection(cx);
                                        cx.stop_propagation();
                                    }),
                                ),
                        )
                    }),
            )
            .child(
                v_flex()
                    .id("content-picker-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .when(nothing, |this| {
                this.child(note(if empty {
                    t!("wavey-content-picker-empty").to_owned()
                } else {
                    t!("assetmanager-no-match", query = query.trim())
                }))
            });
        Some(
            div()
                .absolute()
                .top_full()
                .left_0()
                .child(deferred(anchored().snap_to_window_with_margin(px(8.)).child(surface)))
                .into_any_element(),
        )
    }

    fn open_content_picker(&mut self, row: &str, window: &mut Window, cx: &mut Context<Self>) {
        let kind = project_kind(row);
        let mut choices: Vec<Choice> = super::asset_manager::matching_files(&self.asset_manager.project, "")
            .into_iter()
            .filter(|file| file.kind == kind && file.status == wavey_project::meta::Status::Ok)
            .map(|file| {
                let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
                Choice {
                    name: name.to_owned(),
                    detail: folder.to_owned(),
                    uri: wavey_assets::project::uri(&file.guid, None),
                    preview: PreviewKey::File(file.path.clone()),
                }
            })
            .collect();
        // The ids this place already uses for the same kind of property.
        let wanted = kind_of(row);
        choices.extend(
            place_assets(&self.dom)
                .into_iter()
                .filter(|asset| asset.kind == wanted)
                .map(|asset| Choice {
                    detail: format!("rbxassetid://{}", asset.id),
                    uri: format!("rbxassetid://{}", asset.id),
                    preview: PreviewKey::Id(asset.id),
                    name: asset.name,
                }),
        );
        // The project's files may not be read yet: read them for next time.
        if self.asset_manager.project_load != super::asset_manager::Load::Ready {
            self.refresh_project_files(cx);
        }
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("assetmanager-search"))
        });
        let changed = cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.content_picker = Some(ContentPicker {
            row: row.to_owned(),
            search,
            choices,
            _search_changed: changed,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{matching, project_kind, Choice, PreviewKey};

    #[test]
    fn a_field_lists_its_own_kind_and_the_search_narrows_it() {
        assert_eq!(project_kind("MeshId"), wavey_project::Kind::Mesh);
        assert_eq!(project_kind("TextureID"), wavey_project::Kind::Texture);
        assert_eq!(project_kind("Image"), wavey_project::Kind::Texture);
        assert_eq!(project_kind("SoundId"), wavey_project::Kind::Audio);
        assert_eq!(project_kind("Video"), wavey_project::Kind::Video);
        for name in ["Image", "TextureID", "MeshId", "MeshContent", "SoundId", "Video", "VideoContent"] {
            assert!(super::takes_asset(name), "{name}");
        }
        assert!(!super::takes_asset("Name"));
        let choice = |name: &str, detail: &str| Choice {
            name: name.into(),
            detail: detail.into(),
            uri: String::new(),
            preview: PreviewKey::Id(1),
        };
        let choices = [choice("Brick.png", "assets/walls"), choice("Grass.png", "assets")];
        assert_eq!(matching(&choices, "").len(), 2);
        let hits = matching(&choices, "WALL brick");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "Brick.png");
    }
}
