//! wavey: the Texture Painter's windows: New (size, background, a base
//! image), the project image picker (Open › … › Asset, New's base) and
//! Save › Asset / File (a name, a folder tree, an extension).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::color_picker::{ColorPicker, ColorPickerState};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::{imageops, Rgba as Pixel, RgbaImage};

use super::{color_of, hsla_of, write_image, SIZES};
use crate::launcher::ui::{self, Weight};
use crate::shell::chrome::Trigger;
use crate::shell::menu::{self, MenuId};
use crate::shell::Shell;
use crate::tokens;

/// What a picked image is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Purpose {
    /// A new layer over the active one.
    Place,
    /// The whole document.
    Replace,
    /// New's base image.
    Base,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Background {
    White,
    Black,
    Transparent,
    Color,
}

#[derive(Clone)]
pub(super) struct NewDialog {
    background: Background,
    base: Option<PathBuf>,
}

pub(super) struct SaveDialog {
    /// Into the project (`true`) or anywhere.
    asset: bool,
    roots: Vec<PathBuf>,
    folder: PathBuf,
    expanded: HashSet<PathBuf>,
    extension: &'static str,
}

pub(super) enum Dialog {
    New(NewDialog),
    Pick {
        purpose: Purpose,
        root: PathBuf,
        images: Vec<PathBuf>,
        /// New, to go back to once its base is picked.
        back: Option<NewDialog>,
    },
    Save(SaveDialog),
    /// wavey: the colour picker.
    Color(super::popups::ColorDialog),
    /// wavey: a layer's Properties, by index.
    Layer(usize),
}

/// The dialogs' fields, made once there is a window.
pub(super) struct Inputs {
    pub(super) name: Entity<InputState>,
    width: Entity<InputState>,
    height: Entity<InputState>,
    background: Entity<ColorPickerState>,
    /// wavey: the colour picker's hex field.
    pub(super) hex: Entity<InputState>,
    /// Seeds the fields from the dialog just opened, on the next frame.
    seed: bool,
    _subscriptions: Vec<Subscription>,
}

/// The formats Save › File offers.
const EXTENSIONS: [&str; 6] = ["png", "jpg", "bmp", "tga", "tiff", "webp"];
/// What the picker and the name check count as an image.
const IMAGE_EXTENSIONS: [&str; 9] = [
    "png", "jpg", "jpeg", "bmp", "tga", "tif", "tiff", "webp", "gif",
];
/// The biggest side New makes.
const MAX_SIDE: u32 = 8192;

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Every image under `root`, sorted by path. Blocking.
/// shortcut: walks the whole tree on open; index the project if it lags.
pub(super) fn images_under(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if is_image(&path) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// The tree's visible rows, depth first: each root, then the folders under
/// every expanded one. Hidden (`.`) folders are left out.
pub(super) fn tree_rows(roots: &[PathBuf], expanded: &HashSet<PathBuf>) -> Vec<(PathBuf, usize)> {
    fn walk(
        dir: &Path,
        depth: usize,
        expanded: &HashSet<PathBuf>,
        out: &mut Vec<(PathBuf, usize)>,
    ) {
        out.push((dir.to_path_buf(), depth));
        if !expanded.contains(dir) {
            return;
        }
        let mut children: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .filter(|p| {
                !p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.'))
            })
            .collect();
        children.sort_by_key(|p| p.to_string_lossy().to_lowercase());
        for child in children {
            walk(&child, depth + 1, expanded, out);
        }
    }
    let mut out = Vec::new();
    for root in roots {
        walk(root, 0, expanded, &mut out);
    }
    out
}

/// The image in `folder` that `name` would overwrite: for an asset, any
/// image with that name whatever its extension; for a file, `name.extension`.
pub(super) fn taken(folder: &Path, name: &str, extension: Option<&str>) -> Option<PathBuf> {
    if let Some(extension) = extension {
        let path = folder.join(format!("{name}.{extension}"));
        return path.is_file().then_some(path);
    }
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.is_file()
                && is_image(p)
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case(name))
        })
}

/// A name a file can have on Windows.
pub(super) fn valid_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
}

