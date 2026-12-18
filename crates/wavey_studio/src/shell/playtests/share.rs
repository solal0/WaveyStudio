//! Sharing a recording: Export repro… writes a `.rbxrepro`
//! (`crate::playtests::repro`), Copy bug report puts a Markdown summary on
//! the clipboard, and a repro opened from a file replays read-only here.
//!
//! `RBX_STUDIO_EXPORT_DIR` (see `shell::export`) skips the save dialog and
//! writes the repro into that folder: a screenshot and test aid.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::layout::Panel;
use super::super::Shell;
use crate::command_bar::Feedback;
use crate::launcher::ui::{self, Weight};
use crate::playtests::repro::{self, PlaceMeta};
use crate::playtests::{clock, report, store, EventKind, Recording};
use crate::tokens;

/// Where a repro's own lines go in the Output dock.
const REPRO_SOURCE: &str = "Repro";

/// A shared repro, as the window replaying it keeps it.
pub(in crate::shell) struct ReproView {
    pub(in crate::shell) file: PathBuf,
    pub(in crate::shell) recording: Rc<Recording>,
    pub(in crate::shell) note: String,
    /// Version and place mismatches, said on top of the dock.
    pub(in crate::shell) notes: Vec<String>,
    pub(in crate::shell) editor_version: String,
    pub(in crate::shell) created: u64,
}

/// The Export repro… dialog's state.
pub(in crate::shell) struct ExportDraft {
    recording: Recording,
    /// The place as it is now, binary: what Play ran.
    place: Vec<u8>,
    place_name: String,
    note: Entity<InputState>,
    /// The file's size.
    size: u64,
    lang: usize,
}

impl ExportDraft {
    /// The repro, always with the place in: Wavey links no published place
    /// to look it up by.
    fn pack(&self, note: &str) -> Result<Vec<u8>, String> {
        let created = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        repro::pack(
            &self.recording,
            &self.place,
            PlaceMeta {
                name: self.place_name.clone(),
                universe_id: None,
                place_id: None,
            },
            true,
            note,
            created,
        )
    }
}

/// `file.rbxrepro` for whatever extension `path` had, or none.
fn with_extension(path: &Path) -> PathBuf {
    if repro::is_repro(path) {
        path.to_path_buf()
    } else {
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".{}", repro::EXTENSION));
        PathBuf::from(name)
    }
}

impl Shell {
    pub(super) fn playtests_place_name(&self) -> String {
        let title = self.title.to_string();
        [".rbxlx", ".rbxl", ".rbxm"]
            .iter()
            .find_map(|ext| title.strip_suffix(ext))
            .unwrap_or(&title)
            .to_owned()
    }

    /// The recording behind dock entry `path`: the repro's, or read off disk.
    fn playtests_recording(&self, path: &Path) -> Result<Rc<Recording>, String> {
        match &self.playtests.repro {
            Some(repro) if repro.file == path => Ok(repro.recording.clone()),
            _ => store::load(path).map(Rc::new),
        }
    }

    pub(super) fn playtests_request_export(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.playtests.export_request = Some(path);
        cx.notify();
    }

