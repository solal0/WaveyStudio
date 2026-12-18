//! wavey: the Build page: what a Game Build is called and looks like, kept
//! in the project's `wavey.project.json` (spec §5.4) rather than the place:
//! the game's name (its window title), its program's name, its icon, its
//! `gameId` and version, and the multiplayer and voice chat choices the
//! game will need once those exist (M7; saved now, read by nothing yet).

use std::path::{Path, PathBuf};

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::h_flex;
use gpui_kit::*;
use serde_json::{json, Value};
use wavey_project::manifest::Manifest;

use crate::launcher::ui::{self, Weight};

use super::super::settings_window::kit;
use super::view::row;
use super::{tokens, GameSettingsWindow};

/// The page's text fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Text {
    Title,
    Exe,
    GameId,
    Version,
    Publisher,
    Icon,
    MaxPlayers,
}

impl Text {
    pub(super) const ALL: [Text; 7] = [
        Text::Title,
        Text::Exe,
        Text::GameId,
        Text::Version,
        Text::Publisher,
        Text::Icon,
        Text::MaxPlayers,
    ];

    fn label(self) -> &'static str {
        match self {
            Text::Title => t!("wavey-gs-build-title"),
            Text::Exe => t!("wavey-gs-build-exe"),
            Text::GameId => t!("wavey-gs-build-game-id"),
            Text::Version => t!("wavey-gs-build-version"),
            Text::Publisher => t!("wavey-gs-build-publisher"),
            Text::Icon => t!("wavey-gs-build-icon"),
            Text::MaxPlayers => t!("wavey-gs-build-max-players"),
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Text::Title => t!("wavey-gs-build-title-describe"),
            Text::Exe => t!("wavey-gs-build-exe-describe"),
            Text::GameId => t!("wavey-gs-build-game-id-describe"),
            Text::Version => t!("wavey-gs-build-version-describe"),
            Text::Publisher => t!("wavey-gs-build-publisher-describe"),
            Text::Icon => t!("wavey-gs-build-icon-describe"),
            Text::MaxPlayers => t!("wavey-gs-build-max-players-describe"),
        }
    }

    pub(super) fn get(self, m: &Manifest) -> String {
        match self {
            Text::Title => m.identity.title.clone(),
            Text::Exe => m.builds["release"]["output"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            Text::GameId => m.game_id.clone(),
            Text::Version => m.version.clone(),
            Text::Publisher => m.identity.publisher.clone(),
            Text::Icon => m.identity.icon.clone(),
            Text::MaxPlayers => m.capabilities["network"]["maxPlayers"]
                .as_u64()
                .map(|n| n.to_string())
                .unwrap_or_default(),
        }
    }

    /// Writes `text` in; an error when it can't be this field's value.
    pub(super) fn set(self, m: &mut Manifest, text: &str) -> Result<(), String> {
        let text = text.trim();
        match self {
            Text::Title => m.identity.title = text.to_owned(),
            // Both profiles: a Build and a Build Release make the same program.
            Text::Exe => {
                for profile in ["development", "release"] {
                    let output = object(object(&mut m.builds, profile), "output");
                    match text {
                        "" => output.as_object_mut().map(|o| o.remove("name")),
                        name => output.as_object_mut().map(|o| o.insert("name".into(), json!(name))),
                    };
                }
            }
            Text::GameId => {
                if text.is_empty() || text.contains(char::is_whitespace) {
                    return Err(t!("wavey-gs-build-game-id-bad").to_owned());
                }
                m.game_id = text.to_owned();
            }
            Text::Version => m.version = text.to_owned(),
            Text::Publisher => m.identity.publisher = text.to_owned(),
            Text::Icon => m.identity.icon = text.replace('\\', "/"),
            Text::MaxPlayers => {
                let network = object(&mut m.capabilities, "network");
                match text {
                    "" => {
                        network.as_object_mut().map(|o| o.remove("maxPlayers"));
                    }
                    n => {
                        let n: u32 = n
                            .parse()
                            .ok()
                            .filter(|&n| n >= 1)
                            .ok_or_else(|| t!("wavey-gs-build-max-players-bad").to_owned())?;
                        network["maxPlayers"] = json!(n);
                    }
                }
            }
        }
        Ok(())
    }
}