/// `image` fitted inside `w`×`h` (never enlarged), centred.
pub(super) fn fitted(image: &RgbaImage, w: u32, h: u32) -> (RgbaImage, i64, i64) {
    let (iw, ih) = image.dimensions();
    let fit = (w as f32 / iw.max(1) as f32)
        .min(h as f32 / ih.max(1) as f32)
        .min(1.0);
    let image = if fit < 1.0 {
        let (sw, sh) = (
            ((iw as f32 * fit) as u32).max(1),
            ((ih as f32 * fit) as u32).max(1),
        );
        imageops::resize(image, sw, sh, imageops::FilterType::Triangle)
    } else {
        image.clone()
    };
    let x = (i64::from(w) - i64::from(image.width())) / 2;
    let y = (i64::from(h) - i64::from(image.height())) / 2;
    (image, x, y)
}

/// A `w`×`h` canvas of `fill`, `base` laid over it fitted and centred.
pub(super) fn new_canvas(w: u32, h: u32, fill: [u8; 4], base: Option<&RgbaImage>) -> RgbaImage {
    let mut canvas = RgbaImage::from_pixel(w, h, Pixel(fill));
    if let Some(base) = base {
        let (base, x, y) = fitted(base, w, h);
        imageops::overlay(&mut canvas, &base, x, y);
    }
    canvas
}

fn load(path: &Path) -> Result<RgbaImage, String> {
    image::open(path)
        .map(|i| i.to_rgba8())
        .map_err(|e| e.to_string())
}

/// The folders the file tree starts from: home, then every drive.
fn file_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    roots.extend(
        (b'C'..=b'Z')
            .map(|d| PathBuf::from(format!("{}:\\", d as char)))
            .filter(|p| p.is_dir()),
    );
    roots
}

impl Shell {
    fn project_assets(&self) -> Option<PathBuf> {
        wavey_project::Project::find(&self.path).map(|root| root.join("assets"))
    }

    pub(super) fn open_paint_dialog(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        self.paint.dialog = Some(dialog);
        if let Some(inputs) = self.paint.inputs.as_mut() {
            inputs.seed = true;
        }
        cx.notify();
    }