    /// Builds the Export repro… dialog asked for since the last frame.
    pub(in crate::shell) fn playtests_prepare_export(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = self.playtests.export.as_mut() {
            if crate::i18n::changed(&mut draft.lang) {
                draft.note.update(cx, |state, cx| {
                    state.set_placeholder(t!("playtests2-note-placeholder"), window, cx)
                });
            }
        }
        let Some(path) = self.playtests.export_request.take() else {
            return;
        };
        let recording = match self.playtests_recording(&path) {
            Ok(recording) => (*recording).clone(),
            Err(err) => return self.warn(t!("playtests2-export-failed", error = err), cx),
        };
        self.flush_script_edits(cx);
        let place = match crate::save::Format::Binary.encode(&self.dom) {
            Ok(bytes) => bytes,
            Err(err) => return self.warn(t!("playtests2-export-failed", error = err), cx),
        };
        let note =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("playtests2-note-placeholder")));
        note.update(cx, |state, cx| state.focus(window, cx));
        let mut draft = ExportDraft {
            recording,
            place,
            place_name: self.playtests_place_name(),
            note,
            size: 0,
            lang: crate::i18n::generation(),
        };
        draft.size = draft.pack("").map_or(0, |bytes| bytes.len() as u64);
        self.playtests.export = Some(draft);
        cx.notify();
    }

    fn playtests_export_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.playtests.export.take() else {
            return;
        };
        let note = draft.note.read(cx).value().to_string();
        let bytes = match draft.pack(&note) {
            Ok(bytes) => bytes,
            Err(err) => return self.warn(t!("playtests2-export-failed", error = err), cx),
        };
        cx.notify();
        let file_name = format!(
            "{}.{}",
            draft
                .recording
                .name
                .replace(|c: char| !c.is_alphanumeric() && c != '_', "-")
                .trim_matches('-'),
            repro::EXTENSION
        );
        if let Ok(directory) = std::env::var(super::super::export::EXPORT_DIR_VARIABLE) {
            self.playtests_write_repro(&Path::new(&directory).join(file_name), &bytes, cx);
            return;
        }
        let directory = self
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let picked = crate::file_picker::prompt_for_new_path(cx, &directory, Some(&file_name));
        cx.spawn(async move |this, cx| {
            let Ok(picked) = picked.await else {
                return;
            };
            let _ = this.update(cx, |shell, cx| match picked {
                Ok(Some(path)) => shell.playtests_write_repro(&with_extension(&path), &bytes, cx),
                Ok(None) => {}
                Err(err) => shell.warn(
                    t!("playtests2-export-no-dialog", error = format!("{err:#}")),
                    cx,
                ),
            });
        })
        .detach();
    }

    fn playtests_write_repro(&mut self, path: &Path, bytes: &[u8], cx: &mut Context<Self>) {
        let feedback = match crate::save::write_atomic(path, bytes) {
            Ok(()) => Feedback::Output(t!(
                "playtests2-exported",
                path = path.display(),
                size = repro::size_label(bytes.len() as u64)
            )),
            Err(err) => Feedback::Warning(t!("playtests2-export-write-failed", error = err)),
        };
        self.output.push(REPRO_SOURCE, feedback);
        cx.notify();
    }

    /// Copy bug report: the recording's Markdown summary on the clipboard.
    pub(super) fn playtests_copy_report(&mut self, path: &Path, cx: &mut Context<Self>) {
        let recording = match self.playtests_recording(path) {
            Ok(recording) => recording,
            Err(err) => return self.warn(t!("playtests2-report-failed", error = err), cx),
        };
        let note = match &self.playtests.repro {
            Some(repro) if repro.file == path => repro.note.as_str(),
            _ => "",
        };
        cx.write_to_clipboard(ClipboardItem::new_string(report::bug_report(
            &recording, note,
        )));
        self.output.push(
            REPRO_SOURCE,
            Feedback::Output(t!("playtests2-report-copied", name = recording.name)),
        );
        cx.notify();
    }

    /// File › Open or a drop of a `.rbxrepro`: a window of its own, this one
    /// staying as it is.
    pub(in crate::shell) fn open_repro_window(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        cx.defer(move |cx| {
            if let Err(err) = crate::open_place(&path, cx) {
                let _ = this.update(cx, |shell, cx| shell.warn(err, cx));
            }
        });
    }

    /// Makes this window the replay of `opened`: the dock lists it alone,
    /// shown, with its notes on top, and its recorded lines go to Output.
    pub(in crate::shell) fn playtests_open_repro(
        &mut self,
        opened: repro::Opened,
        cx: &mut Context<Self>,
    ) {
        let recording = Rc::new(opened.recording);
        let name_of = |user: u64| {
            recording
                .players
                .iter()
                .find(|player| player.user == user)
                .map_or_else(
                    || t!("playtests2-player-fallback", user = user),
                    |player| player.name.clone(),
                )
        };
        self.output.push(
            REPRO_SOURCE,
            Feedback::Info(t!(
                "playtests2-replaying",
                name = recording.name,
                file = opened.file.display()
            )),
        );
        for note in &opened.notes {
            self.output
                .push(REPRO_SOURCE, Feedback::Warning(note.clone()));
        }
        for event in &recording.events {
            let at = clock(event.t);
            let line = match event.kind {
                EventKind::Error => Feedback::Error(format!("[{at}] {}", event.label)),
                EventKind::Warning => Feedback::Warning(format!("[{at}] {}", event.label)),
                EventKind::Chat => {
                    Feedback::Output(format!("[{at}] {}: {}", name_of(event.user), event.label))
                }
                EventKind::Mark => Feedback::Info(t!(
                    "playtests2-mark-line",
                    at = at,
                    label = event.label,
                    data = event.data
                )),
                _ => continue,
            };
            self.output.push(REPRO_SOURCE, line);
        }
        self.playtests.repro = Some(ReproView {
            file: opened.file,
            recording,
            note: opened.manifest.note,
            notes: opened.notes,
            editor_version: opened.manifest.editor_version,
            created: opened.manifest.created,
        });
        self.playtests.entries.clear();
        self.playtests.time = 0.0;
        self.set_panel_open(Panel::Playtests, true, cx);
        self.playtests_refresh(cx);
    }

    /// The repro's card on top of the dock: what it is, the sender's note,
    /// mismatches, and Copy bug report.
    pub(super) fn playtests_repro_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let repro = self.playtests.repro.as_ref()?;
        let made = chrono::DateTime::from_timestamp(repro.created as i64, 0)
            .map(|at| {
                at.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        let file = repro
            .file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let path = repro.file.clone();
        Some(
            v_flex()
                .mx_2()
                .p_2()
                .gap_1()
                .rounded(tokens::radius())
                .border_1()
                .border_color(tokens::border())
                .bg(tokens::field_select())
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(ui::icon("bug", 13.).text_color(ui::accent()))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(tokens::text_xs())
                                .text_color(tokens::text())
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t!("playtests2-card-title", file = file)),
                        )
                        .child(
                            ui::icon_button(
                                "playtests-copy-report",
                                "clipboard-copy",
                                t!("playtests2-copy-report"),
                                Weight::Secondary,
                                true,
                            )
                            .on_click(cx.listener(
                                move |shell, _, _, cx| shell.playtests_copy_report(&path, cx),
                            )),
                        ),
                )
                .child(
                    div()
                        .text_size(tokens::text_xs())
                        .text_color(tokens::text2())
                        .child(t!(
                            "playtests2-made-with",
                            version = repro.editor_version,
                            date = made
                        )),
                )
                .when(!repro.note.is_empty(), |card| {
                    card.child(
                        div()
                            .pl_2()
                            .border_l_2()
                            .border_color(tokens::border())
                            .text_size(tokens::text_xs())
                            .text_color(tokens::text())
                            .child(repro.note.clone()),
                    )
                })
                .children(repro.notes.iter().map(|note| {
                    div()
                        .text_size(tokens::text_xs())
                        .text_color(tokens::warning())
                        .child(note.clone())
                }))
                .into_any_element(),
        )
    }

    pub(in crate::shell) fn playtests_export_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let draft = self.playtests.export.as_ref()?;
        let size = draft.size;
        let small = |text: String, color: Rgba| ui::text(12., 18.).text_color(color).child(text);
        let body = v_flex()
            .px(px(20.))
            .pt(px(16.))
            .gap(px(12.))
            .child(
                v_flex()
                    .gap(px(6.))
                    .child(small(t!("playtests2-note-label").into(), tokens::text2()))
                    .child(Input::new(&draft.note)),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .items_start()
                    .p(px(10.))
                    .rounded(px(6.))
                    .bg(tokens::field_select())
                    .child(
                        ui::icon("triangle-alert", 14.)
                            .flex_none()
                            .text_color(tokens::warning()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(small(t!("playtests2-warning-embed").into(), tokens::text())),
                    ),
            )
            .child(small(
                t!(
                    "playtests2-size-line",
                    name = draft.recording.name,
                    duration = clock(draft.recording.duration),
                    size = repro::size_label(size)
                ),
                tokens::text2(),
            ));
        Some(
            ui::dialog(
                480.,
                ui::dialog_glyph("package", ui::accent(), ui::wash()),
                t!("playtests2-dialog-title"),
                t!("playtests2-dialog-describe"),
                Some(body.into_any_element()),
                vec![
                    ui::button(
                        "playtests-export-cancel",
                        t!("playtests2-cancel"),
                        Weight::Secondary,
                        false,
                    )
                    .on_click(cx.listener(|shell, _, _, cx| {
                        shell.playtests.export = None;
                        cx.notify();
                    }))
                    .into_any_element(),
                    ui::button(
                        "playtests-export-save",
                        t!("playtests2-export"),
                        Weight::Primary,
                        false,
                    )
                    .on_click(cx.listener(|shell, _, _, cx| shell.playtests_export_confirm(cx)))
                    .into_any_element(),
                ],
            )
            .into_any_element(),
        )
    }
}
