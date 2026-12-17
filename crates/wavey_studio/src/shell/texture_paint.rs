//! wavey: the Texture Painter document. Paint an image of any size, over a
//! MeshPart's UV map once one is open; drag that map's vertices or
//! Smart-unwrap it; Apply puts the image, and any new UVs, on the part. The
//! canvas takes the whole document: tools on the left, colours and settings
//! on the right, every tool on a key (`shortcuts::Category::Texture`).

mod draw;

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{h_flex, v_flex, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::RgbaImage;
use wavey_dom::{Content, Ref, Variant};

use super::chrome::Trigger;
use super::menu::{self, MenuId};
use super::{tooltip, Document, Shell};
use crate::shortcuts::{self, Command};
use crate::tokens;
use draw::{blank, Mask};

/// A new canvas's side, in pixels, until another size is picked.
const SIDE: u32 = 1024;
/// The sizes New offers.
const SIZES: [(u32, u32); 9] = [
    (128, 128),
    (256, 256),
    (512, 512),
    (1024, 1024),
    (2048, 2048),
    (4096, 4096),
    (1024, 512),
    (512, 1024),
    (2048, 1024),
];
/// Roblox's everyday BrickColors and a few more, five greys first.
const PALETTE: [[u8; 3]; 32] = [
    [255, 255, 255],
    [163, 162, 165],
    [99, 95, 98],
    [27, 42, 53],
    [0, 0, 0],
    [255, 0, 0],
    [196, 40, 28],
    [117, 0, 0],
    [255, 102, 204],
    [255, 148, 148],
    [218, 133, 65],
    [255, 176, 0],
    [204, 142, 105],
    [124, 92, 70],
    [105, 64, 40],
    [255, 255, 0],
    [245, 205, 48],
    [253, 234, 141],
    [0, 255, 0],
    [75, 151, 75],
    [40, 127, 71],
    [120, 144, 130],
    [128, 128, 0],
    [0, 255, 255],
    [4, 175, 236],
    [128, 187, 219],
    [13, 105, 172],
    [0, 32, 96],
    [177, 167, 255],
    [140, 91, 159],
    [107, 50, 124],
    [170, 0, 170],
];
/// How near, in screen pixels, a press must land to pick up a UV vertex.
const UV_GRAB: f32 = 8.0;
/// Where applied textures and meshes are kept: `rbxasset://` + this.
const CACHE_FOLDER: &str = "wavey-local/paint";
/// Smart UV Unwrap's angle limit and island margin, Blender's defaults.
const ANGLE_LIMIT: f32 = 66.0;
const MARGIN: f32 = 0.01;
/// What the undo history may hold, in bytes of image: a 4096² canvas keeps
/// eight steps, a 1024² one a hundred and twenty-eight.
const UNDO_BYTES: usize = 512 << 20;
/// The checkerboard behind transparent pixels, in screen pixels.
const CHECKER: f32 = 10.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Brush,
    Eraser,
    Fill,
    Picker,
    Line,
    Rect,
    Ellipse,
    Uv,
}

/// The tool column, top to bottom: tool, element id, name, icon, key.
const TOOLS: [(Tool, &str, &str, IconName, Command); 8] = [
    (Tool::Brush, "texture-brush", key!("wavey-texture-brush"), IconName::Paintbrush, Command::TexBrush),
    (Tool::Eraser, "texture-eraser", key!("wavey-texture-eraser"), IconName::Eraser, Command::TexEraser),
    (Tool::Fill, "texture-fill", key!("wavey-texture-fill"), IconName::PaintBucket, Command::TexFill),
    (Tool::Picker, "texture-picker", key!("wavey-texture-picker"), IconName::Pipette, Command::TexPicker),
    (Tool::Line, "texture-line", key!("wavey-texture-line"), IconName::Slash, Command::TexLine),
    (Tool::Rect, "texture-rect", key!("wavey-texture-rect"), IconName::Square, Command::TexRect),
    (Tool::Ellipse, "texture-ellipse", key!("wavey-texture-ellipse"), IconName::Circle, Command::TexEllipse),
    (Tool::Uv, "texture-uv", key!("wavey-texture-edit-uv"), IconName::LayoutGrid, Command::TexUv),
];

pub(super) struct Paint {
    image: RgbaImage,
    /// What GPUI draws of `image`; rebuilt after each change.
    picture: Option<Arc<RenderImage>>,
    stale: bool,
    tool: Tool,
    primary: [u8; 4],
    secondary: [u8; 4],
    radius: f32,
    /// 0..1, for every tool that lays colour down.
    opacity: f32,
    /// 0..1: how much of the brush's radius is solid before it fades.
    hardness: f32,
    /// How far, per channel, Fill reaches past the colour clicked.
    tolerance: u8,
    /// Rectangles and ellipses filled rather than outlined.
    filled: bool,
    /// New images start transparent rather than white.
    transparent: bool,
    uv: Option<UvMap>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The press under way: what it has covered, and where it began.
    live: Option<Live>,
    /// The UV vertex being dragged.
    dragging: Option<usize>,
    status: Option<SharedString>,
    undo: Vec<RgbaImage>,
    redo: Vec<RgbaImage>,
    /// Built on the first draw, which has the window they need.
    focus: Option<FocusHandle>,
    controls: Option<Controls>,
}