/// The page's on/off choices, under `capabilities`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Flag {
    Multiplayer,
    VoiceChat,
    HideRobloxUi,
    HideRobloxAssets,
    /// wavey: Roblox content's terms box.
    RobloxTerms,
}

impl Flag {
    /// (section, key) under `capabilities`.
    fn key(self) -> (&'static str, &'static str) {
        match self {
            Flag::Multiplayer => ("network", "multiplayer"),
            Flag::VoiceChat => ("network", "voiceChat"),
            Flag::HideRobloxUi => ("ui", "hideRobloxDefaults"),
            Flag::HideRobloxAssets => ("roblox", "hideAssets"),
            Flag::RobloxTerms => ("roblox", "termsAccepted"),
        }
    }

    pub(super) fn get(self, m: &Manifest) -> bool {
        let (section, key) = self.key();
        m.capabilities[section][key].as_bool() == Some(true)
    }

    pub(super) fn set(self, m: &mut Manifest, on: bool) {
        let (section, key) = self.key();
        object(&mut m.capabilities, section)[key] = json!(on);
    }
}

/// `value[key]`, made an object first when it is anything else.
fn object<'a>(value: &'a mut Value, key: &str) -> &'a mut Value {
    if !value.is_object() {
        *value = json!({});
    }
    let slot = &mut value[key];
    if !slot.is_object() {
        *slot = json!({});
    }
    slot
}

/// The project's manifest as saved and as edited.
pub(super) struct ProjectDraft {
    path: PathBuf,
    saved: Manifest,
    pub(super) edit: Manifest,
}

impl ProjectDraft {
    /// The manifest of the project `place` is in; `None` outside one.
    pub(super) fn load(place: &Path) -> Option<ProjectDraft> {
        let root = wavey_project::Project::find(place)?;
        let path = root.join(wavey_project::MANIFEST);
        let saved = Manifest::load(&path).ok()?;
        Some(ProjectDraft {
            path,
            edit: saved.clone(),
            saved,
        })
    }

    pub(super) fn root(&self) -> &Path {
        self.path.parent().unwrap_or(&self.path)
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.saved != self.edit
    }

    pub(super) fn is_edited(&self, text: Text) -> bool {
        text.get(&self.saved) != text.get(&self.edit)
    }

    pub(super) fn revert(&mut self) {
        self.edit = self.saved.clone();
    }

    /// Writes the edits to `wavey.project.json`. A changed `gameId` keeps
    /// the old one in `previousGameIds` (spec §5.4) unless it was a new
    /// project's placeholder, which no player's saves can use yet.
    pub(super) fn save(&mut self) -> Result<(), String> {
        let old = &self.saved.game_id;
        if *old != self.edit.game_id
            && !old.starts_with("local.")
            && !self.edit.previous_game_ids.contains(old)
        {
            self.edit.previous_game_ids.push(old.clone());
        }
        self.edit.save(&self.path).map_err(|e| e.to_string())?;
        self.saved = self.edit.clone();
        wavey_assets::set_hide_roblox(self.saved.hides_roblox_assets());
        Ok(())
    }
}

