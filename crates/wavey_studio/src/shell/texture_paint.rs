//! wavey: the Texture Painter document. Paint an image of any size, over a
//! MeshPart's UV map once one is open; drag that map's vertices or
//! Smart-unwrap it. Save as puts the image in the project or anywhere. The
//! canvas takes the whole document: tools on the left, colours and settings
//! on the right, every tool on a key (`shortcuts::Category::Texture`).

mod dialogs;
mod draw;
mod filters;
mod layers;
mod panels;
mod text;

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::color_picker::{ColorPickerEvent, ColorPickerState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::RgbaImage;
use wavey_dom::{Content, Variant};

use super::{tooltip, Document, Shell};
use crate::shortcuts::{self, Command};
use crate::tokens;
use draw::{blank, Mask};
use layers::Layer;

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
/// Smart UV Unwrap's angle limit and island margin, Blender's defaults
/// until the UV settings change them.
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
    /// wavey: selects the colour region clicked, within the tolerance.
    Wand,
    /// wavey: letters the settings panel's text where clicked.
    Text,
    /// wavey: softens what it strokes over.
    Blur,
}

/// The tool column, top to bottom: tool, element id, name, icon, key.
const TOOLS: [(Tool, &str, &str, IconName, Command); 11] = [
    (
        Tool::Brush,
        "texture-brush",
        key!("wavey-texture-brush"),
        IconName::Paintbrush,
        Command::TexBrush,
    ),
    (
        Tool::Eraser,
        "texture-eraser",
        key!("wavey-texture-eraser"),
        IconName::Eraser,
        Command::TexEraser,
    ),
    (
        Tool::Fill,
        "texture-fill",
        key!("wavey-texture-fill"),
        IconName::PaintBucket,
        Command::TexFill,
    ),
    (
        Tool::Picker,
        "texture-picker",
        key!("wavey-texture-picker"),
        IconName::Pipette,
        Command::TexPicker,
    ),
    (
        Tool::Line,
        "texture-line",
        key!("wavey-texture-line"),
        IconName::Slash,
        Command::TexLine,
    ),
    (
        Tool::Rect,
        "texture-rect",
        key!("wavey-texture-rect"),
        IconName::Square,
        Command::TexRect,
    ),
    (
        Tool::Ellipse,
        "texture-ellipse",
        key!("wavey-texture-ellipse"),
        IconName::Circle,
        Command::TexEllipse,
    ),
    (
        Tool::Wand,
        "texture-wand",
        key!("wavey-texture-wand"),
        IconName::WandSparkles,
        Command::TexWand,
    ),
    (
        Tool::Text,
        "texture-text",
        key!("wavey-texture-text"),
        IconName::Type,
        Command::TexText,
    ),
    (
        Tool::Blur,
        "texture-blur",
        key!("wavey-texture-blur"),
        IconName::Droplet,
        Command::TexBlur,
    ),
    (
        Tool::Uv,
        "texture-uv",
        key!("wavey-texture-edit-uv"),
        IconName::LayoutGrid,
        Command::TexUv,
    ),
];

pub(super) struct Paint {
    /// The active layer's pixels, where every tool draws. Its slot in
    /// `layers` holds an empty image meanwhile (see `Shell::select_layer`).
    image: RgbaImage,
    /// wavey: the stack, bottom first.
    layers: Vec<Layer>,
    active: usize,
    /// wavey: what is selected, 0..255 a pixel; `None` is everything.
    selection: Option<Arc<Vec<u8>>>,
    /// The selection's tint over the canvas, rebuilt when it changes.
    selection_picture: Option<Arc<RenderImage>>,
    selection_stale: bool,
    /// The pointer over the canvas, in image pixels: the brush ring.
    hover: Option<[f32; 2]>,
    /// The Blur brush's source: the layer blurred, made on the press.
    blurred: Option<RgbaImage>,
    text_size: f32,
    /// 1..100: how far Blur, Sharpen and the adjustments go.
    strength: f32,
    show_uv: bool,
    angle_limit: f32,
    margin: f32,
    dialog: Option<dialogs::Dialog>,
    inputs: Option<dialogs::Inputs>,
    /// Whether the layer opacity slider shows the active layer's.
    layer_synced: bool,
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
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Built on the first draw, which has the window they need.
    focus: Option<FocusHandle>,
    controls: Option<Controls>,
}