impl Default for Paint {
    fn default() -> Self {
        Paint {
            image: blank(SIDE, SIDE, false),
            picture: None,
            stale: true,
            tool: Tool::Brush,
            primary: [196, 40, 28, 255],
            secondary: [255, 255, 255, 255],
            radius: 8.0,
            opacity: 1.0,
            hardness: 0.8,
            tolerance: 0,
            filled: false,
            transparent: false,
            uv: None,
            bounds: Rc::default(),
            live: None,
            dragging: None,
            status: None,
            undo: Vec::new(),
            redo: Vec::new(),
            focus: None,
            controls: None,
        }
    }
}

struct Live {
    mask: Mask,
    anchor: [f32; 2],
    last: [f32; 2],
}

/// The settings panel's sliders and colour picker.
struct Controls {
    size: Entity<SliderState>,
    opacity: Entity<SliderState>,
    hardness: Entity<SliderState>,
    tolerance: Entity<SliderState>,
    color: Entity<ColorPickerState>,
    _subscriptions: Vec<Subscription>,
}

/// A MeshPart's mesh, open for its UVs.
struct UvMap {
    part: Ref,
    name: String,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    triangles: Vec<[u32; 3]>,
    /// The UVs differ from the part's mesh: Apply writes a new mesh too.
    edited: bool,
}

impl UvMap {
    fn of(part: Ref, name: String, mesh: wavey_mesh::Mesh) -> UvMap {
        UvMap {
            part,
            name,
            positions: mesh.vertices.iter().map(|v| v.position).collect(),
            normals: mesh.vertices.iter().map(|v| v.normal).collect(),
            uvs: mesh.vertices.iter().map(|v| v.uv).collect(),
            triangles: mesh.indices.as_chunks::<3>().0.to_vec(),
            edited: false,
        }
    }

    // shortcut: a skinned mesh is written back unskinned (`version 2.00`);
    // write `mesh_v4` with its bones once painting rigged parts matters.
    fn to_mesh(&self) -> wavey_autorig::Mesh {
        wavey_autorig::Mesh {
            positions: self.positions.iter().map(|&p| p.into()).collect(),
            normals: self.normals.iter().map(|&n| n.into()).collect(),
            uvs: self.uvs.iter().map(|&uv| uv.into()).collect(),
            triangles: self.triangles.clone(),
            ..Default::default()
        }
    }

    /// Each edge once.
    fn edges(&self) -> Vec<[u32; 2]> {
        let mut seen = HashSet::new();
        for t in &self.triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                seen.insert([a.min(b), a.max(b)]);
            }
        }
        seen.into_iter().collect()
    }
}

/// Where an image of `size` sits centred in `bounds`: its top-left corner
/// (window coordinates) and screen pixels per image pixel.
fn fit(bounds: Bounds<Pixels>, size: (u32, u32)) -> ([f32; 2], f32) {
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let scale = (w * 0.94 / size.0 as f32)
        .min(h * 0.94 / size.1 as f32)
        .max(0.01);
    let (x, y) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    (
        [
            x + (w - size.0 as f32 * scale) / 2.0,
            y + (h - size.1 as f32 * scale) / 2.0,
        ],
        scale,
    )
}

/// A legacy content property (`MeshId`, `TextureID`), or its `Content` twin
/// when the legacy one is unset, as the viewer reads them.
fn uri_of(properties: &BTreeMap<String, Variant>, legacy: &str, modern: &str) -> Option<String> {
    [legacy, modern]
        .iter()
        .find_map(|key| match properties.get(*key)? {
            Variant::String(uri) | Variant::Content(Content::Uri(uri)) if !uri.is_empty() => {
                Some(uri.clone())
            }
            _ => None,
        })
}

/// Bytes behind a content URI: the local cache, Roblox's own content, or a
/// download. Blocking.
fn fetch(uri: &str) -> Result<Vec<u8>, String> {
    let asset = wavey_assets::AssetRef::parse(uri).map_err(|e| e.to_string())?;
    let cache = wavey_assets::AssetCache::new(None).map_err(|e| e.to_string())?;
    let native = wavey_assets::NativeContent::new(cache.native_packages_dir());
    let fetcher = super::local_run::Fetcher(wavey_web::Client::new());
    let resolver = wavey_assets::AssetResolver::new(cache, Box::new(fetcher), native);
    resolver
        .resolve(&asset)
        .map(|asset| asset.bytes)
        .map_err(|e| e.to_string())
}

/// Keeps `bytes` in the local asset cache, named by their hash.
fn store(extension: &str, bytes: &[u8]) -> Result<String, String> {
    let cache = wavey_assets::AssetCache::new(None).map_err(|e| e.to_string())?;
    let relative = format!(
        "{CACHE_FOLDER}/{:016x}.{extension}",
        crate::recovery::fnv1a(bytes)
    );
    cache
        .put_native(&relative, bytes)
        .map_err(|e| e.to_string())?;
    Ok(format!("rbxasset://{relative}"))
}

fn png_bytes(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(png)
}

