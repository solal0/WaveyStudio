//! wavey: the Texture Painter document. Paint an image, over a MeshPart's
//! UV map once one is open; drag that map's vertices or Smart-unwrap it;
//! Apply puts the image, and any new UVs, on the part, which the 3D view
//! beside the canvas then shows.

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex, Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::{Rgba, RgbaImage};
use wavey_dom::{Content, Ref, Variant};

use super::Shell;
use crate::tokens;

/// A new canvas's side, in pixels.
const SIDE: u32 = 1024;
const SWATCHES: [[u8; 3]; 12] = [
    [255, 255, 255],
    [0, 0, 0],
    [128, 128, 128],
    [196, 40, 28],
    [245, 205, 48],
    [75, 151, 75],
    [13, 105, 172],
    [107, 50, 124],
    [218, 133, 65],
    [105, 64, 40],
    [255, 148, 148],
    [0, 255, 255],
];
/// How near, in screen pixels, a press must land to pick up a UV vertex.
const UV_GRAB: f32 = 8.0;
/// Where applied textures and meshes are kept: `rbxasset://` + this.
const CACHE_FOLDER: &str = "wavey-local/paint";
/// Smart UV Unwrap's angle limit and island margin, Blender's defaults.
const ANGLE_LIMIT: f32 = 66.0;
const MARGIN: f32 = 0.01;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Brush,
    Eraser,
    Fill,
    Uv,
}

pub(super) struct Paint {
    image: RgbaImage,
    /// What GPUI draws of `image`; rebuilt after each change.
    picture: Option<Arc<RenderImage>>,
    stale: bool,
    tool: Tool,
    color: [u8; 4],
    radius: f32,
    uv: Option<UvMap>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The last point a stroke reached, in image pixels.
    last: Option<[f32; 2]>,
    /// The UV vertex being dragged.
    dragging: Option<usize>,
    status: Option<SharedString>,
}

impl Default for Paint {
    fn default() -> Self {
        Paint {
            image: blank(SIDE, SIDE),
            picture: None,
            stale: true,
            tool: Tool::Brush,
            color: [196, 40, 28, 255],
            radius: 8.0,
            uv: None,
            bounds: Rc::default(),
            last: None,
            dragging: None,
            status: None,
        }
    }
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

fn blank(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba([255; 4]))
}

/// A hard round dab of `color` centred on `at`.
fn stamp(image: &mut RgbaImage, at: [f32; 2], radius: f32, color: [u8; 4]) {
    let r = radius.max(0.5);
    let (w, h) = image.dimensions();
    let span = |c: f32, max: u32| {
        let lo = (c - r).floor().clamp(0.0, max as f32) as u32;
        let hi = (c + r).ceil().clamp(0.0, max as f32) as u32;
        lo..hi
    };
    for y in span(at[1], h) {
        for x in span(at[0], w) {
            let (dx, dy) = (x as f32 + 0.5 - at[0], y as f32 + 0.5 - at[1]);
            if dx * dx + dy * dy <= r * r {
                image.put_pixel(x, y, Rgba(color));
            }
        }
    }
}

/// Dabs from `from` to `to` close enough together to leave no gaps.
fn stroke(image: &mut RgbaImage, from: [f32; 2], to: [f32; 2], radius: f32, color: [u8; 4]) {
    let length = (to[0] - from[0]).hypot(to[1] - from[1]);
    let steps = (length / (radius * 0.5).max(1.0)).ceil().max(1.0) as usize;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let at = [
            from[0] + (to[0] - from[0]) * t,
            from[1] + (to[1] - from[1]) * t,
        ];
        stamp(image, at, radius, color);
    }
}