impl GameSettingsWindow {
    /// A text box per [`Text`], wired to the project draft.
    pub(super) fn make_project_inputs(
        window: &mut Window,
        subscriptions: &mut Vec<Subscription>,
        cx: &mut Context<Self>,
    ) -> Vec<(Text, Entity<InputState>)> {
        Text::ALL
            .into_iter()
            .map(|text| {
                let input = cx.new(|cx| InputState::new(window, cx));
                subscriptions.push(cx.subscribe(&input, move |this, input, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        let value = input.read(cx).value().to_string();
                        this.on_project_input(text, &value, cx);
                    }
                }));
                (text, input)
            })
            .collect()
    }

    fn on_project_input(&mut self, text: Text, value: &str, cx: &mut Context<Self>) {
        let Some(project) = &mut self.project else {
            return;
        };
        match text.set(&mut project.edit, value) {
            Ok(()) => {
                self.project_invalid.retain(|(t, _)| *t != text);
            }
            Err(why) => {
                self.project_invalid.retain(|(t, _)| *t != text);
                self.project_invalid.push((text, why));
            }
        }
        self.notice = None;
        cx.notify();
    }

    /// Fills the project's boxes from the draft; called from render.
    pub(super) fn reseed_project_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = &self.project else {
            return;
        };
        let values: Vec<_> = self
            .project_inputs
            .iter()
            .map(|(text, input)| (input.clone(), text.get(&project.edit)))
            .collect();
        for (input, value) in values {
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        }
        self.project_invalid.clear();
    }

    fn project_box(&self, text: Text, width: f32) -> AnyElement {
        let Some((_, input)) = self.project_inputs.iter().find(|(t, _)| *t == text) else {
            return div().into_any_element();
        };
        div()
            .w(px(width))
            .h(px(28.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(5.))
            .border_1()
            .border_color(tokens::border2())
            .bg(tokens::field_select())
            .child(Input::new(input).appearance(false).text_size(px(12.)))
            .into_any_element()
    }

    /// Picks the icon file; one outside the project is copied into its
    /// `assets/branding/` first, since a build reads only the project.
    fn choose_icon(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.project.as_ref().map(|p| p.root().to_path_buf()) else {
            return;
        };
        let prompt = crate::file_picker::prompt_for_paths(cx, PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("wavey-gs-build-icon-prompt").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else {
                return;
            };
            let Some(picked) = paths.into_iter().next() else {
                return;
            };
            let rel = match picked.strip_prefix(&root) {
                Ok(rel) => Ok(rel.to_path_buf()),
                Err(_) => {
                    let name = picked.file_name().map(PathBuf::from).unwrap_or_default();
                    let rel = Path::new("assets/branding").join(name);
                    std::fs::create_dir_all(root.join("assets/branding"))
                        .and_then(|()| std::fs::copy(&picked, root.join(&rel)))
                        .map(|_| rel)
                        .map_err(|e| e.to_string())
                }
            };
            let _ = this.update(cx, |this, cx| match rel {
                Ok(rel) => {
                    let value = rel.to_string_lossy().replace('\\', "/");
                    this.on_project_input(Text::Icon, &value, cx);
                    this.reseed = true;
                    cx.notify();
                }
                Err(why) => {
                    this.notice = Some(super::Notice {
                        ok: false,
                        text: why,
                    });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The page's rows, or why there are none.
    pub(super) fn build_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(project) = &self.project else {
            return vec![kit::text(12., 16.)
                .text_color(tokens::text2())
                .p(px(14.))
                .child(t!("wavey-gs-build-no-project"))
                .into_any_element()];
        };
        let mut rows = Vec::new();
        for text in Text::ALL {
            let control = match text {
                Text::Icon => h_flex()
                    .gap(px(6.))
                    .items_center()
                    .child(self.project_box(text, 200.))
                    .child(
                        ui::button("gs-icon-choose", t!("wavey-gs-build-icon-choose"), Weight::Secondary, false)
                            .on_click(cx.listener(|this, _, _, cx| this.choose_icon(cx))),
                    )
                    .into_any_element(),
                Text::MaxPlayers => self.project_box(text, 110.),
                _ => self.project_box(text, 260.),
            };
            let error = self
                .project_invalid
                .iter()
                .find(|(t, _)| *t == text)
                .map(|(_, why)| why.clone());
            if text == Text::MaxPlayers {
                rows.push(self.flag_row(project, Flag::Multiplayer, cx));
            }
            rows.push(row(
                text.label(),
                text.describe(),
                project.is_edited(text),
                control,
                error,
            ));
        }
        rows.push(self.flag_row(project, Flag::VoiceChat, cx));
        rows.push(self.flag_row(project, Flag::HideRobloxUi, cx));
        rows.push(self.flag_row(project, Flag::HideRobloxAssets, cx));
        rows
    }

    fn flag_row(&self, project: &ProjectDraft, flag: Flag, cx: &mut Context<Self>) -> AnyElement {
        let on = flag.get(&project.edit);
        let (label, describe, id) = match flag {
            Flag::Multiplayer => (
                t!("wavey-gs-build-multiplayer"),
                t!("wavey-gs-build-multiplayer-describe"),
                "gs-multiplayer",
            ),
            Flag::VoiceChat => (
                t!("wavey-gs-build-voice"),
                t!("wavey-gs-build-voice-describe"),
                "gs-voice",
            ),
            Flag::HideRobloxUi => (
                t!("wavey-gs-build-hide-roblox-ui"),
                t!("wavey-gs-build-hide-roblox-ui-describe"),
                "gs-hide-roblox-ui",
            ),
            Flag::HideRobloxAssets => (
                t!("wavey-gs-build-hide-roblox-assets"),
                t!("wavey-gs-build-hide-roblox-assets-describe"),
                "gs-hide-roblox-assets",
            ),
            Flag::RobloxTerms => (
                t!("wavey-gs-roblox-accept"),
                t!("wavey-gs-roblox-accept-describe"),
                "gs-roblox-terms-flag",
            ),
        };
        row(
            label,
            describe,
            flag.get(&project.saved) != on,
            kit::toggle(
                id,
                on,
                cx.listener(move |this, _, _, cx| {
                    if let Some(project) = &mut this.project {
                        flag.set(&mut project.edit, !on);
                        this.notice = None;
                        cx.notify();
                    }
                }),
            )
            .into_any_element(),
            None,
        )
    }
}

/// The section the page's rows sit in.
pub(super) fn section_line() -> (&'static str, &'static str, &'static str) {
    (
        t!("wavey-gs-build-section"),
        t!("wavey-gs-build-badge"),
        t!("wavey-gs-build-section-line"),
    )
}

#[cfg(test)]
mod tests {
    use super::{Flag, Text};
    use wavey_project::manifest::Manifest;

    fn manifest() -> Manifest {
        Manifest::new("Demo", "scenes/Main.wavey")
    }

    #[test]
    fn the_program_name_goes_to_both_profiles() {
        let mut m = manifest();
        Text::Exe.set(&mut m, "My Game").unwrap();
        assert_eq!(m.builds["development"]["output"]["name"], "My Game");
        assert_eq!(Text::Exe.get(&m), "My Game");
        Text::Exe.set(&mut m, "").unwrap();
        assert_eq!(Text::Exe.get(&m), "");
    }

    #[test]
    fn max_players_takes_a_positive_number_and_flags_toggle() {
        let mut m = manifest();
        assert!(Text::MaxPlayers.set(&mut m, "0").is_err());
        Text::MaxPlayers.set(&mut m, "12").unwrap();
        assert_eq!(Text::MaxPlayers.get(&m), "12");
        assert!(!Flag::VoiceChat.get(&m));
        Flag::VoiceChat.set(&mut m, true);
        assert!(Flag::VoiceChat.get(&m));
    }

    #[test]
    fn a_game_id_has_no_spaces() {
        let mut m = manifest();
        assert!(Text::GameId.set(&mut m, "my game").is_err());
        Text::GameId.set(&mut m, "com.example.game").unwrap();
        assert_eq!(m.game_id, "com.example.game");
    }
}