/// Writes `image` to `path` in the format its extension names; JPEG drops
/// the alpha it cannot hold, and an extension no encoder knows gets PNG
/// bytes under the very name asked for.
fn write_image(image: &RgbaImage, path: &Path) -> Result<(), String> {
    let written = match image::ImageFormat::from_path(path) {
        Ok(image::ImageFormat::Jpeg) => image::DynamicImage::ImageRgba8(image.clone())
            .to_rgb8()
            .save(path)
            .map_err(|e| e.to_string()),
        Ok(_) => image.save(path).map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    match written {
        Ok(()) => Ok(()),
        Err(_) => std::fs::write(path, png_bytes(image)?).map_err(|e| e.to_string()),
    }
}

/// Blocking: puts the image in the `assets/` folder of the Wavey project
/// `place` belongs to, under `name`, and says where; outside a project, in
/// the local asset cache.
fn save_asset(place: &Path, name: &str, image: &RgbaImage) -> Result<String, String> {
    let png = png_bytes(image)?;
    let Some(open) = crate::wavey::project::of_place(place) else {
        return store("png", &png);
    };
    let folder = std::env::temp_dir().join("wavey-paint");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let file = folder.join(format!("{name}.png"));
    std::fs::write(&file, &png).map_err(|e| e.to_string())?;
    let summary = open.import_once(std::slice::from_ref(&file), "assets");
    let _ = std::fs::remove_file(&file);
    let summary = summary?;
    match (&summary.imported[..], &summary.referenced[..]) {
        ([item, ..], _) => Ok(item.path.clone()),
        (_, [(_, existing), ..]) => Ok(existing.clone()),
        _ => Err(summary
            .failed
            .iter()
            .chain(&summary.skipped)
            .map(|(_, why)| why.clone())
            .collect::<Vec<_>>()
            .join(" ")),
    }
}

/// A MeshPart's mesh, and its texture when it has one. Blocking.
fn read_uv_map(
    mesh: &str,
    texture: Option<String>,
) -> Result<(wavey_mesh::Mesh, Option<RgbaImage>), String> {
    let mesh = wavey_mesh::parse(&fetch(mesh)?).map_err(|e| e.to_string())?;
    let image = texture
        .and_then(|uri| fetch(&uri).ok())
        .and_then(|bytes| image::load_from_memory(&bytes).ok())
        .map(|image| image.to_rgba8());
    Ok((mesh, image))
}

fn hsla_of(color: [u8; 4]) -> Hsla {
    Rgba {
        r: f32::from(color[0]) / 255.0,
        g: f32::from(color[1]) / 255.0,
        b: f32::from(color[2]) / 255.0,
        a: f32::from(color[3]) / 255.0,
    }
    .into()
}

fn color_of(color: Hsla) -> [u8; 4] {
    let rgba = color.to_rgb();
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    [
        channel(rgba.r),
        channel(rgba.g),
        channel(rgba.b),
        channel(rgba.a),
    ]
}

fn rgb_of(color: [u8; 4]) -> Rgba {
    rgb(u32::from_be_bytes([0, color[0], color[1], color[2]]))
}

fn slider(min: f32, max: f32, step: f32, value: f32, cx: &mut Context<Shell>) -> Entity<SliderState> {
    cx.new(|_| {
        SliderState::new()
            .min(min)
            .max(max)
            .step(step)
            .default_value(value)
    })
}

/// A labelled slider row of the settings panel.
fn setting(label: String, state: &Entity<SliderState>) -> Div {
    v_flex()
        .gap_1()
        .child(
            div()
                .text_size(tokens::text_xs())
                .text_color(tokens::text2())
                .child(label),
        )
        .child(Slider::new(state))
}

fn heading(text: &'static str) -> Div {
    div()
        .pt_2()
        .text_size(tokens::text_xs())
        .text_color(tokens::text3())
        .child(text)
}

impl Shell {
    /// The sliders and the colour picker, made once there is a window.
    fn paint_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.paint.controls.is_some() {
            return;
        }
        let p = &self.paint;
        let size = slider(1.0, 256.0, 1.0, p.radius * 2.0, cx);
        let opacity = slider(1.0, 100.0, 1.0, p.opacity * 100.0, cx);
        let hardness = slider(0.0, 100.0, 1.0, p.hardness * 100.0, cx);
        let tolerance = slider(0.0, 255.0, 1.0, f32::from(p.tolerance), cx);
        let primary = hsla_of(p.primary);
        let color = cx.new(|cx| ColorPickerState::new(window, cx).default_value(primary));
        let on = |state: &Entity<SliderState>,
                  set: fn(&mut Paint, f32),
                  cx: &mut Context<Self>| {
            cx.subscribe(state, move |shell, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(SliderValue::Single(v)) = event {
                    set(&mut shell.paint, *v);
                    cx.notify();
                }
            })
        };
        let subscriptions = vec![
            on(&size, |p, v| p.radius = v / 2.0, cx),
            on(&opacity, |p, v| p.opacity = v / 100.0, cx),
            on(&hardness, |p, v| p.hardness = v / 100.0, cx),
            on(&tolerance, |p, v| p.tolerance = v as u8, cx),
            cx.subscribe(&color, |shell, _, event: &ColorPickerEvent, cx| {
                if let ColorPickerEvent::Change(Some(picked)) = event {
                    shell.paint.primary = color_of(*picked);
                    cx.notify();
                }
            }),
        ];
        self.paint.controls = Some(Controls {
            size,
            opacity,
            hardness,
            tolerance,
            color,
            _subscriptions: subscriptions,
        });
    }

    pub(super) fn texture_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.paint_controls(window, cx);
        let focus = self
            .paint
            .focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        if self.paint.stale {
            let (w, h) = self.paint.image.dimensions();
            let fresh =
                crate::render_image::to_render_image(self.paint.image.as_raw().clone(), w, h);
            if let Some(old) = std::mem::replace(&mut self.paint.picture, fresh) {
                cx.drop_image(old, Some(window));
            }
            self.paint.stale = false;
        }
        let bounds = self.paint.bounds.clone();
        let laid_out = bounds.get();
        let size = self.paint.image.dimensions();
        let (origin, scale) = fit(laid_out, size);
        let to_screen = move |uv: [f32; 2]| {
            [
                origin[0] + uv[0] * size.0 as f32 * scale,
                origin[1] + uv[1] * size.1 as f32 * scale,
            ]
        };
        let (lines, dots) = match &self.paint.uv {
            Some(map) => {
                let lines: Vec<[[f32; 2]; 2]> = map
                    .edges()
                    .iter()
                    .map(|e| e.map(|i| to_screen(map.uvs[i as usize])))
                    .collect();
                let dots: Vec<[f32; 2]> = match self.paint.tool {
                    Tool::Uv => map.uvs.iter().map(|&uv| to_screen(uv)).collect(),
                    _ => Vec::new(),
                };
                (lines, dots)
            }
            None => (Vec::new(), Vec::new()),
        };
        let shown = [size.0 as f32 * scale, size.1 as f32 * scale];
        let picture = self.paint.picture.clone();
        let canvas_focus = focus.clone();

        let canvas_area = div()
            .id("texture-canvas")
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .bg(tokens::black())
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                    window.focus(&canvas_focus, cx);
                    shell.paint_press(event.position, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(|shell, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    shell.paint_drag(event.position, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|shell, _: &MouseUpEvent, _, cx| shell.paint_release(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|shell, _: &MouseUpEvent, _, cx| shell.paint_release(cx)),
            )
            .child(
                canvas(
                    move |laid_out, _, _| bounds.set(laid_out),
                    move |_, _, window, _| paint_checker(origin, shown, window),
                )
                .absolute()
                .size_full(),
            )
            .when_some(picture, |this, picture| {
                this.child(
                    img(picture)
                        .absolute()
                        .left(px(origin[0] - f32::from(laid_out.origin.x)))
                        .top(px(origin[1] - f32::from(laid_out.origin.y)))
                        .w(px(shown[0]))
                        .h(px(shown[1]))
                        .object_fit(ObjectFit::Fill),
                )
            })
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| paint_uv_map(&lines, &dots, window),
                )
                .absolute()
                .size_full(),
            );

        let status = self
            .paint
            .status
            .clone()
            .unwrap_or_else(|| t!("wavey-texture-hint").into());
        v_flex()
            .id("texture-editor")
            .size_full()
            .track_focus(&focus)
            .on_key_down(cx.listener(|shell, e: &KeyDownEvent, window, cx| {
                if shell.paint_key(&e.keystroke, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(self.texture_toolbar(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.texture_tools(cx))
                    .child(canvas_area)
                    .child(self.texture_settings(cx)),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .text_size(tokens::text_xs())
                    .text_color(tokens::text3())
                    .child(status),
            )
            .into_any_element()
    }

    fn texture_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let handle = cx.entity();
        let action =
            |id: &'static str, label: &'static str, run: fn(&mut Shell, &mut Context<Shell>)| {
                let handle = handle.clone();
                Button::new(id)
                    .label(label)
                    .xsmall()
                    .on_click(move |_, _, cx| handle.update(cx, |shell, cx| run(shell, cx)))
            };
        let trigger = |id: &'static str, label: &'static str| {
            h_flex()
                .id(id)
                .gap_1()
                .items_center()
                .px_2()
                .py(px(3.))
                .rounded(tokens::radius())
                .text_size(tokens::text_xs())
                .cursor_pointer()
                .hover(|this| this.bg(tokens::field_select()))
                .child(label)
                .child(Icon::new(IconName::ChevronDown).size(px(10.)))
        };
        let (w, h) = self.paint.image.dimensions();
        let current = (w, h);
        let mut sizes: Vec<menu::Item> = SIZES
            .iter()
            .map(|&(w, h)| {
                menu::item(format!("{w} × {h}"))
                    .checked((w, h) == current)
                    .on_click(move |shell, cx| shell.new_texture(w, h, cx))
            })
            .collect();
        sizes.push(menu::separator());
        sizes.push(
            menu::item(t!("wavey-texture-transparent"))
                .checked(self.paint.transparent)
                .on_click(|shell, cx| {
                    shell.paint.transparent = !shell.paint.transparent;
                    cx.notify();
                }),
        );
        let save = vec![
            menu::item(t!("wavey-texture-save-asset"))
                .hint(t!("wavey-texture-save-asset-hint"))
                .on_click(|shell, cx| shell.save_texture_asset(cx)),
            menu::item(t!("wavey-texture-save-file"))
                .hint(t!("wavey-texture-save-file-hint"))
                .on_click(|shell, cx| shell.save_texture(cx)),
        ];
        h_flex()
            .flex_wrap()
            .gap_1()
            .px_2()
            .py_1()
            .items_center()
            .border_b_1()
            .border_color(tokens::border())
            .child(menu::dropdown(
                self,
                MenuId::TextureNew,
                Trigger::new(trigger("texture-new", t!("wavey-texture-new"))),
                sizes,
                cx,
            ))
            .child(action(
                "texture-open",
                t!("wavey-texture-open"),
                Shell::open_texture,
            ))
            .child(menu::dropdown(
                self,
                MenuId::TextureSave,
                Trigger::new(trigger("texture-save", t!("wavey-texture-save"))),
                save,
                cx,
            ))
            .child(div().w(px(12.)))
            .child(action(
                "texture-uv-map",
                t!("wavey-texture-uv-from-selection"),
                |shell, cx| shell.open_uv_map(false, cx),
            ))
            .child(action(
                "texture-unwrap",
                t!("wavey-texture-smart-unwrap"),
                Shell::smart_unwrap,
            ))
            .child(
                action(
                    "texture-apply",
                    t!("wavey-texture-apply"),
                    Shell::apply_texture,
                )
                .primary(),
            )
            .child(div().flex_1())
            .child(
                div()
                    .text_size(tokens::text_xs())
                    .text_color(tokens::text3())
                    .child(format!("{w} × {h}")),
            )
    }

    /// The tool column, each tool with its key in its tooltip.
    fn texture_tools(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.paint.tool;
        v_flex()
            .flex_none()
            .w(px(40.))
            .h_full()
            .gap_1()
            .py_2()
            .items_center()
            .border_r_1()
            .border_color(tokens::border())
            .children(TOOLS.iter().map(|&(tool, id, name, icon, command)| {
                let name = crate::i18n::text(name);
                let tip: SharedString = match shortcuts::hint(command) {
                    Some(key) => format!("{name} ({key})").into(),
                    None => name.into(),
                };
                div()
                    .id(id)
                    .size(px(30.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(tokens::radius())
                    .cursor_pointer()
                    .when(tool == current, |this| this.bg(tokens::accent_line()))
                    .hover(|this| this.bg(tokens::field_select()))
                    .child(Icon::new(icon).size(px(16.)))
                    .tooltip(move |window, cx| tooltip::text(tip.clone(), window, cx))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.paint.tool = tool;
                        cx.notify();
                    }))
            }))
    }

    /// Colours, then the brush and fill settings.
    fn texture_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &self.paint;
        let Some(controls) = p.controls.as_ref() else {
            return div().into_any_element();
        };
        let chip = |id: &'static str, color: [u8; 4]| {
            div()
                .id(id)
                .size(px(26.))
                .rounded_sm()
                .border_1()
                .border_color(tokens::border())
                .bg(rgb_of(color))
        };
        let swap_tip = match shortcuts::hint(Command::TexSwap) {
            Some(key) => format!("{} ({key})", t!("wavey-texture-swap")),
            None => t!("wavey-texture-swap").to_owned(),
        };
        let palette = PALETTE.iter().enumerate().map(|(i, &[r, g, b])| {
            let color = [r, g, b, 255];
            let picked = p.primary == color;
            div()
                .id(("texture-swatch", i))
                .size(px(18.))
                .rounded_sm()
                .border_1()
                .border_color(if picked {
                    tokens::accent_line()
                } else {
                    tokens::border()
                })
                .bg(rgb_of(color))
                .cursor_pointer()
                .on_click(cx.listener(move |shell, _, window, cx| {
                    shell.set_primary(color, window, cx);
                }))
        });
        let shapes = matches!(p.tool, Tool::Rect | Tool::Ellipse);
        v_flex()
            .id("texture-settings")
            .flex_none()
            .w(px(232.))
            .h_full()
            .gap_2()
            .p_2()
            .overflow_y_scroll()
            .border_l_1()
            .border_color(tokens::border())
            .child(heading(t!("wavey-texture-colours")))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(chip("texture-primary", p.primary))
                    .child(chip("texture-secondary", p.secondary))
                    .child(
                        div()
                            .id("texture-swap")
                            .cursor_pointer()
                            .child(Icon::new(IconName::ArrowLeftRight).size(px(14.)))
                            .tooltip(move |window, cx| tooltip::text(swap_tip.clone(), window, cx))
                            .on_click(cx.listener(|shell, _, window, cx| shell.swap_colors(window, cx))),
                    )
                    .child(ColorPicker::new(&controls.color).small()),
            )
            .child(h_flex().flex_wrap().gap_1().children(palette))
            .child(heading(t!("wavey-texture-brush-settings")))
            .child(setting(
                t!("wavey-texture-size", size = (p.radius * 2.0).round()),
                &controls.size,
            ))
            .child(setting(
                t!("wavey-texture-opacity", value = (p.opacity * 100.0).round()),
                &controls.opacity,
            ))
            .child(setting(
                t!("wavey-texture-hardness", value = (p.hardness * 100.0).round()),
                &controls.hardness,
            ))
            .child(setting(
                t!("wavey-texture-tolerance", value = p.tolerance),
                &controls.tolerance,
            ))
            .when(shapes, |this| {
                this.child(
                    Button::new("texture-filled")
                        .label(if p.filled {
                            t!("wavey-texture-filled")
                        } else {
                            t!("wavey-texture-outlined")
                        })
                        .xsmall()
                        .on_click(cx.listener(|shell, _, _, cx| {
                            shell.paint.filled = !shell.paint.filled;
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    fn set_primary(&mut self, color: [u8; 4], window: &mut Window, cx: &mut Context<Self>) {
        self.paint.primary = color;
        if matches!(self.paint.tool, Tool::Eraser | Tool::Uv | Tool::Picker) {
            self.paint.tool = Tool::Brush;
        }
        if let Some(controls) = &self.paint.controls {
            controls
                .color
                .update(cx, |state, cx| state.set_value(hsla_of(color), window, cx));
        }
        cx.notify();
    }

    fn swap_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.paint;
        std::mem::swap(&mut p.primary, &mut p.secondary);
        let primary = p.primary;
        let tool = p.tool;
        self.set_primary(primary, window, cx);
        self.paint.tool = tool;
    }

    /// The painter's keys; `true` when one was used.
    fn paint_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.document != Document::Texture {
            return false;
        }
        if let Some(&(tool, ..)) = TOOLS
            .iter()
            .find(|(.., command)| shortcuts::pressed(*command, key))
        {
            self.paint.tool = tool;
        } else if shortcuts::pressed(Command::TexSmaller, key) {
            self.set_radius(self.paint.radius / 1.25, window, cx);
        } else if shortcuts::pressed(Command::TexBigger, key) {
            self.set_radius(self.paint.radius * 1.25, window, cx);
        } else if shortcuts::pressed(Command::TexSwap, key) {
            self.swap_colors(window, cx);
        } else if shortcuts::pressed(Command::TexFilled, key) {
            self.paint.filled = !self.paint.filled;
        } else {
            return false;
        }
        cx.notify();
        true
    }

    fn set_radius(&mut self, radius: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.paint.radius = radius.clamp(0.5, 128.0);
        let size = (self.paint.radius * 2.0).round();
        if let Some(controls) = &self.paint.controls {
            controls
                .size
                .update(cx, |state, cx| state.set_value(size, window, cx));
        }
    }

    fn paint_status(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.paint.status = Some(text.into());
        cx.notify();
    }

    /// Image pixels under a window position.
    fn image_point(&self, at: Point<Pixels>) -> [f32; 2] {
        let (origin, scale) = fit(self.paint.bounds.get(), self.paint.image.dimensions());
        [
            (f32::from(at.x) - origin[0]) / scale,
            (f32::from(at.y) - origin[1]) / scale,
        ]
    }

    /// Keeps the image as it is now for Undo, before a change.
    fn paint_checkpoint(&mut self) {
        let p = &mut self.paint;
        p.undo.push(p.image.clone());
        p.redo.clear();
        let step = p.image.as_raw().len().max(1);
        let keep = (UNDO_BYTES / step).max(4);
        if p.undo.len() > keep {
            let extra = p.undo.len() - keep;
            p.undo.drain(..extra);
        }
    }

    /// Ctrl+Z in the Texture Painter: the image before its last change.
    pub(super) fn undo_paint(&mut self, cx: &mut Context<Self>) -> bool {
        if self.document != Document::Texture {
            return false;
        }
        let Some(before) = self.paint.undo.pop() else {
            return false;
        };
        let now = std::mem::replace(&mut self.paint.image, before);
        self.paint.redo.push(now);
        self.paint.stale = true;
        cx.notify();
        true
    }

    pub(super) fn redo_paint(&mut self, cx: &mut Context<Self>) -> bool {
        if self.document != Document::Texture {
            return false;
        }
        let Some(after) = self.paint.redo.pop() else {
            return false;
        };
        let now = std::mem::replace(&mut self.paint.image, after);
        self.paint.undo.push(now);
        self.paint.stale = true;
        cx.notify();
        true
    }

    fn paint_press(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let point = self.image_point(at);
        let (w, h) = self.paint.image.dimensions();
        let inside = point[0] >= 0.0 && point[1] >= 0.0 && point[0] < w as f32 && point[1] < h as f32;
        match self.paint.tool {
            Tool::Picker => {
                if inside {
                    let color = self.paint.image.get_pixel(point[0] as u32, point[1] as u32).0;
                    let tool = self.paint.tool;
                    self.set_primary(color, window, cx);
                    self.paint.tool = tool;
                }
            }
            Tool::Fill => {
                if inside {
                    self.paint_checkpoint();
                    let mut mask = Mask::new(self.paint.image.clone());
                    mask.flood([point[0] as u32, point[1] as u32], self.paint.tolerance);
                    let p = &mut self.paint;
                    mask.compose(&mut p.image, p.primary, p.opacity, false);
                    p.stale = true;
                    cx.notify();
                }
            }
            Tool::Uv => {
                let Some(map) = &self.paint.uv else {
                    return self.paint_status(t!("wavey-texture-no-uv-map"), cx);
                };
                let (_, scale) = fit(self.paint.bounds.get(), (w, h));
                let reach = UV_GRAB / scale;
                self.paint.dragging = map
                    .uvs
                    .iter()
                    .enumerate()
                    .map(|(i, uv)| {
                        (
                            i,
                            (uv[0] * w as f32 - point[0]).hypot(uv[1] * h as f32 - point[1]),
                        )
                    })
                    .filter(|(_, d)| *d <= reach)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i);
            }
            Tool::Brush | Tool::Eraser | Tool::Line | Tool::Rect | Tool::Ellipse => {
                self.paint_checkpoint();
                self.paint.live = Some(Live {
                    mask: Mask::new(self.paint.image.clone()),
                    anchor: point,
                    last: point,
                });
                self.paint_drag(at, cx);
            }
        }
    }

    fn paint_drag(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let point = self.image_point(at);
        let (w, h) = self.paint.image.dimensions();
        let p = &mut self.paint;
        match p.tool {
            Tool::Uv => {
                if let (Some(i), Some(map)) = (p.dragging, p.uv.as_mut()) {
                    map.uvs[i] = [
                        (point[0] / w as f32).clamp(0.0, 1.0),
                        (point[1] / h as f32).clamp(0.0, 1.0),
                    ];
                    map.edited = true;
                    cx.notify();
                }
            }
            Tool::Fill | Tool::Picker => {}
            tool => {
                let Some(live) = p.live.as_mut() else {
                    return;
                };
                let (radius, hardness, filled) = (p.radius, p.hardness, p.filled);
                match tool {
                    Tool::Brush | Tool::Eraser => {
                        live.mask.segment(live.last, point, radius, hardness)
                    }
                    Tool::Line => {
                        live.mask.clear();
                        live.mask.segment(live.anchor, point, radius, hardness);
                    }
                    Tool::Rect => {
                        live.mask.clear();
                        live.mask.rect(live.anchor, point, radius, filled);
                    }
                    _ => {
                        live.mask.clear();
                        live.mask.ellipse(live.anchor, point, radius, filled);
                    }
                }
                live.last = point;
                live.mask
                    .compose(&mut p.image, p.primary, p.opacity, tool == Tool::Eraser);
                p.stale = true;
                cx.notify();
            }
        }
    }

    fn paint_release(&mut self, cx: &mut Context<Self>) {
        self.paint.live = None;
        self.paint.dragging = None;
        cx.notify();
    }

    fn new_texture(&mut self, width: u32, height: u32, cx: &mut Context<Self>) {
        self.paint_checkpoint();
        self.paint.image = blank(width, height, self.paint.transparent);
        self.paint.stale = true;
        self.paint.status = None;
        cx.notify();
    }

    fn open_texture(&mut self, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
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
            let read = cx
                .background_spawn(async move { image::open(&path).map(|i| i.to_rgba8()) })
                .await;
            let _ = shell.update(cx, |shell, cx| match read {
                Ok(image) => {
                    shell.paint_checkpoint();
                    shell.paint.image = image;
                    shell.paint.stale = true;
                    cx.notify();
                }
                Err(err) => shell.paint_status(t!("wavey-texture-failed", error = err), cx),
            });
        })
        .detach();
    }

    /// Save as › File: anywhere, under any name; the extension picks the
    /// format (PNG for one no encoder knows).
    fn save_texture(&mut self, cx: &mut Context<Self>) {
        let directory = self
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let picked = cx.prompt_for_new_path(&directory, Some("texture.png"));
        let image = self.paint.image.clone();
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(path))) = picked.await else {
                return;
            };
            let shown = path.display().to_string();
            let saved = cx
                .background_spawn(async move { write_image(&image, &path) })
                .await;
            let _ = shell.update(cx, |shell, cx| match saved {
                Ok(()) => shell.paint_status(t!("wavey-texture-saved", path = shown), cx),
                Err(err) => shell.paint_status(t!("wavey-texture-failed", error = err), cx),
            });
        })
        .detach();
    }

    /// Save as › Asset: into the project's `assets/` folder, where the game
    /// finds it; the local asset cache for a scene outside a project.
    fn save_texture_asset(&mut self, cx: &mut Context<Self>) {
        let name = match &self.paint.uv {
            Some(map) => format!("{} texture", map.name),
            None => "Texture".to_owned(),
        };
        let place = self.path.clone();
        let image = self.paint.image.clone();
        cx.spawn(async move |shell, cx| {
            let saved = cx
                .background_spawn(async move { save_asset(&place, &name, &image) })
                .await;
            let _ = shell.update(cx, |shell, cx| match saved {
                Ok(at) => shell.paint_status(t!("wavey-texture-saved-asset", path = at), cx),
                Err(err) => shell.paint_status(t!("wavey-texture-failed", error = err), cx),
            });
        })
        .detach();
    }

    /// Opens the selected MeshPart's mesh for its UVs, and its texture as
    /// the canvas when it has one. `wait` reads them on this thread (the
    /// scripted steps, which go on at once); otherwise in the background.
    pub(super) fn open_uv_map(&mut self, wait: bool, cx: &mut Context<Self>) {
        let part = self.selected().filter(|&r| {
            self.dom
                .get(r)
                .is_some_and(|instance| instance.class() == "MeshPart")
        });
        let Some(part) = part else {
            return self.paint_status(t!("wavey-texture-no-meshpart"), cx);
        };
        let instance = self.dom.get(part).expect("checked above");
        let name = instance.name().to_owned();
        let properties = instance.properties();
        let Some(mesh) = uri_of(properties, "MeshId", "MeshContent") else {
            return self.paint_status(t!("wavey-texture-no-meshpart"), cx);
        };
        let texture = uri_of(properties, "TextureID", "TextureContent");
        if wait {
            let read = read_uv_map(&mesh, texture);
            return self.take_uv_map(part, name, read, cx);
        }
        self.paint_status(t!("wavey-texture-loading", name = name), cx);
        cx.spawn(async move |shell, cx| {
            let read = cx
                .background_spawn(async move { read_uv_map(&mesh, texture) })
                .await;
            let _ = shell.update(cx, |shell, cx| shell.take_uv_map(part, name, read, cx));
        })
        .detach();
    }

    fn take_uv_map(
        &mut self,
        part: Ref,
        name: String,
        read: Result<(wavey_mesh::Mesh, Option<RgbaImage>), String>,
        cx: &mut Context<Self>,
    ) {
        match read {
            Ok((mesh, image)) => {
                let map = UvMap::of(part, name, mesh);
                let status = t!(
                    "wavey-texture-loaded",
                    name = map.name,
                    triangles = map.triangles.len()
                );
                if let Some(image) = image {
                    self.paint_checkpoint();
                    self.paint.image = image;
                    self.paint.stale = true;
                }
                self.paint.uv = Some(map);
                self.paint_status(status, cx);
            }
            Err(err) => self.paint_status(t!("wavey-texture-failed", error = err), cx),
        }
    }

    /// A few strokes across the canvas, for the scripted screenshots.
    pub(super) fn scribble(&mut self, cx: &mut Context<Self>) {
        let (w, h) = self.paint.image.dimensions();
        let (w, h) = (w as f32, h as f32);
        let mut mask = Mask::new(self.paint.image.clone());
        for (i, &[r, g, b]) in PALETTE[5..23].iter().step_by(3).enumerate() {
            let y = h * (0.12 + 0.15 * i as f32);
            mask.segment([0.0, y], [w, y + h * 0.05], h * 0.04, 0.8);
            mask.compose(&mut self.paint.image, [r, g, b, 255], 1.0, false);
            mask = Mask::new(self.paint.image.clone());
        }
        self.paint.stale = true;
        cx.notify();
    }

    pub(super) fn smart_unwrap(&mut self, cx: &mut Context<Self>) {
        let Some(map) = self.paint.uv.as_mut() else {
            return self.paint_status(t!("wavey-texture-no-uv-map"), cx);
        };
        let out =
            wavey_mesh::unwrap::smart_unwrap(&map.positions, &map.triangles, ANGLE_LIMIT, MARGIN);
        map.positions = out
            .source
            .iter()
            .map(|&i| map.positions[i as usize])
            .collect();
        map.normals = out
            .source
            .iter()
            .map(|&i| {
                map.normals
                    .get(i as usize)
                    .copied()
                    .unwrap_or([0.0, 1.0, 0.0])
            })
            .collect();
        map.uvs = out.uvs;
        map.triangles = out.triangles;
        map.edited = true;
        self.paint_status(t!("wavey-texture-unwrapped", islands = out.islands), cx);
    }

    /// Puts the canvas, and the UVs when they were changed, on the part:
    /// one undo step of the place.
    pub(super) fn apply_texture(&mut self, cx: &mut Context<Self>) {
        let part = self
            .paint
            .uv
            .as_ref()
            .map(|map| map.part)
            .or_else(|| self.selected());
        let part = part.filter(|&r| {
            self.dom
                .get(r)
                .is_some_and(|instance| instance.class() == "MeshPart")
        });
        let Some(part) = part else {
            return self.paint_status(t!("wavey-texture-no-meshpart"), cx);
        };
        let stored = (|| {
            let texture = store("png", &png_bytes(&self.paint.image)?)?;
            let mesh = match &self.paint.uv {
                Some(map) if map.edited && map.part == part => {
                    Some(store("mesh", &wavey_autorig::mesh_v2(&map.to_mesh()))?)
                }
                _ => None,
            };
            Ok::<_, String>((texture, mesh))
        })();
        let (texture, mesh) = match stored {
            Ok(stored) => stored,
            Err(err) => return self.paint_status(t!("wavey-texture-failed", error = err), cx),
        };
        let before = self.history_snapshot();
        let _ = self
            .dom
            .set_property(part, "TextureID", Variant::Content(Content::Uri(texture)));
        if let Some(mesh) = mesh {
            let _ = self
                .dom
                .set_property(part, "MeshId", Variant::Content(Content::Uri(mesh)));
            if let Some(map) = self.paint.uv.as_mut() {
                map.edited = false;
            }
        }
        let changes = self.dom.take_changes();
        self.reflect_changes(&changes, cx);
        self.commit_history_step(before, changes);
        let name = self
            .dom
            .get(part)
            .map(|i| i.name().to_owned())
            .unwrap_or_default();
        self.paint_status(t!("wavey-texture-applied", name = name), cx);
    }
}