    pub(super) fn close_texture_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.paint.dialog.take().is_some();
        cx.notify();
        open
    }

    pub(in crate::shell) fn open_new_dialog(&mut self, cx: &mut Context<Self>) {
        let background = if self.paint.transparent {
            Background::Transparent
        } else {
            Background::White
        };
        self.open_paint_dialog(
            Dialog::New(NewDialog {
                background,
                base: None,
            }),
            cx,
        );
    }

    /// The project's images, to pick one for `purpose`.
    pub(super) fn open_asset_picker(&mut self, purpose: Purpose, cx: &mut Context<Self>) {
        let back = match &self.paint.dialog {
            Some(Dialog::New(new)) if purpose == Purpose::Base => Some(new.clone()),
            _ => None,
        };
        if !self.require_project(
            t!("wavey-texture-open-asset-action"),
            move |shell, cx| shell.open_asset_picker(purpose, cx),
            cx,
        ) {
            return;
        }
        let Some(root) = self.project_assets() else {
            return;
        };
        let images = images_under(&root);
        self.paint.dialog = Some(Dialog::Pick {
            purpose,
            root,
            images,
            back,
        });
        cx.notify();
    }

    /// An image file from anywhere, for `purpose`.
    pub(super) fn open_image_file(&mut self, purpose: Purpose, cx: &mut Context<Self>) {
        let prompt = crate::file_picker::prompt_for_paths(cx, PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("wavey-texture-open-prompt").into()),
        });
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = shell.update(cx, |shell, cx| shell.take_image(purpose, path, cx));
        })
        .detach();
    }

    /// Reads `path` off the UI thread, then places or replaces with it.
    pub(super) fn take_image(&mut self, purpose: Purpose, path: PathBuf, cx: &mut Context<Self>) {
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        cx.spawn(async move |shell, cx| {
            let read = cx.background_spawn(async move { load(&path) }).await;
            let _ = shell.update(cx, |shell, cx| match read {
                Ok(image) if purpose == Purpose::Replace => {
                    shell.replace_document(image, cx);
                    shell.paint.layers[0].name = name;
                }
                Ok(image) => shell.place_layer(name, image, cx),
                Err(err) => shell.paint_status(t!("wavey-texture-failed", error = err), cx),
            });
        })
        .detach();
    }

    fn picked(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match self.paint.dialog.take() {
            Some(Dialog::Pick {
                purpose: Purpose::Base,
                back,
                ..
            }) => {
                let mut new = back.unwrap_or(NewDialog {
                    background: Background::White,
                    base: None,
                });
                new.base = Some(path);
                // Back to New, its typed size kept.
                self.paint.dialog = Some(Dialog::New(new));
                cx.notify();
            }
            Some(Dialog::Pick { purpose, .. }) => self.take_image(purpose, path, cx),
            other => self.paint.dialog = other,
        }
    }

    pub(in crate::shell) fn open_save_dialog(&mut self, asset: bool, cx: &mut Context<Self>) {
        let (roots, folder) = if asset {
            if !self.require_project(
                t!("wavey-texture-save-asset-action"),
                |shell, cx| shell.open_save_dialog(true, cx),
                cx,
            ) {
                return;
            }
            let Some(root) = self.project_assets() else {
                return;
            };
            let _ = std::fs::create_dir_all(&root);
            (vec![root.clone()], root)
        } else {
            let folder = self
                .path
                .parent()
                .map(Path::to_path_buf)
                .filter(|p| p.is_dir());
            let folder = folder.or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from));
            (
                file_roots(),
                folder.unwrap_or_else(|| PathBuf::from("C:\\")),
            )
        };
        let expanded = folder.ancestors().map(Path::to_path_buf).collect();
        self.open_paint_dialog(
            Dialog::Save(SaveDialog {
                asset,
                roots,
                folder,
                expanded,
                extension: "png",
            }),
            cx,
        );
    }

    fn default_name(&self) -> String {
        match &self.paint.uv {
            Some(map) => format!("{} texture", map.name),
            None => "Texture".to_owned(),
        }
    }

    fn confirm_new(&mut self, cx: &mut Context<Self>) {
        let (Some(Dialog::New(new)), Some(inputs)) = (&self.paint.dialog, &self.paint.inputs)
        else {
            return;
        };
        let side = |input: &Entity<InputState>| {
            input
                .read(cx)
                .value()
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|v| (1..=MAX_SIDE).contains(v))
        };
        let (Some(w), Some(h)) = (side(&inputs.width), side(&inputs.height)) else {
            return;
        };
        let fill = match new.background {
            Background::White => [255, 255, 255, 255],
            Background::Black => [0, 0, 0, 255],
            Background::Transparent => [0, 0, 0, 0],
            Background::Color => inputs
                .background
                .read(cx)
                .value()
                .map(color_of)
                .unwrap_or([255; 4]),
        };
        self.paint.transparent = new.background == Background::Transparent;
        let base = new.base.clone();
        self.paint.dialog = None;
        cx.spawn(async move |shell, cx| {
            let made = cx
                .background_spawn(async move {
                    let base = base.as_deref().map(load).transpose()?;
                    Ok::<_, String>(new_canvas(w, h, fill, base.as_ref()))
                })
                .await;
            let _ = shell.update(cx, |shell, cx| match made {
                Ok(image) => {
                    shell.replace_document(image, cx);
                    shell.paint.status = None;
                }
                Err(err) => shell.paint_status(t!("wavey-texture-failed", error = err), cx),
            });
        })
        .detach();
    }

    fn confirm_save(&mut self, cx: &mut Context<Self>) {
        let (Some(Dialog::Save(save)), Some(inputs)) = (&self.paint.dialog, &self.paint.inputs)
        else {
            return;
        };
        let name = inputs.name.read(cx).value().trim().to_owned();
        if !valid_name(&name) {
            return;
        }
        let target = match save.asset {
            true => taken(&save.folder, &name, None)
                .unwrap_or_else(|| save.folder.join(format!("{name}.png"))),
            false => save.folder.join(format!("{name}.{}", save.extension)),
        };
        let asset = save.asset;
        let place = self.path.clone();
        let image = self.flattened();
        self.paint.dialog = None;
        cx.notify();
        cx.spawn(async move |shell, cx| {
            let shown = target.display().to_string();
            let saved = cx
                .background_spawn(async move {
                    write_image(&image, &target)?;
                    if asset {
                        // The project takes the file in now rather than
                        // when its watcher next looks.
                        if let Some(open) = crate::wavey::project::of_place(&place) {
                            let rel = target
                                .strip_prefix(open.project().root())
                                .map_err(|e| e.to_string())?
                                .to_string_lossy()
                                .replace('\\', "/");
                            open.retry(&rel)?;
                        }
                    }
                    Ok::<_, String>(())
                })
                .await;
            let _ = shell.update(cx, |shell, cx| match saved {
                Ok(()) if asset => {
                    shell.paint_status(t!("wavey-texture-saved-asset", path = shown), cx)
                }
                Ok(()) => shell.paint_status(t!("wavey-texture-saved", path = shown), cx),
                Err(err) => shell.paint_status(t!("wavey-texture-failed", error = err), cx),
            });
        })
        .detach();
    }

    /// The dialog's fields, made on the first frame with a window.
    fn dialog_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.paint.inputs.is_some() {
            return;
        }
        let field =
            |window: &mut Window, cx: &mut Context<Self>| cx.new(|cx| InputState::new(window, cx));
        let name = field(window, cx);
        let width = field(window, cx);
        let height = field(window, cx);
        let hex = field(window, cx);
        let background =
            cx.new(|cx| ColorPickerState::new(window, cx).default_value(hsla_of([255; 4])));
        // The name's overwrite warning and the sizes follow each keystroke.
        let mut subscriptions: Vec<Subscription> = [&name, &width, &height]
            .map(|input| {
                cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                })
            })
            .into();
        subscriptions.push(cx.subscribe_in(&hex, window, |shell, input, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                if let Some(color) = super::parse_hex(&input.read(cx).value()) {
                    shell.picked_hex(color, window, cx);
                }
            }
        }));
        self.paint.inputs = Some(Inputs {
            name,
            width,
            height,
            background,
            hex,
            seed: true,
            _subscriptions: subscriptions,
        });
    }

    pub(super) fn texture_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.paint.dialog.as_ref()?;
        self.dialog_inputs(window, cx);
        let inputs = self.paint.inputs.as_mut().expect("made above");
        if std::mem::take(&mut inputs.seed) {
            let (w, h) = self.paint.image.dimensions();
            // wavey: a layer's Properties starts from its name, the picker
            // from its colour.
            let name = match &self.paint.dialog {
                Some(Dialog::Layer(index)) => self
                    .paint
                    .layers
                    .get(*index)
                    .map_or_else(|| self.default_name(), |layer| layer.name.clone()),
                _ => self.default_name(),
            };
            let hex = match &self.paint.dialog {
                Some(Dialog::Color(state)) => super::hex_of(state.color()),
                _ => String::new(),
            };
            let inputs = self.paint.inputs.as_ref().expect("made above");
            inputs.hex.update(cx, |s, cx| s.set_value(hex, window, cx));
            inputs
                .width
                .update(cx, |s, cx| s.set_value(w.to_string(), window, cx));
            inputs
                .height
                .update(cx, |s, cx| s.set_value(h.to_string(), window, cx));
            inputs
                .name
                .update(cx, |s, cx| s.set_value(name, window, cx));
        }
        let body = match self.paint.dialog.as_ref()? {
            Dialog::New(new) => self.new_dialog(new.clone(), cx),
            Dialog::Pick {
                purpose,
                root,
                images,
                back,
            } => self.pick_dialog(*purpose, root, images, back.is_some(), cx),
            Dialog::Save(save) => self.save_dialog(save, cx),
            Dialog::Color(state) => {
                let state = *state;
                self.color_dialog(state, window, cx)
            }
            Dialog::Layer(index) => {
                let index = *index;
                self.layer_dialog(index, cx)
            }
        };
        Some(div().absolute().inset_0().child(body).into_any_element())
    }

    fn cancel_button(&self, cx: &mut Context<Self>) -> AnyElement {
        ui::button(
            "texture-dialog-cancel",
            t!("wavey-texture-cancel"),
            Weight::Secondary,
            false,
        )
        .on_click(cx.listener(|shell, _, _, cx| {
            shell.close_texture_dialog(cx);
        }))
        .into_any_element()
    }

    fn new_dialog(&self, new: NewDialog, cx: &mut Context<Self>) -> AnyElement {
        let inputs = self.paint.inputs.as_ref().expect("made before");
        let presets = SIZES.iter().map(|&(w, h)| {
            ui::button(
                SharedString::from(format!("texture-preset-{w}x{h}")),
                format!("{w} × {h}"),
                Weight::Ghost,
                true,
            )
            .on_click(cx.listener(move |shell, _, window, cx| {
                if let Some(inputs) = &shell.paint.inputs {
                    inputs
                        .width
                        .update(cx, |s, cx| s.set_value(w.to_string(), window, cx));
                    inputs
                        .height
                        .update(cx, |s, cx| s.set_value(h.to_string(), window, cx));
                }
            }))
        });
        let backgrounds = [
            (Background::White, t!("wavey-texture-bg-white")),
            (Background::Black, t!("wavey-texture-bg-black")),
            (Background::Transparent, t!("wavey-texture-bg-transparent")),
            (Background::Color, t!("wavey-texture-bg-color")),
        ]
        .map(|(background, label)| {
            let on = new.background == background;
            ui::button(
                SharedString::from(format!("texture-bg-{label}")),
                label,
                if on {
                    Weight::Primary
                } else {
                    Weight::Secondary
                },
                true,
            )
            .on_click(cx.listener(move |shell, _, _, cx| {
                if let Some(Dialog::New(new)) = shell.paint.dialog.as_mut() {
                    new.background = background;
                }
                cx.notify();
            }))
        });
        let label = |text: &'static str| {
            ui::text(11., 14.)
                .text_color(tokens::text2())
                .font_weight(FontWeight::SEMIBOLD)
                .child(text)
        };
        let base_name = new
            .base
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| t!("wavey-texture-base-none").to_owned());
        let size_ok = [&inputs.width, &inputs.height].iter().all(|i| {
            i.read(cx)
                .value()
                .trim()
                .parse::<u32>()
                .is_ok_and(|v| (1..=MAX_SIDE).contains(&v))
        });
        let body = v_flex()
            .px(px(20.))
            .pt(px(14.))
            .gap(px(12.))
            .child(label(t!("wavey-texture-new-size")))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().w(px(90.)).child(Input::new(&inputs.width).small()))
                    .child("×")
                    .child(div().w(px(90.)).child(Input::new(&inputs.height).small()))
                    .child(ui::text(11., 14.).text_color(tokens::text3()).child("px")),
            )
            .when(!size_ok, |this| {
                this.child(
                    ui::text(11., 14.)
                        .text_color(ui::red())
                        .child(t!("wavey-texture-new-size-invalid", max = MAX_SIDE)),
                )
            })
            .child(h_flex().flex_wrap().gap_1().children(presets))
            .child(label(t!("wavey-texture-new-background")))
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .children(backgrounds)
                    .when(new.background == Background::Color, |this| {
                        this.child(ColorPicker::new(&inputs.background).small())
                    }),
            )
            .child(label(t!("wavey-texture-new-base")))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(tokens::text_sm())
                            .child(base_name),
                    )
                    .child(
                        ui::button(
                            "texture-base-pick",
                            t!("wavey-texture-base-pick"),
                            Weight::Secondary,
                            true,
                        )
                        .on_click(
                            cx.listener(|shell, _, _, cx| {
                                shell.open_asset_picker(Purpose::Base, cx)
                            }),
                        ),
                    )
                    .when(new.base.is_some(), |this| {
                        this.child(
                            ui::button(
                                "texture-base-clear",
                                t!("wavey-texture-base-clear"),
                                Weight::Ghost,
                                true,
                            )
                            .on_click(cx.listener(
                                |shell, _, _, cx| {
                                    if let Some(Dialog::New(new)) = shell.paint.dialog.as_mut() {
                                        new.base = None;
                                    }
                                    cx.notify();
                                },
                            )),
                        )
                    }),
            )
            .into_any_element();
        let create = ui::button(
            "texture-new-create",
            t!("wavey-texture-create"),
            Weight::Primary,
            false,
        );
        let create = if size_ok {
            create.on_click(cx.listener(|shell, _, _, cx| shell.confirm_new(cx)))
        } else {
            create.opacity(0.5)
        };
        ui::dialog(
            460.,
            ui::dialog_glyph("image", ui::accent(), tokens::accent_soft()),
            t!("wavey-texture-new-title"),
            t!("wavey-texture-new-describe"),
            Some(body),
            vec![self.cancel_button(cx), create.into_any_element()],
        )
        .into_any_element()
    }

    fn pick_dialog(
        &self,
        purpose: Purpose,
        root: &Path,
        images: &[PathBuf],
        back: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows = images.iter().enumerate().map(|(i, path)| {
            let shown = path
                .strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            let picked = path.clone();
            h_flex()
                .id(("texture-pick", i))
                .gap_2()
                .px_2()
                .py_1()
                .items_center()
                .rounded(tokens::radius())
                .cursor_pointer()
                .hover(|this| this.bg(tokens::field_select()))
                .child(
                    div()
                        .size(px(32.))
                        .flex_none()
                        .child(img(path.clone()).size_full().object_fit(ObjectFit::Contain)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(tokens::text_sm())
                        .child(shown),
                )
                .on_click(cx.listener(move |shell, _, _, cx| shell.picked(picked.clone(), cx)))
        });
        let body = v_flex()
            .id("texture-pick-list")
            .mx(px(20.))
            .mt(px(14.))
            .max_h(px(320.))
            .overflow_y_scroll()
            .when(images.is_empty(), |this| {
                this.child(
                    ui::text(12., 16.)
                        .text_color(tokens::text3())
                        .child(t!("wavey-texture-pick-empty")),
                )
            })
            .children(rows)
            .into_any_element();
        let title = match purpose {
            Purpose::Place => t!("wavey-texture-place-asset"),
            Purpose::Replace => t!("wavey-texture-replace-asset"),
            Purpose::Base => t!("wavey-texture-new-base"),
        };
        let cancel = if back {
            ui::button(
                "texture-pick-back",
                t!("wavey-texture-back"),
                Weight::Secondary,
                false,
            )
            .on_click(cx.listener(|shell, _, _, cx| {
                if let Some(Dialog::Pick {
                    back: Some(new), ..
                }) = shell.paint.dialog.take()
                {
                    shell.paint.dialog = Some(Dialog::New(new));
                }
                cx.notify();
            }))
            .into_any_element()
        } else {
            self.cancel_button(cx)
        };
        ui::dialog(
            520.,
            ui::dialog_glyph("folder-open", ui::accent(), tokens::accent_soft()),
            title,
            t!("wavey-texture-pick-describe"),
            Some(body),
            vec![cancel],
        )
        .into_any_element()
    }

    fn save_dialog(&self, save: &SaveDialog, cx: &mut Context<Self>) -> AnyElement {
        let inputs = self.paint.inputs.as_ref().expect("made before");
        let name = inputs.name.read(cx).value().trim().to_owned();
        let ok = valid_name(&name);
        let overwrite =
            ok && taken(&save.folder, &name, (!save.asset).then_some(save.extension)).is_some();
        let rows = tree_rows(&save.roots, &save.expanded)
            .into_iter()
            .enumerate()
            .map(|(i, (path, depth))| {
                let selected = path == save.folder;
                let open = save.expanded.contains(&path);
                let shown = match (depth, path.file_name()) {
                    (_, Some(n)) => n.to_string_lossy().into_owned(),
                    _ => path.display().to_string(),
                };
                let row_path = path.clone();
                h_flex()
                    .id(("texture-folder", i))
                    .gap_1()
                    .pl(px(4. + depth as f32 * 14.))
                    .pr_2()
                    .py(px(2.))
                    .items_center()
                    .rounded(tokens::radius_tiny())
                    .cursor_pointer()
                    .when(selected, |this| this.bg(tokens::accent_soft()))
                    .hover(|this| this.bg(tokens::field_select()))
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .size(px(10.)),
                    )
                    .child(
                        Icon::new(if open {
                            IconName::FolderOpen
                        } else {
                            IconName::Folder
                        })
                        .size(px(13.)),
                    )
                    .child(div().truncate().text_size(tokens::text_sm()).child(shown))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        if let Some(Dialog::Save(save)) = shell.paint.dialog.as_mut() {
                            // A click on the selected folder folds or unfolds it;
                            // on another, selects and unfolds it.
                            if save.folder == row_path && !save.expanded.insert(row_path.clone()) {
                                save.expanded.remove(&row_path);
                            } else {
                                save.expanded.insert(row_path.clone());
                                save.folder = row_path.clone();
                            }
                        }
                        cx.notify();
                    }))
            })
            .collect::<Vec<_>>();
        let extensions = EXTENSIONS
            .into_iter()
            .map(|e| {
                menu::item(format!(".{e}"))
                    .checked(e == save.extension)
                    .on_click(move |shell, cx| {
                        if let Some(Dialog::Save(save)) = shell.paint.dialog.as_mut() {
                            save.extension = e;
                        }
                        cx.notify();
                    })
            })
            .collect();
        let body = v_flex()
            .px(px(20.))
            .pt(px(14.))
            .gap(px(10.))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&inputs.name).small()))
                    .when(!save.asset, |this| {
                        this.child(menu::dropdown(
                            self,
                            MenuId::TextureExtension,
                            Trigger::new(
                                h_flex()
                                    .id("texture-extension")
                                    .gap_1()
                                    .items_center()
                                    .px_2()
                                    .h(px(ui::button_height(true)))
                                    .rounded(tokens::radius())
                                    .border_1()
                                    .border_color(tokens::border())
                                    .text_size(tokens::text_sm())
                                    .cursor_pointer()
                                    .child(format!(".{}", save.extension))
                                    .child(Icon::new(IconName::ChevronDown).size(px(10.))),
                            ),
                            extensions,
                            cx,
                        ))
                    }),
            )
            .when(!ok && !name.is_empty(), |this| {
                this.child(
                    ui::text(11.5, 16.)
                        .text_color(ui::red())
                        .child(t!("wavey-texture-name-invalid")),
                )
            })
            .when(overwrite, |this| {
                this.child(
                    ui::text(11.5, 16.)
                        .text_color(ui::red())
                        .child(if save.asset {
                            t!("wavey-texture-name-taken")
                        } else {
                            t!("wavey-texture-file-taken")
                        }),
                )
            })
            .child(
                v_flex()
                    .id("texture-folders")
                    .h(px(260.))
                    .p_1()
                    .overflow_y_scroll()
                    .rounded(tokens::radius())
                    .border_1()
                    .border_color(tokens::border())
                    .children(rows),
            )
            .child(
                ui::text(11., 14.)
                    .text_color(tokens::text3())
                    .truncate()
                    .child(save.folder.display().to_string()),
            )
            .into_any_element();
        let confirm = ui::button(
            "texture-save-confirm",
            t!("wavey-texture-save-confirm"),
            Weight::Primary,
            false,
        );
        let confirm = if ok {
            confirm.on_click(cx.listener(|shell, _, _, cx| shell.confirm_save(cx)))
        } else {
            confirm.opacity(0.5)
        };
        let (title, describe) = if save.asset {
            (
                t!("wavey-texture-save-asset-title"),
                t!("wavey-texture-save-asset-hint"),
            )
        } else {
            (
                t!("wavey-texture-save-file-title"),
                t!("wavey-texture-save-file-hint"),
            )
        };
        ui::dialog(
            520.,
            ui::dialog_glyph("save", ui::accent(), tokens::accent_soft()),
            title,
            describe,
            Some(body),
            vec![self.cancel_button(cx), confirm.into_any_element()],
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{new_canvas, taken, tree_rows, valid_name};
    use image::{Rgba, RgbaImage};
    use std::collections::HashSet;

    #[test]
    fn a_name_is_taken_by_an_image_of_any_extension_for_an_asset() {
        let dir = std::env::temp_dir().join(format!("wavey-paint-taken-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("Bricks.jpg"), b"x").unwrap();
        std::fs::write(dir.join("Notes.txt"), b"x").unwrap();
        assert_eq!(taken(&dir, "bricks", None), Some(dir.join("Bricks.jpg")));
        assert_eq!(taken(&dir, "Notes", None), None, "not an image");
        assert_eq!(
            taken(&dir, "Bricks", Some("png")),
            None,
            "a file names its extension"
        );
        assert_eq!(
            taken(&dir, "Bricks", Some("jpg")),
            Some(dir.join("Bricks.jpg"))
        );
        let rows = tree_rows(std::slice::from_ref(&dir), &HashSet::from([dir.clone()]));
        assert_eq!(rows, vec![(dir.clone(), 0), (dir.join("sub"), 1)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_windows_refuses_are_refused() {
        assert!(valid_name("Brick wall 2"));
        assert!(!valid_name("  "));
        assert!(!valid_name("a/b"));
        assert!(!valid_name("what?"));
        assert!(!valid_name("trailing."));
    }

    #[test]
    fn a_base_image_lands_fitted_and_centred_on_the_background() {
        let base = RgbaImage::from_pixel(4, 2, Rgba([255, 0, 0, 255]));
        let canvas = new_canvas(2, 2, [0, 0, 255, 255], Some(&base));
        // 4×2 fits as 2×1, centred: row 0 red (y offset 0), row 1 blue.
        assert_eq!(canvas.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(canvas.get_pixel(1, 1).0, [0, 0, 255, 255]);
    }
}