impl Default for Paint {
    fn default() -> Self {
        Paint {
            image: blank(SIDE, SIDE, false),
            layers: vec![Layer::new(
                t!("wavey-texture-layer-background").to_owned(),
                RgbaImage::new(0, 0),
            )],
            active: 0,
            selection: None,
            selection_picture: None,
            selection_stale: false,
            hover: None,
            blurred: None,
            text_size: 48.0,
            strength: 30.0,
            show_uv: true,
            angle_limit: ANGLE_LIMIT,
            margin: MARGIN,
            dialog: None,
            inputs: None,
            layer_synced: false,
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

/// The whole document as it was, for Undo.
#[derive(Clone)]
struct Snapshot {
    image: RgbaImage,
    layers: Vec<Layer>,
    active: usize,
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
    /// wavey: the primary colour's red, green, blue and alpha, 0..255.
    channels: [Entity<SliderState>; 4],
    hex: Entity<gpui_kit::component::input::InputState>,
    text: Entity<gpui_kit::component::input::InputState>,
    text_size: Entity<SliderState>,
    strength: Entity<SliderState>,
    layer_opacity: Entity<SliderState>,
    angle_limit: Entity<SliderState>,
    margin: Entity<SliderState>,
    _subscriptions: Vec<Subscription>,
}

/// A MeshPart's mesh, open for its UVs.
struct UvMap {
    name: String,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    triangles: Vec<[u32; 3]>,
}

impl UvMap {
    fn of(name: String, mesh: wavey_mesh::Mesh) -> UvMap {
        UvMap {
            name,
            positions: mesh.vertices.iter().map(|v| v.position).collect(),
            normals: mesh.vertices.iter().map(|v| v.normal).collect(),
            uvs: mesh.vertices.iter().map(|v| v.uv).collect(),
            triangles: mesh.indices.as_chunks::<3>().0.to_vec(),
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

/// `#rrggbb`, or `#rrggbbaa` when not opaque.
fn hex_of(color: [u8; 4]) -> String {
    match color[3] {
        255 => format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]),
        a => format!("#{:02x}{:02x}{:02x}{a:02x}", color[0], color[1], color[2]),
    }
}

/// A colour typed as `rgb`, `rrggbb` or `rrggbbaa`, `#` optional.
fn parse_hex(text: &str) -> Option<[u8; 4]> {
    let hex = text.trim().trim_start_matches('#');
    let digit = |i: usize, n: usize| u8::from_str_radix(hex.get(i..i + n)?, 16).ok();
    match hex.len() {
        3 => Some([digit(0, 1)? * 17, digit(1, 1)? * 17, digit(2, 1)? * 17, 255]),
        6 => Some([digit(0, 2)?, digit(2, 2)?, digit(4, 2)?, 255]),
        8 => Some([digit(0, 2)?, digit(2, 2)?, digit(4, 2)?, digit(6, 2)?]),
        _ => None,
    }
}

fn rgb_of(color: [u8; 4]) -> Rgba {
    rgb(u32::from_be_bytes([0, color[0], color[1], color[2]]))
}

fn slider(
    min: f32,
    max: f32,
    step: f32,
    value: f32,
    cx: &mut Context<Shell>,
) -> Entity<SliderState> {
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
        let channels = p.primary.map(|c| slider(0.0, 255.0, 1.0, f32::from(c), cx));
        let text_size = slider(4.0, 512.0, 1.0, p.text_size, cx);
        let strength = slider(1.0, 100.0, 1.0, p.strength, cx);
        let layer_opacity = slider(0.0, 100.0, 1.0, 100.0, cx);
        let angle_limit = slider(1.0, 89.0, 1.0, p.angle_limit, cx);
        let margin = slider(0.0, 10.0, 0.1, p.margin * 100.0, cx);
        let hex_text = hex_of(p.primary);
        let hex = cx.new(|cx| {
            gpui_kit::component::input::InputState::new(window, cx).default_value(hex_text)
        });
        let text = cx.new(|cx| {
            gpui_kit::component::input::InputState::new(window, cx)
                .placeholder(t!("wavey-texture-text-placeholder"))
        });
        let primary = hsla_of(p.primary);
        let color = cx.new(|cx| ColorPickerState::new(window, cx).default_value(primary));
        let on = |state: &Entity<SliderState>, set: fn(&mut Paint, f32), cx: &mut Context<Self>| {
            cx.subscribe(state, move |shell, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(SliderValue::Single(v)) = event {
                    set(&mut shell.paint, *v);
                    cx.notify();
                }
            })
        };
        let mut subscriptions = vec![
            on(&size, |p, v| p.radius = v / 2.0, cx),
            on(&opacity, |p, v| p.opacity = v / 100.0, cx),
            on(&hardness, |p, v| p.hardness = v / 100.0, cx),
            on(&tolerance, |p, v| p.tolerance = v as u8, cx),
            on(&text_size, |p, v| p.text_size = v, cx),
            on(&strength, |p, v| p.strength = v, cx),
            on(&angle_limit, |p, v| p.angle_limit = v, cx),
            on(&margin, |p, v| p.margin = v / 100.0, cx),
            on(
                &layer_opacity,
                |p, v| {
                    if let Some(layer) = p.layers.get_mut(p.active) {
                        layer.opacity = v / 100.0;
                    }
                    p.stale = true;
                },
                cx,
            ),
            cx.subscribe_in(
                &color,
                window,
                |shell, _, event: &ColorPickerEvent, window, cx| {
                    if let ColorPickerEvent::Change(Some(picked)) = event {
                        let color = color_of(*picked);
                        shell.sync_primary(color, false, window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &hex,
                window,
                |shell, input, event: &gpui_kit::component::input::InputEvent, window, cx| {
                    use gpui_kit::component::input::InputEvent;
                    if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        let typed = input.read(cx).value().to_string();
                        if let Some(color) = parse_hex(&typed) {
                            shell.sync_primary(color, true, window, cx);
                        }
                    }
                },
            ),
        ];
        for (k, channel) in channels.iter().enumerate() {
            subscriptions.push(cx.subscribe_in(
                channel,
                window,
                move |shell, _, event: &SliderEvent, window, cx| {
                    if let SliderEvent::Change(SliderValue::Single(v)) = event {
                        let mut color = shell.paint.primary;
                        color[k] = v.round().clamp(0.0, 255.0) as u8;
                        if color != shell.paint.primary {
                            shell.sync_primary(color, true, window, cx);
                        }
                    }
                },
            ));
        }
        self.paint.controls = Some(Controls {
            size,
            opacity,
            hardness,
            tolerance,
            color,
            channels,
            hex,
            text,
            text_size,
            strength,
            layer_opacity,
            angle_limit,
            margin,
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
            let flat = self.flattened();
            let (w, h) = flat.dimensions();
            let fresh = crate::render_image::to_render_image(flat.into_raw(), w, h);
            if let Some(old) = std::mem::replace(&mut self.paint.picture, fresh) {
                cx.drop_image(old, Some(window));
            }
            self.paint.stale = false;
        }
        if !self.paint.layer_synced {
            let p = &self.paint;
            let value = p.layers.get(p.active).map_or(100.0, |l| l.opacity * 100.0);
            if let Some(controls) = &p.controls {
                controls
                    .layer_opacity
                    .update(cx, |state, cx| state.set_value(value, window, cx));
            }
            self.paint.layer_synced = true;
        }
        if self.paint.selection_stale {
            let (w, h) = self.paint.image.dimensions();
            let fresh = self.paint.selection.as_ref().and_then(|selection| {
                let tint: Vec<u8> = selection
                    .iter()
                    .flat_map(|&s| [40, 140, 255, s / 3])
                    .collect();
                crate::render_image::to_render_image(tint, w, h)
            });
            if let Some(old) = std::mem::replace(&mut self.paint.selection_picture, fresh) {
                cx.drop_image(old, Some(window));
            }
            self.paint.selection_stale = false;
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
        let (lines, dots) = match self.paint.uv.as_ref().filter(|_| self.paint.show_uv) {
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
        let tint = self.paint.selection_picture.clone();
        let canvas_focus = focus.clone();
        // The brush's reach round the pointer, for the tools that stroke.
        let ring = self
            .paint
            .hover
            .filter(|_| {
                matches!(
                    self.paint.tool,
                    Tool::Brush
                        | Tool::Eraser
                        | Tool::Blur
                        | Tool::Line
                        | Tool::Rect
                        | Tool::Ellipse
                )
            })
            .map(|at| {
                (
                    to_screen([at[0] / size.0 as f32, at[1] / size.1 as f32]),
                    self.paint.radius * scale,
                )
            });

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
                    shell.paint_press(event.position, event.modifiers.shift, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(|shell, event: &MouseMoveEvent, _, cx| {
                shell.paint.hover = Some(shell.image_point(event.position));
                if event.pressed_button == Some(MouseButton::Left) {
                    shell.paint_drag(event.position, cx);
                } else {
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|shell, hovered: &bool, _, cx| {
                if !hovered {
                    shell.paint.hover = None;
                    cx.notify();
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
            .when_some(tint, |this, tint| {
                this.child(
                    img(tint)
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
                    move |_, _, window, _| {
                        paint_uv_map(&lines, &dots, window);
                        if let Some((centre, radius)) = ring {
                            paint_ring(centre, radius, window);
                        }
                    },
                )
                .absolute()
                .size_full(),
            );

        let status = self
            .paint
            .status
            .clone()
            .unwrap_or_else(|| t!("wavey-texture-hint").into());
        let dialog = self.texture_dialog(window, cx);
        v_flex()
            .id("texture-editor")
            .relative()
            .size_full()
            .track_focus(&focus)
            .on_key_down(cx.listener(|shell, e: &KeyDownEvent, window, cx| {
                if shell.paint.dialog.is_some() {
                    if e.keystroke.key == "escape" && shell.close_texture_dialog(cx) {
                        cx.stop_propagation();
                    }
                    return;
                }
                // Only the canvas's own keys: typing in a field bubbles here too.
                let canvas = shell
                    .paint
                    .focus
                    .as_ref()
                    .is_some_and(|f| f.is_focused(window));
                if canvas && shell.paint_key(&e.keystroke, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(self.texture_menus(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.texture_tools(cx))
                    .child(canvas_area)
                    .child(self.texture_side(cx)),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .text_size(tokens::text_xs())
                    .text_color(tokens::text3())
                    .child(status),
            )
            .children(dialog)
            .into_any_element()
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

    fn set_primary(&mut self, color: [u8; 4], window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.paint.tool,
            Tool::Eraser | Tool::Uv | Tool::Picker | Tool::Wand
        ) {
            self.paint.tool = Tool::Brush;
        }
        self.sync_primary(color, true, window, cx);
    }

    /// The primary colour, written to every control that shows it: the
    /// channel sliders, the hex field and, `picker`, the colour picker.
    fn sync_primary(
        &mut self,
        color: [u8; 4],
        picker: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.paint.primary = color;
        if let Some(controls) = &self.paint.controls {
            for (k, channel) in controls.channels.iter().enumerate() {
                let value = f32::from(color[k]);
                channel.update(cx, |state, cx| state.set_value(value, window, cx));
            }
            let hex = hex_of(color);
            controls
                .hex
                .update(cx, |state, cx| state.set_value(hex, window, cx));
            if picker {
                controls
                    .color
                    .update(cx, |state, cx| state.set_value(hsla_of(color), window, cx));
            }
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
        let snapshot = self.snapshot();
        let p = &mut self.paint;
        p.undo.push(snapshot);
        p.redo.clear();
        let step = (p.image.as_raw().len() * p.layers.len()).max(1);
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
        let now = self.snapshot();
        self.paint.redo.push(now);
        self.restore(before, cx);
        true
    }

    pub(super) fn redo_paint(&mut self, cx: &mut Context<Self>) -> bool {
        if self.document != Document::Texture {
            return false;
        }
        let Some(after) = self.paint.redo.pop() else {
            return false;
        };
        let now = self.snapshot();
        self.paint.undo.push(now);
        self.restore(after, cx);
        true
    }

    fn paint_press(
        &mut self,
        at: Point<Pixels>,
        add: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let point = self.image_point(at);
        let (w, h) = self.paint.image.dimensions();
        let inside =
            point[0] >= 0.0 && point[1] >= 0.0 && point[0] < w as f32 && point[1] < h as f32;
        match self.paint.tool {
            Tool::Picker => {
                if inside {
                    let color = self
                        .paint
                        .image
                        .get_pixel(point[0] as u32, point[1] as u32)
                        .0;
                    let tool = self.paint.tool;
                    self.set_primary(color, window, cx);
                    self.paint.tool = tool;
                }
            }
            Tool::Fill => {
                if inside {
                    self.paint_checkpoint();
                    let mut mask =
                        Mask::new(self.paint.image.clone()).clipped(self.paint.selection.clone());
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
            Tool::Wand => {
                if inside {
                    let mut mask = Mask::new(self.paint.image.clone());
                    mask.flood([point[0] as u32, point[1] as u32], self.paint.tolerance);
                    let mut picked = mask.coverage().to_vec();
                    if let Some(old) = self.paint.selection.as_ref().filter(|_| add) {
                        for (p, &o) in picked.iter_mut().zip(old.iter()) {
                            *p = (*p).max(o);
                        }
                    }
                    self.set_selection(Some(picked), cx);
                }
            }
            Tool::Text => {
                let typed = self
                    .paint
                    .controls
                    .as_ref()
                    .map(|c| c.text.read(cx).value().to_string())
                    .unwrap_or_default();
                if typed.trim().is_empty() {
                    return self.paint_status(t!("wavey-texture-text-empty"), cx);
                }
                self.paint_checkpoint();
                let mut mask =
                    Mask::new(self.paint.image.clone()).clipped(self.paint.selection.clone());
                text::letter(
                    &mut mask,
                    point,
                    &typed.replace("\\n", "\n"),
                    self.paint.text_size,
                );
                let p = &mut self.paint;
                mask.compose(&mut p.image, p.primary, p.opacity, false);
                p.stale = true;
                cx.notify();
            }
            Tool::Brush | Tool::Eraser | Tool::Blur | Tool::Line | Tool::Rect | Tool::Ellipse => {
                self.paint_checkpoint();
                if self.paint.tool == Tool::Blur {
                    let sigma = (self.paint.radius / 3.0).max(1.0);
                    self.paint.blurred = Some(image::imageops::blur(&self.paint.image, sigma));
                }
                self.paint.live = Some(Live {
                    mask: Mask::new(self.paint.image.clone()).clipped(self.paint.selection.clone()),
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
                    cx.notify();
                }
            }
            Tool::Fill | Tool::Picker | Tool::Wand | Tool::Text => {}
            tool => {
                let Some(live) = p.live.as_mut() else {
                    return;
                };
                let (radius, hardness, filled) = (p.radius, p.hardness, p.filled);
                match tool {
                    Tool::Brush | Tool::Eraser | Tool::Blur => {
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
                match (tool, p.blurred.as_ref()) {
                    (Tool::Blur, Some(blurred)) => {
                        live.mask.compose_from(&mut p.image, blurred, p.opacity)
                    }
                    _ => {
                        live.mask
                            .compose(&mut p.image, p.primary, p.opacity, tool == Tool::Eraser)
                    }
                }
                p.stale = true;
                cx.notify();
            }
        }
    }

    fn paint_release(&mut self, cx: &mut Context<Self>) {
        self.paint.live = None;
        self.paint.blurred = None;
        self.paint.dragging = None;
        cx.notify();
    }

    /// wavey: an image field's New…: the Texture Painter on a fresh canvas,
    /// over the selected MeshPart's UV map when that is what is selected.
    pub(super) fn paint_new_for_selection(&mut self, cx: &mut Context<Self>) {
        self.set_document(Document::Texture, cx);
        self.new_texture(SIDE, SIDE, cx);
        let meshpart = self
            .selected()
            .and_then(|r| self.dom.get(r))
            .is_some_and(|instance| instance.class() == "MeshPart");
        if meshpart {
            self.open_uv_map(false, cx);
        } else {
            self.paint.uv = None;
        }
    }

    fn new_texture(&mut self, width: u32, height: u32, cx: &mut Context<Self>) {
        self.replace_document(blank(width, height, self.paint.transparent), cx);
        self.paint.status = None;
    }

    /// Save as › Asset: into the project's `assets/` folder, where the game
    /// finds it; the local asset cache for a scene outside a project.
    fn save_texture_asset(&mut self, cx: &mut Context<Self>) {
        let name = match &self.paint.uv {
            Some(map) => format!("{} texture", map.name),
            None => "Texture".to_owned(),
        };
        let place = self.path.clone();
        let image = self.flattened();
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
            return self.take_uv_map(name, read, cx);
        }
        self.paint_status(t!("wavey-texture-loading", name = name), cx);
        cx.spawn(async move |shell, cx| {
            let read = cx
                .background_spawn(async move { read_uv_map(&mesh, texture) })
                .await;
            let _ = shell.update(cx, |shell, cx| shell.take_uv_map(name, read, cx));
        })
        .detach();
    }

    fn take_uv_map(
        &mut self,
        name: String,
        read: Result<(wavey_mesh::Mesh, Option<RgbaImage>), String>,
        cx: &mut Context<Self>,
    ) {
        match read {
            Ok((mesh, image)) => {
                let map = UvMap::of(name, mesh);
                let status = t!(
                    "wavey-texture-loaded",
                    name = map.name,
                    triangles = map.triangles.len()
                );
                if let Some(image) = image {
                    self.replace_document(image, cx);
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
        let out = wavey_mesh::unwrap::smart_unwrap(
            &map.positions,
            &map.triangles,
            self.paint.angle_limit,
            self.paint.margin,
        );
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
        self.paint_status(t!("wavey-texture-unwrapped", islands = out.islands), cx);
    }
}

/// Grey squares behind the image, so transparent pixels show as such.
fn paint_checker(origin: [f32; 2], shown: [f32; 2], window: &mut Window) {
    window.paint_quad(gpui_kit::fill(
        Bounds::new(
            point(px(origin[0]), px(origin[1])),
            size(px(shown[0]), px(shown[1])),
        ),
        rgb(0xcccccc),
    ));
    let (columns, rows) = (
        (shown[0] / CHECKER).ceil() as u32,
        (shown[1] / CHECKER).ceil() as u32,
    );
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            let x = column as f32 * CHECKER;
            let y = row as f32 * CHECKER;
            window.paint_quad(gpui_kit::fill(
                Bounds::new(
                    point(px(origin[0] + x), px(origin[1] + y)),
                    size(px(CHECKER.min(shown[0] - x)), px(CHECKER.min(shown[1] - y))),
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

/// The brush ring: a dark circle with a light one inside, seen on any colour.
fn paint_ring(centre: [f32; 2], radius: f32, window: &mut Window) {
    for (r, color) in [
        (radius + 0.5, rgba(0x000000a0)),
        (radius - 0.5, rgba(0xffffffd0)),
    ] {
        if r <= 0.5 {
            continue;
        }
        let mut builder = PathBuilder::stroke(px(1.));
        let steps = 48;
        for i in 0..=steps {
            let a = i as f32 / steps as f32 * std::f32::consts::TAU;
            let at = point(px(centre[0] + r * a.cos()), px(centre[1] + r * a.sin()));
            if i == 0 {
                builder.move_to(at);
            } else {
                builder.line_to(at);
            }
        }
        if let Ok(path) = builder.build() {
            window.paint_path(path, color);
        }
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
            assert!(
                image::load_from_memory(&bytes).is_ok(),
                "{name} reads back as an image"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