/// Grey squares behind the image, so transparent pixels show as such.
fn paint_checker(origin: [f32; 2], shown: [f32; 2], window: &mut Window) {
    window.paint_quad(gpui_kit::fill(
        Bounds::new(point(px(origin[0]), px(origin[1])), size(px(shown[0]), px(shown[1]))),
        rgb(0xcccccc),
    ));
    let (columns, rows) = ((shown[0] / CHECKER).ceil() as u32, (shown[1] / CHECKER).ceil() as u32);
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            let x = column as f32 * CHECKER;
            let y = row as f32 * CHECKER;
            window.paint_quad(gpui_kit::fill(
                Bounds::new(
                    point(px(origin[0] + x), px(origin[1] + y)),
                    size(
                        px(CHECKER.min(shown[0] - x)),
                        px(CHECKER.min(shown[1] - y)),
                    ),
                ),
                rgb(0x999999),
            ));
        }
    }
}

/// The UV map's edges, and its vertices while they can be dragged.
fn paint_uv_map(lines: &[[[f32; 2]; 2]], dots: &[[f32; 2]], window: &mut Window) {
    if !lines.is_empty() {
        let mut builder = PathBuilder::stroke(px(1.));
        for [a, b] in lines {
            builder.move_to(point(px(a[0]), px(a[1])));
            builder.line_to(point(px(b[0]), px(b[1])));
        }
        if let Ok(path) = builder.build() {
            window.paint_path(path, rgba(0x1a9bf0e0));
        }
    }
    for d in dots {
        window.paint_quad(fill_quad(d));
    }
}