/// Recolours the area of one colour around `at`, as a paint bucket does.
fn fill(image: &mut RgbaImage, at: [u32; 2], color: [u8; 4]) {
    let (w, h) = image.dimensions();
    if at[0] >= w || at[1] >= h {
        return;
    }
    let target = image.get_pixel(at[0], at[1]).0;
    if target == color {
        return;
    }
    let mut pending = vec![at];
    while let Some([x, y]) = pending.pop() {
        if image.get_pixel(x, y).0 != target {
            continue;
        }
        image.put_pixel(x, y, Rgba(color));
        if x > 0 {
            pending.push([x - 1, y]);
        }
        if x + 1 < w {
            pending.push([x + 1, y]);
        }
        if y > 0 {
            pending.push([x, y - 1]);
        }
        if y + 1 < h {
            pending.push([x, y + 1]);
        }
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

impl Shell {
    pub(super) fn texture_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
        let local = [
            origin[0] - f32::from(laid_out.origin.x),
            origin[1] - f32::from(laid_out.origin.y),
        ];
        let picture = self.paint.picture.clone();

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
                cx.listener(|shell, event: &MouseDownEvent, _, cx| {
                    shell.paint_press(event.position, cx);
                }),
            )
            .on_mouse_move(cx.listener(|shell, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    shell.paint_drag(event.position, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|shell, _: &MouseUpEvent, _, _| shell.paint_release()),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|shell, _: &MouseUpEvent, _, _| shell.paint_release()),
            )
            .when_some(picture, |this, picture| {
                this.child(
                    img(picture)
                        .absolute()
                        .left(px(local[0]))
                        .top(px(local[1]))
                        .w(px(size.0 as f32 * scale))
                        .h(px(size.1 as f32 * scale))
                        .object_fit(ObjectFit::Fill),
                )
            })
            .child(
                canvas(
                    move |laid_out, _, _| bounds.set(laid_out),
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
            .size_full()
            .child(self.texture_toolbar(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(canvas_area)
                    .child(div().flex_1().h_full().child(self.viewport(window, cx))),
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
        let tool = |id: &'static str, label: &'static str, icon: IconName, which: Tool| {
            let handle = handle.clone();
            Button::new(id)
                .icon(icon)
                .label(label)
                .xsmall()
                .selected(self.paint.tool == which)
                .on_click(move |_, _, cx| {
                    handle.update(cx, |shell, cx| {
                        shell.paint.tool = which;
                        cx.notify();
                    })
                })
        };
        let resize = |id: &'static str, label: &'static str, factor: f32| {
            let handle = handle.clone();
            Button::new(id)
                .label(label)
                .xsmall()
                .on_click(move |_, _, cx| {
                    handle.update(cx, |shell, cx| {
                        shell.paint.radius = (shell.paint.radius * factor).clamp(1.0, 256.0);
                        cx.notify();
                    })
                })
        };
        let current = self.paint.color;
        let swatches = SWATCHES.iter().enumerate().map(|(i, &[r, g, b])| {
            let color = [r, g, b, 255];
            let picked = current == color;
            div()
                .id(("texture-swatch", i))
                .size(px(16.))
                .rounded_sm()
                .border_1()
                .border_color(if picked {
                    tokens::accent_line()
                } else {
                    tokens::border()
                })
                .bg(rgb(u32::from_be_bytes([0, r, g, b])))
                .cursor_pointer()
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.paint.color = color;
                    if shell.paint.tool == Tool::Eraser || shell.paint.tool == Tool::Uv {
                        shell.paint.tool = Tool::Brush;
                    }
                    cx.notify();
                }))
        });
        h_flex()
            .flex_wrap()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(tokens::border())
            .child(action(
                "texture-new",
                t!("wavey-texture-new"),
                Shell::new_texture,
            ))
            .child(action(
                "texture-open",
                t!("wavey-texture-open"),
                Shell::open_texture,
            ))
            .child(action(
                "texture-save",
                t!("wavey-texture-save"),
                Shell::save_texture,
            ))
            .child(div().w(px(8.)))
            .child(tool(
                "texture-brush",
                t!("wavey-texture-brush"),
                IconName::Paintbrush,
                Tool::Brush,
            ))
            .child(tool(
                "texture-eraser",
                t!("wavey-texture-eraser"),
                IconName::Eraser,
                Tool::Eraser,
            ))
            .child(tool(
                "texture-fill",
                t!("wavey-texture-fill"),
                IconName::PaintBucket,
                Tool::Fill,
            ))
            .child(tool(
                "texture-uv",
                t!("wavey-texture-edit-uv"),
                IconName::LayoutGrid,
                Tool::Uv,
            ))
            .child(resize("texture-smaller", "−", 1.0 / 1.5))
            .child(div().text_size(tokens::text_xs()).child(t!(
                "wavey-texture-size",
                size = (self.paint.radius * 2.0).round()
            )))
            .child(resize("texture-bigger", "+", 1.5))
            .children(swatches)
            .child(div().w(px(8.)))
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

    fn paint_press(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let point = self.image_point(at);
        match self.paint.tool {
            Tool::Brush | Tool::Eraser => {
                self.paint.last = None;
                self.paint_drag(at, cx);
            }
            Tool::Fill => {
                if point[0] >= 0.0 && point[1] >= 0.0 {
                    let color = self.paint.color;
                    fill(
                        &mut self.paint.image,
                        [point[0] as u32, point[1] as u32],
                        color,
                    );
                    self.paint.stale = true;
                    cx.notify();
                }
            }
            Tool::Uv => {
                let Some(map) = &self.paint.uv else {
                    return self.paint_status(t!("wavey-texture-no-uv-map"), cx);
                };
                let (_, scale) = fit(self.paint.bounds.get(), self.paint.image.dimensions());
                let (w, h) = self.paint.image.dimensions();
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
        }
    }

    fn paint_drag(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let point = self.image_point(at);
        match self.paint.tool {
            Tool::Brush | Tool::Eraser => {
                let color = match self.paint.tool {
                    Tool::Eraser => [0; 4],
                    _ => self.paint.color,
                };
                let from = self.paint.last.unwrap_or(point);
                stroke(&mut self.paint.image, from, point, self.paint.radius, color);
                self.paint.last = Some(point);
                self.paint.stale = true;
                cx.notify();
            }
            Tool::Uv => {
                let (w, h) = self.paint.image.dimensions();
                if let (Some(i), Some(map)) = (self.paint.dragging, self.paint.uv.as_mut()) {
                    map.uvs[i] = [
                        (point[0] / w as f32).clamp(0.0, 1.0),
                        (point[1] / h as f32).clamp(0.0, 1.0),
                    ];
                    map.edited = true;
                    cx.notify();
                }
            }
            Tool::Fill => {}
        }
    }

    fn paint_release(&mut self) {
        self.paint.last = None;
        self.paint.dragging = None;
    }

    fn new_texture(&mut self, cx: &mut Context<Self>) {
        let (w, h) = self.paint.image.dimensions();
        self.paint.image = blank(w, h);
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
                    shell.paint.image = image;
                    shell.paint.stale = true;
                    cx.notify();
                }
                Err(err) => shell.paint_status(t!("wavey-texture-failed", error = err), cx),
            });
        })
        .detach();
    }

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
            let saved = cx.background_spawn(async move { image.save(&path) }).await;
            let _ = shell.update(cx, |shell, cx| match saved {
                Ok(()) => shell.paint_status(t!("wavey-texture-saved", path = shown), cx),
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
        for (i, &[r, g, b]) in SWATCHES[3..9].iter().enumerate() {
            let y = h * (0.12 + 0.15 * i as f32);
            stroke(
                &mut self.paint.image,
                [0.0, y],
                [w, y + h * 0.05],
                h * 0.04,
                [r, g, b, 255],
            );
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
    /// one undo step, previewed by the 3D view at once.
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
            let mut png = Vec::new();
            self.paint
                .image
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            let texture = store("png", &png)?;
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
    use super::{blank, fill, fit, stroke};
    use gpui_kit::{point, px, size, Bounds};
    use image::Rgba;

    #[test]
    fn a_stroke_leaves_no_gap_between_its_ends() {
        let mut image = blank(64, 16);
        stroke(&mut image, [4.0, 8.0], [60.0, 8.0], 2.0, [0, 0, 0, 255]);
        assert!((4..60).all(|x| image.get_pixel(x, 8).0 == [0, 0, 0, 255]));
        assert_eq!(
            image.get_pixel(30, 1).0,
            [255; 4],
            "nothing outside the brush"
        );
    }

    #[test]
    fn a_fill_stops_at_a_line_of_another_colour() {
        let mut image = blank(16, 16);
        for y in 0..16 {
            image.put_pixel(8, y, Rgba([0, 0, 0, 255]));
        }
        fill(&mut image, [2, 2], [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(0, 15).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(8, 3).0, [0, 0, 0, 255]);
        assert_eq!(image.get_pixel(12, 3).0, [255; 4]);
    }

    #[test]
    fn an_image_fits_centred_and_whole_in_a_wide_panel() {
        let bounds = Bounds::new(point(px(100.), px(50.)), size(px(400.), px(200.)));
        let (origin, scale) = fit(bounds, (100, 100));
        assert!((scale - 1.88).abs() < 1e-4);
        assert!((origin[0] - (100.0 + (400.0 - 188.0) / 2.0)).abs() < 1e-3);
        assert!((origin[1] - (50.0 + 6.0)).abs() < 1e-3);
    }
}