fn fill_quad(at: &[f32; 2]) -> PaintQuad {
    gpui_kit::fill(
        Bounds::new(
            point(px(at[0] - 2.5), px(at[1] - 2.5)),
            size(px(5.), px(5.)),
        ),
        rgb(0xffb000),
    )
}

#[cfg(test)]
mod tests {
    // Not `super::*`: `gpui_kit::*` brings its own `test` attribute.
    use super::{draw::blank, fit, write_image};
    use gpui_kit::{point, px, size, Bounds};

    #[test]
    fn an_image_fits_centred_and_whole_in_a_wide_panel() {
        let bounds = Bounds::new(point(px(100.), px(50.)), size(px(400.), px(200.)));
        let (origin, scale) = fit(bounds, (100, 100));
        assert!((scale - 1.88).abs() < 1e-4);
        assert!((origin[0] - (100.0 + (400.0 - 188.0) / 2.0)).abs() < 1e-3);
        assert!((origin[1] - (50.0 + 6.0)).abs() < 1e-3);
    }

    #[test]
    fn save_as_file_takes_any_extension() {
        let dir = std::env::temp_dir().join(format!("wavey-paint-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let image = blank(4, 4, true);
        for name in ["a.png", "b.jpg", "c.bmp", "d.texture"] {
            let path = dir.join(name);
            write_image(&image, &path).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            assert!(image::load_from_memory(&bytes).is_ok(), "{name} reads back as an image");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
