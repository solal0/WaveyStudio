//! wavey: the Mesh Editor, a document tab for one mesh at a time. Orbit
//! round it (middle or right drag, Shift to pan, the wheel to zoom), pick
//! vertices (click, Shift/Ctrl to add or toggle, drag a box), and move,
//! rotate or scale them, locked to an axis or not; delete them with their
//! faces; undo. A texture from the project, the part or a file shows on it.
//! Save writes a Wavey mesh: over the project's own `.mesh`, or as a new
//! one the parts that used the old mesh then name.

mod raster;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::RgbaImage;
use wavey_dom::Ref;

use super::{tooltip, Document, Shell};
use crate::tokens;
use raster::{Frame, Orbit};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Tool {
    #[default]
    Select,
    Move,
    Rotate,
    Scale,
}

/// (tool, element id, name key, icon, key)
const TOOLS: [(Tool, &str, &str, IconName, &str); 4] = [
    (Tool::Select, "mesh-tool-select", key!("wavey-mesh-tool-select"), IconName::MousePointer, "Q"),
    (Tool::Move, "mesh-tool-move", key!("wavey-mesh-tool-move"), IconName::Move, "G"),
    (Tool::Rotate, "mesh-tool-rotate", key!("wavey-mesh-tool-rotate"), IconName::RotateCw, "R"),
    (Tool::Scale, "mesh-tool-scale", key!("wavey-mesh-tool-scale"), IconName::Scaling, "S"),
];

/// The mesh being edited.
struct Doc {
    name: String,
    /// The content id it was read from.
    uri: String,
    /// The project file Save writes over, when it is a project `.mesh`.
    rel: Option<String>,
    /// The Roblox file it came from, kept on what Save writes.
    origin: Option<String>,
    vertices: Vec<wavey_mesh::Vertex>,
    triangles: Vec<[u32; 3]>,
    group_of: Vec<u32>,
    members: Vec<Vec<u32>>,
    edges: Vec<[u32; 2]>,
    dirty: bool,
}

impl Doc {
    fn new(name: String, uri: String, rel: Option<String>, origin: Option<String>, mesh: wavey_mesh::Mesh) -> Doc {
        let triangles = mesh.lod0().as_chunks::<3>().0.to_vec();
        let positions: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.position).collect();
        let (group_of, members) = raster::weld(&positions);
        let edges = raster::edges(&triangles, &group_of);
        Doc { name, uri, rel, origin, vertices: mesh.vertices, triangles, group_of, members, edges, dirty: false }
    }

    fn positions(&self) -> Vec<[f32; 3]> {
        self.vertices.iter().map(|v| v.position).collect()
    }

    fn group_position(&self, g: usize) -> [f32; 3] {
        self.vertices[self.members[g][0] as usize].position
    }

    fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for v in &self.vertices {
            for k in 0..3 {
                min[k] = min[k].min(v.position[k]);
                max[k] = max[k].max(v.position[k]);
            }
        }
        if min[0] > max[0] {
            ([-1.0; 3], [1.0; 3])
        } else {
            (min, max)
        }
    }

    /// The Wavey mesh bytes, normals recomputed for the moved vertices.
    fn bytes(&self) -> Vec<u8> {
        let normals = raster::normals(&self.positions(), &self.triangles);
        let vertices: Vec<wavey_mesh::Vertex> = self
            .vertices
            .iter()
            .zip(normals)
            .map(|(v, normal)| wavey_mesh::Vertex { normal, ..*v })
            .collect();
        wavey_mesh::wavey::write(&vertices, &self.triangles)
    }
}

#[derive(Clone)]
struct Snapshot {
    positions: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
}

enum Drag {
    Orbit(Point<Pixels>),
    Pan(Point<Pixels>),
    Box { from: Point<Pixels>, to: Point<Pixels>, extend: bool },
    /// `axis`: the gizmo handle pressed, which wins over X/Y/Z.
    Transform { from: Point<Pixels>, before: Vec<[f32; 3]>, pivot: [f32; 3], depth: f32, axis: Option<usize> },
}

#[derive(Default)]
pub(super) struct MeshEdit {
    doc: Option<Doc>,
    orbit: Orbit,
    tool: Tool,
    /// The axis a move, rotation or scale keeps to: 0 X, 1 Y, 2 Z.
    axis: Option<usize>,
    selected: Vec<bool>,
    xray: bool,
    hide_edges: bool,
    texture: Option<(SharedString, Arc<RgbaImage>)>,
    /// The texture's thumbnail, made again when `texture` changes.
    thumb: Option<Arc<RenderImage>>,
    thumb_of: Option<SharedString>,
    /// The part the mesh was opened from, and its texture's id.
    part: Option<(Ref, Option<String>)>,
    frame: Option<Frame>,
    picture: Option<Arc<RenderImage>>,
    /// Frame pixels per layout pixel.
    ratio: f32,
    stale: bool,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    drag: Option<Drag>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    status: Option<SharedString>,
    focus: Option<FocusHandle>,
}

impl MeshEdit {
    fn selected_groups(&self) -> impl Iterator<Item = usize> + '_ {
        self.selected.iter().enumerate().filter(|(_, s)| **s).map(|(g, _)| g)
    }

    fn snapshot(&self) -> Option<Snapshot> {
        self.doc.as_ref().map(|d| Snapshot { positions: d.positions(), triangles: d.triangles.clone() })
    }

    fn restore(&mut self, snapshot: Snapshot) {
        if let Some(doc) = &mut self.doc {
            for (v, p) in doc.vertices.iter_mut().zip(&snapshot.positions) {
                v.position = *p;
            }
            if doc.triangles != snapshot.triangles {
                doc.triangles = snapshot.triangles;
                doc.edges = raster::edges(&doc.triangles, &doc.group_of);
            }
            doc.dirty = true;
        }
        self.stale = true;
    }

    fn checkpoint(&mut self) {
        if let Some(s) = self.snapshot() {
            self.undo.push(s);
            if self.undo.len() > 64 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    fn pivot(&self) -> Option<[f32; 3]> {
        let doc = self.doc.as_ref()?;
        let mut sum = [0.0; 3];
        let mut n = 0.0;
        for g in self.selected_groups() {
            sum = raster::add(sum, doc.group_position(g));
            n += 1.0;
        }
        (n > 0.0).then(|| raster::scale(sum, 1.0 / n))
    }

    fn layout_size(&self) -> (f32, f32) {
        let b = self.bounds.get();
        (f32::from(b.size.width).max(1.0), f32::from(b.size.height).max(1.0))
    }

    /// A window point as a frame pixel.
    fn local(&self, at: Point<Pixels>) -> [f32; 2] {
        let b = self.bounds.get();
        [
            f32::from(at.x - b.origin.x) * self.ratio,
            f32::from(at.y - b.origin.y) * self.ratio,
        ]
    }

    /// The gizmo at the pivot, in window pixels: per axis a line (Move,
    /// Scale) or a ring (Rotate), about 80 px long whatever the zoom.
    fn gizmo(&self) -> Vec<(usize, Vec<[f32; 2]>)> {
        let Some(pivot) = self.pivot().filter(|_| self.tool != Tool::Select) else { return Vec::new() };
        let (w, h) = self.layout_size();
        let o = self.bounds.get().origin;
        let Some(c) = self.orbit.project(pivot, w, h) else { return Vec::new() };
        let d = self.orbit.screen_delta(80.0, 0.0, c[2], h);
        let reach = raster::dot(d, d).sqrt();
        let at = |p: [f32; 3]| self.orbit.project(p, w, h).map(|q| [f32::from(o.x) + q[0], f32::from(o.y) + q[1]]);
        let unit = |k: usize| {
            let mut a = [0.0; 3];
            a[k] = 1.0;
            a
        };
        (0..3)
            .filter_map(|k| {
                let points: Option<Vec<_>> = if self.tool == Tool::Rotate {
                    let (u, v) = (unit((k + 1) % 3), unit((k + 2) % 3));
                    (0..=48)
                        .map(|i| {
                            let (s, c) = (i as f32 / 48.0 * std::f32::consts::TAU).sin_cos();
                            at(raster::add(pivot, raster::add(raster::scale(u, reach * c), raster::scale(v, reach * s))))
                        })
                        .collect()
                } else {
                    [pivot, raster::add(pivot, raster::scale(unit(k), reach))].into_iter().map(at).collect()
                };
                points.map(|p| (k, p))
            })
            .collect()
    }

    /// The gizmo axis whose handle is within reach of `at`.
    fn gizmo_hit(&self, at: Point<Pixels>) -> Option<usize> {
        let p = [f32::from(at.x), f32::from(at.y)];
        let mut best: Option<(f32, usize)> = None;
        for (k, points) in self.gizmo() {
            for pair in points.windows(2) {
                let d = segment_distance(p, pair[0], pair[1]);
                if d < 7.0 && best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, k));
                }
            }
        }
        best.map(|(_, k)| k)
    }

    /// The vertex group nearest `at` within reach and in sight.
    fn pick(&self, at: Point<Pixels>) -> Option<usize> {
        let (doc, frame) = (self.doc.as_ref()?, self.frame.as_ref()?);
        let [x, y] = self.local(at);
        let reach = 9.0 * self.ratio;
        let mut best: Option<(f32, usize)> = None;
        for (g, members) in doc.members.iter().enumerate() {
            let Some(p) = frame.projected.get(members[0] as usize).copied().flatten() else { continue };
            let d = ((p[0] - x).powi(2) + (p[1] - y).powi(2)).sqrt();
            if d > reach || !(self.xray || frame.visible(p)) {
                continue;
            }
            // Nearest on screen, the front one of a stack.
            let score = d + p[2] * 1e-3;
            if best.is_none_or(|(s, _)| score < s) {
                best = Some((score, g));
            }
        }
        best.map(|(_, g)| g)
    }
}

impl Shell {
    pub(super) fn mesh_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let focus = self.mesh.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        self.render_mesh_frame(window, cx);
        let canvas_focus = focus.clone();
        let body = match &self.mesh.doc {
            Some(_) => self.mesh_canvas(canvas_focus, cx).into_any_element(),
            None => self.mesh_empty(cx).into_any_element(),
        };
        let status = self.mesh.status.clone().unwrap_or_else(|| match &self.mesh.doc {
            Some(_) => t!("wavey-mesh-hint").into(),
            None => SharedString::default(),
        });
        v_flex()
            .id("mesh-editor")
            .relative()
            .size_full()
            .track_focus(&focus)
            .on_key_down(cx.listener(|shell, e: &KeyDownEvent, window, cx| {
                let canvas = shell.mesh.focus.as_ref().is_some_and(|f| f.is_focused(window));
                if canvas && shell.mesh_key(&e.keystroke, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.mesh_tools(cx))
                    .child(body)
                    .when(self.mesh.doc.is_some(), |row| row.child(self.mesh_side(cx))),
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

    /// Draws the frame again when the mesh, the camera or the size changed.
    fn render_mesh_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let m = &mut self.mesh;
        let label = m.texture.as_ref().map(|(l, _)| l.clone());
        if m.thumb_of != label || (m.thumb.is_none() && m.texture.is_some()) {
            let fresh = m.texture.as_ref().and_then(|(_, t)| {
                let (w, h) = t.dimensions();
                crate::render_image::to_render_image(t.as_raw().clone(), w, h)
            });
            if let Some(old) = std::mem::replace(&mut m.thumb, fresh) {
                cx.drop_image(old, Some(window));
            }
            m.thumb_of = label;
        }
        let Some(doc) = &m.doc else { return };
        let (w, h) = m.layout_size();
        // Sharp on a scaled screen, within a pixel budget that stays quick.
        let ratio = window.scale_factor().min((1_600_000.0 / (w * h)).sqrt()).max(0.25);
        let (fw, fh) = ((w * ratio).round().max(1.0) as u32, (h * ratio).round().max(1.0) as u32);
        let resized = m.frame.as_ref().is_none_or(|f| (f.width, f.height) != (fw, fh));
        if !m.stale && !resized {
            return;
        }
        let positions = doc.positions();
        let uvs: Vec<[f32; 2]> = doc.vertices.iter().map(|v| v.uv).collect();
        let floor = doc.bounds().0[1];
        let texture = m.texture.as_ref().map(|(_, t)| t.as_ref());
        let frame = raster::render(&m.orbit, fw, fh, &positions, &uvs, &doc.triangles, texture, floor);
        let fresh = crate::render_image::to_render_image(frame.rgba.clone(), fw, fh);
        if let Some(old) = std::mem::replace(&mut m.picture, fresh) {
            cx.drop_image(old, Some(window));
        }
        m.frame = Some(frame);
        m.ratio = ratio;
        m.stale = false;
    }

    fn mesh_canvas(&self, focus: FocusHandle, cx: &mut Context<Self>) -> impl IntoElement {
        let m = &self.mesh;
        let bounds = m.bounds.clone();
        let origin = bounds.get().origin;
        let ratio = m.ratio.max(0.01);
        let to_screen = |p: [f32; 3]| [f32::from(origin.x) + p[0] / ratio, f32::from(origin.y) + p[1] / ratio];
        let (mut lines, mut dots, mut picked) = (Vec::new(), Vec::new(), Vec::new());
        if let (Some(doc), Some(frame)) = (&m.doc, &m.frame) {
            let shown = |g: u32| -> Option<[f32; 3]> {
                let p = frame.projected.get(doc.members[g as usize][0] as usize).copied().flatten()?;
                (m.xray || frame.visible(p)).then_some(p)
            };
            if !m.hide_edges {
                for [a, b] in &doc.edges {
                    if let (Some(pa), Some(pb)) = (shown(*a), shown(*b)) {
                        lines.push([to_screen(pa), to_screen(pb)]);
                    }
                }
            }
            for g in 0..doc.members.len() {
                if let Some(p) = shown(g as u32) {
                    if m.selected.get(g).copied().unwrap_or(false) {
                        picked.push(to_screen(p));
                    } else {
                        dots.push(to_screen(p));
                    }
                }
            }
        }
        let marquee = match &m.drag {
            Some(Drag::Box { from, to, .. }) => Some((*from, *to)),
            _ => None,
        };
        let held = match &m.drag {
            Some(Drag::Transform { axis, .. }) => axis.or(m.axis),
            _ => m.axis,
        };
        let gizmo = (m.tool, m.gizmo(), held);
        let picture = m.picture.clone();
        let cursor_focus = focus.clone();
        div()
            .id("mesh-canvas")
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .bg(tokens::black())
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |shell, e: &MouseDownEvent, window, cx| {
                    window.focus(&cursor_focus, cx);
                    shell.mesh_press(e.position, e.modifiers, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|shell, e: &MouseDownEvent, _, cx| shell.mesh_view_press(e.position, e.modifiers.shift, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|shell, e: &MouseDownEvent, _, cx| shell.mesh_view_press(e.position, e.modifiers.shift, cx)),
            )
            .on_mouse_move(cx.listener(|shell, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button.is_some() {
                    shell.mesh_drag(e.position, cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|shell, _: &MouseUpEvent, _, cx| shell.mesh_release(cx)))
            .on_mouse_up(MouseButton::Middle, cx.listener(|shell, _: &MouseUpEvent, _, cx| shell.mesh_release(cx)))
            .on_mouse_up(MouseButton::Right, cx.listener(|shell, _: &MouseUpEvent, _, cx| shell.mesh_release(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|shell, _: &MouseUpEvent, _, cx| shell.mesh_release(cx)))
            .on_scroll_wheel(cx.listener(|shell, e: &ScrollWheelEvent, window, cx| {
                let dy = f32::from(e.delta.pixel_delta(window.line_height()).y);
                shell.mesh.orbit.zoom((1.0 - dy * 0.002).clamp(0.5, 2.0));
                shell.mesh.stale = true;
                cx.notify();
            }))
            .child(
                canvas(
                    move |laid_out, window, _| {
                        // The frame is drawn at the size laid out: once it changes, again.
                        if bounds.get() != laid_out {
                            bounds.set(laid_out);
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                    .absolute()
                    .size_full(),
            )
            .when_some(picture, |this, picture| {
                this.child(img(picture).absolute().size_full().object_fit(ObjectFit::Fill))
            })
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        paint_overlay(&lines, &dots, &picked, marquee, window);
                        paint_gizmo(gizmo.0, &gizmo.1, gizmo.2, window);
                    },
                )
                .absolute()
                .size_full(),
            )
    }

    fn mesh_empty(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let meshpart = self
            .selected()
            .and_then(|r| self.dom.get(r))
            .is_some_and(|i| i.class() == "MeshPart");
        v_flex()
            .flex_1()
            .h_full()
            .items_center()
            .justify_center()
            .gap_3()
            .bg(tokens::black())
            .text_color(tokens::text2())
            .child(Icon::new(IconName::Box).size(px(40.)).text_color(tokens::text3()))
            .child(div().text_size(tokens::text_sm()).child(t!("wavey-mesh-empty")))
            .child(
                h_flex()
                    .gap_2()
                    .when(meshpart, |row| {
                        row.child(
                            crate::launcher::ui::button("mesh-open-part", t!("wavey-mesh-open-part"), crate::launcher::ui::Weight::Primary, true)
                                .on_click(cx.listener(|shell, _, _, cx| shell.mesh_open_selected(cx))),
                        )
                    })
                    .child(
                        crate::launcher::ui::button("mesh-open-file", t!("wavey-mesh-open-file"), crate::launcher::ui::Weight::Secondary, true)
                            .on_click(cx.listener(|shell, _, _, cx| shell.mesh_open_file(cx))),
                    ),
            )
    }

    fn mesh_tools(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.mesh.tool;
        let axis = self.mesh.axis;
        let button = |id: &'static str, tip: SharedString, active: bool| {
            div()
                .id(id)
                .size(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(tokens::radius())
                .cursor_pointer()
                .when(active, |this| this.bg(tokens::accent_line()))
                .hover(|this| this.bg(tokens::field_select()))
                .tooltip(move |window, cx| tooltip::text(tip.clone(), window, cx))
        };
        v_flex()
            .flex_none()
            .w(px(40.))
            .h_full()
            .gap_1()
            .py_2()
            .items_center()
            .border_r_1()
            .border_color(tokens::border())
            .children(TOOLS.iter().map(|&(tool, id, name, icon, key)| {
                let tip: SharedString = format!("{} ({key})", crate::i18n::text(name)).into();
                button(id, tip, tool == current)
                    .child(Icon::new(icon).size(px(16.)))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.mesh.tool = tool;
                        cx.notify();
                    }))
            }))
            .child(div().w(px(24.)).h(px(1.)).my_1().bg(tokens::border()))
            .children([("mesh-axis-x", "X", 0usize), ("mesh-axis-y", "Y", 1), ("mesh-axis-z", "Z", 2)].map(|(id, label, k)| {
                let tip: SharedString = format!("{} ({label})", t!("wavey-mesh-axis", axis = label)).into();
                let color = [rgb(0xe5484d), rgb(0x46a758), rgb(0x3e8ef7)][k];
                button(id, tip, axis == Some(k))
                    .text_size(tokens::text_xs())
                    .font_weight(FontWeight::BOLD)
                    .text_color(color)
                    .child(label)
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.mesh.axis = if shell.mesh.axis == Some(k) { None } else { Some(k) };
                        cx.notify();
                    }))
            }))
            .child(div().w(px(24.)).h(px(1.)).my_1().bg(tokens::border()))
            .child(
                button("mesh-delete", format!("{} (Delete)", t!("wavey-mesh-delete")).into(), false)
                    .child(Icon::new(IconName::Trash).size(px(16.)))
                    .on_click(cx.listener(|shell, _, _, cx| shell.mesh_delete(cx))),
            )
            .child(
                button("mesh-frame", format!("{} (F)", t!("wavey-mesh-frame")).into(), false)
                    .child(Icon::new(IconName::Focus).size(px(16.)))
                    .on_click(cx.listener(|shell, _, _, cx| shell.mesh_frame(cx))),
            )
    }

    fn mesh_side(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let m = &self.mesh;
        let heading = |text: &'static str| {
            div()
                .pt_2()
                .text_size(tokens::text_xs())
                .text_color(tokens::text3())
                .child(text)
        };
        let toggle = |check: Stateful<Div>, label: &'static str| {
            h_flex().gap_2().items_center().text_size(tokens::text_sm()).child(check).child(label)
        };
        let row = |id: SharedString, label: SharedString, active: bool| {
            h_flex()
                .id(id)
                .w_full()
                .h(px(26.))
                .px_2()
                .gap_2()
                .items_center()
                .rounded(tokens::radius())
                .cursor_pointer()
                .text_size(tokens::text_sm())
                .when(active, |r| r.bg(tokens::accent_line()))
                .when(!active, |r| r.hover(|h| h.bg(tokens::field_select())))
                .child(Icon::new(IconName::Image).size(px(14.)).text_color(tokens::text2()))
                .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(label))
        };
        let current = m.texture.as_ref().map(|(name, _)| name.clone());
        let images: Vec<(String, String)> = self
            .asset_manager
            .project
            .iter()
            .filter(|r| r.kind == wavey_project::Kind::Texture)
            .map(|r| (r.path.clone(), wavey_assets::project::uri(&r.guid, None)))
            .collect();
        let part_texture = m.part.as_ref().and_then(|(_, t)| t.clone());
        let mut list = v_flex().gap(px(1.)).child(
            row("mesh-tex-none".into(), t!("wavey-mesh-texture-none").into(), current.is_none())
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.mesh.texture = None;
                    shell.mesh.stale = true;
                    cx.notify();
                })),
        );
        if let Some(uri) = part_texture {
            let label: SharedString = t!("wavey-mesh-texture-part").into();
            let active = current.as_ref() == Some(&label);
            list = list.child(
                row("mesh-tex-part".into(), label.clone(), active)
                    .on_click(cx.listener(move |shell, _, _, cx| shell.mesh_load_texture(label.clone(), uri.clone(), cx))),
            );
        }
        for (i, (path, uri)) in images.into_iter().enumerate() {
            let label: SharedString = path.rsplit('/').next().unwrap_or(&path).to_owned().into();
            let active = current.as_ref() == Some(&label);
            list = list.child(
                row(format!("mesh-tex-{i}").into(), label.clone(), active)
                    .tooltip({
                        let path = path.clone();
                        move |window, cx| tooltip::text(path.clone(), window, cx)
                    })
                    .on_click(cx.listener(move |shell, _, _, cx| shell.mesh_load_texture(label.clone(), uri.clone(), cx))),
            );
        }
        let facts = m.doc.as_ref().map(|doc| {
            let picked = m.selected_groups().count();
            t!(
                "wavey-mesh-facts",
                vertices = doc.members.len(),
                triangles = doc.triangles.len(),
                selected = picked
            )
        });
        let title = m.doc.as_ref().map(|d| {
            if d.dirty {
                format!("{} •", d.name)
            } else {
                d.name.clone()
            }
        });
        let has_doc = m.doc.is_some();
        v_flex()
            .id("mesh-side")
            .flex_none()
            .w(px(230.))
            .h_full()
            .p_2()
            .gap_1()
            .border_l_1()
            .border_color(tokens::border())
            .overflow_y_scroll()
            .children(title.map(|t| div().text_size(tokens::text_sm()).font_weight(FontWeight::SEMIBOLD).child(t)))
            .children(facts.map(|f| div().text_size(tokens::text_xs()).text_color(tokens::text2()).child(f)))
            .when(has_doc, |side| {
                side.child(
                    h_flex()
                        .gap_1()
                        .pt_1()
                        .child(
                            crate::launcher::ui::button("mesh-save", t!("wavey-mesh-save"), crate::launcher::ui::Weight::Primary, true)
                                .flex_1()
                                .on_click(cx.listener(|shell, _, _, cx| shell.mesh_save(cx))),
                        )
                        .child(
                            crate::launcher::ui::button("mesh-open", t!("wavey-mesh-open-file"), crate::launcher::ui::Weight::Secondary, true)
                                .on_click(cx.listener(|shell, _, _, cx| shell.mesh_open_file(cx))),
                        ),
                )
            })
            .child(heading(t!("wavey-mesh-view")))
            .child(toggle(
                super::rows::checkbox("mesh-edges", !m.hide_edges, cx.listener(|shell, _, _, cx| {
                    shell.mesh.hide_edges = !shell.mesh.hide_edges;
                    cx.notify();
                })),
                t!("wavey-mesh-edges"),
            ))
            .child(toggle(
                super::rows::checkbox("mesh-xray", m.xray, cx.listener(|shell, _, _, cx| {
                    shell.mesh.xray = !shell.mesh.xray;
                    cx.notify();
                })),
                t!("wavey-mesh-xray"),
            ))
            .child(
                h_flex()
                    .gap_1()
                    .pt_1()
                    .children([("mesh-view-front", t!("wavey-mesh-front"), 0.0f32, 0.0f32), ("mesh-view-right", t!("wavey-mesh-right"), std::f32::consts::FRAC_PI_2, 0.0), ("mesh-view-top", t!("wavey-mesh-top"), 0.0, 1.55)].map(
                        |(id, label, yaw, pitch)| {
                            crate::launcher::ui::button(id, label, crate::launcher::ui::Weight::Ghost, true)
                                .flex_1()
                                .on_click(cx.listener(move |shell, _, _, cx| {
                                    shell.mesh.orbit.yaw = yaw;
                                    shell.mesh.orbit.pitch = pitch;
                                    shell.mesh.stale = true;
                                    cx.notify();
                                }))
                        },
                    )),
            )
            .child(heading(t!("wavey-mesh-texture")))
            .when_some(m.thumb.clone().filter(|_| m.texture.is_some()), |side, thumb| {
                side.child(
                    div()
                        .w_full()
                        .h(px(120.))
                        .rounded(tokens::radius())
                        .overflow_hidden()
                        .bg(tokens::black())
                        .child(img(thumb).size_full().object_fit(ObjectFit::Contain)),
                )
            })
            .child(list)
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        crate::launcher::ui::button("mesh-tex-new", t!("wavey-mesh-texture-new"), crate::launcher::ui::Weight::Ghost, true)
                            .flex_1()
                            .on_click(cx.listener(|shell, _, _, cx| shell.mesh_new_texture(cx))),
                    )
                    .child(
                        crate::launcher::ui::button("mesh-tex-file", t!("wavey-mesh-texture-file"), crate::launcher::ui::Weight::Ghost, true)
                            .flex_1()
                            .on_click(cx.listener(|shell, _, _, cx| shell.mesh_texture_file(cx))),
                    ),
            )
    }

    /// New texture: the Texture Painter, a blank canvas over this mesh's
    /// UV map (as it is now, unsaved moves included).
    fn mesh_new_texture(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.mesh.doc else { return };
        let name = doc.name.clone();
        match wavey_mesh::parse(&doc.bytes()) {
            Ok(mesh) => self.paint_new_for_mesh(name, mesh, cx),
            Err(err) => self.mesh_status(err.to_string(), cx),
        }
    }

    fn mesh_status(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.mesh.status = Some(text.into());
        cx.notify();
    }

    fn mesh_press(&mut self, at: Point<Pixels>, modifiers: Modifiers, cx: &mut Context<Self>) {
        if self.mesh.doc.is_none() {
            return;
        }
        if modifiers.alt {
            return self.mesh_view_press(at, modifiers.shift, cx);
        }
        // A gizmo handle first: it drags the selection along its axis.
        let handle = self.mesh.gizmo_hit(at);
        let hit = if handle.is_some() { None } else { self.mesh.pick(at) };
        let tool = self.mesh.tool;
        let extend = modifiers.shift || modifiers.control;
        if let Some(g) = hit {
            let was = self.mesh.selected[g];
            if modifiers.control || (modifiers.shift && was && tool == Tool::Select) {
                self.mesh.selected[g] = !was;
            } else if modifiers.shift || (was && tool != Tool::Select) {
                self.mesh.selected[g] = true;
            } else {
                self.mesh.selected.iter_mut().for_each(|s| *s = false);
                self.mesh.selected[g] = true;
            }
        }
        // Move drags the vertex pressed; Rotate and Scale drag anywhere else
        // (a press on a vertex picks it, Shift on empty space boxes).
        let transform = handle.is_some()
            || match tool {
                Tool::Select => false,
                Tool::Move => hit.is_some(),
                Tool::Rotate | Tool::Scale => hit.is_none() && !modifiers.shift,
            };
        self.mesh.drag = match self.mesh.pivot().filter(|_| transform) {
            Some(pivot) => {
                let (_, h) = self.mesh.layout_size();
                let depth = self
                    .mesh
                    .orbit
                    .project(pivot, 1.0, h)
                    .map_or(self.mesh.orbit.distance, |p| p[2]);
                let before = self.mesh.doc.as_ref().map(Doc::positions).unwrap_or_default();
                Some(Drag::Transform { from: at, before, pivot, depth, axis: handle })
            }
            None if hit.is_none() => Some(Drag::Box { from: at, to: at, extend }),
            None => None,
        };
        cx.notify();
    }

    fn mesh_view_press(&mut self, at: Point<Pixels>, pan: bool, cx: &mut Context<Self>) {
        self.mesh.drag = Some(if pan { Drag::Pan(at) } else { Drag::Orbit(at) });
        cx.stop_propagation();
    }

    fn mesh_drag(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let (_, h) = self.mesh.layout_size();
        let m = &mut self.mesh;
        match &mut m.drag {
            Some(Drag::Orbit(last)) => {
                let d = at - *last;
                m.orbit.turn(f32::from(d.x), f32::from(d.y));
                *last = at;
                m.stale = true;
            }
            Some(Drag::Pan(last)) => {
                let d = at - *last;
                m.orbit.pan(f32::from(d.x), f32::from(d.y), h);
                *last = at;
                m.stale = true;
            }
            Some(Drag::Box { to, .. }) => *to = at,
            Some(Drag::Transform { from, before, pivot, depth, axis }) => {
                let d = at - *from;
                let (dx, dy) = (f32::from(d.x), f32::from(d.y));
                let (pivot, depth) = (*pivot, *depth);
                let before = before.clone();
                let tool = m.tool;
                let axis = axis.or(m.axis).map(|k| {
                    let mut a = [0.0; 3];
                    a[k] = 1.0;
                    a
                });
                let orbit = m.orbit;
                let groups: Vec<usize> = m.selected_groups().collect();
                let Some(doc) = &mut m.doc else { return };
                let map = |p: [f32; 3]| -> [f32; 3] {
                    match tool {
                        Tool::Move => {
                            let delta = orbit.screen_delta(dx, dy, depth, h);
                            match axis {
                                Some(a) => {
                                    // Along the axis as it runs on screen.
                                    let (pa, pb) = (orbit.project(pivot, 1.0, h), orbit.project(raster::add(pivot, a), 1.0, h));
                                    match (pa, pb) {
                                        (Some(pa), Some(pb)) => {
                                            let s = [pb[0] - pa[0], pb[1] - pa[1]];
                                            let len2 = s[0] * s[0] + s[1] * s[1];
                                            if len2 < 1e-6 {
                                                p
                                            } else {
                                                raster::add(p, raster::scale(a, (dx * s[0] + dy * s[1]) / len2))
                                            }
                                        }
                                        _ => raster::add(p, raster::scale(a, raster::dot(delta, a))),
                                    }
                                }
                                None => raster::add(p, delta),
                            }
                        }
                        Tool::Scale => {
                            let f = (1.0 + dx / 150.0).max(0.01);
                            let v = raster::sub(p, pivot);
                            let v = match axis {
                                Some(a) => raster::add(v, raster::scale(a, raster::dot(v, a) * (f - 1.0))),
                                None => raster::scale(v, f),
                            };
                            raster::add(pivot, v)
                        }
                        Tool::Rotate => {
                            let along = axis.unwrap_or_else(|| orbit.basis().3);
                            raster::rotate(p, pivot, along, dx * 0.01)
                        }
                        Tool::Select => p,
                    }
                };
                for g in groups {
                    for &i in &doc.members[g] {
                        doc.vertices[i as usize].position = map(before[i as usize]);
                    }
                }
                doc.dirty = true;
                m.stale = true;
            }
            None => return,
        }
        cx.notify();
    }

    fn mesh_release(&mut self, cx: &mut Context<Self>) {
        match self.mesh.drag.take() {
            Some(Drag::Box { from, to, extend }) => {
                let m = &mut self.mesh;
                let (a, b) = (m.local(from), m.local(to));
                let (lo, hi) = ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]);
                let tiny = hi[0] - lo[0] < 3.0 && hi[1] - lo[1] < 3.0;
                if !extend {
                    m.selected.iter_mut().for_each(|s| *s = false);
                }
                if let (Some(doc), Some(frame), false) = (&m.doc, &m.frame, tiny) {
                    for (g, members) in doc.members.iter().enumerate() {
                        let Some(p) = frame.projected.get(members[0] as usize).copied().flatten() else { continue };
                        let inside = p[0] >= lo[0] && p[0] <= hi[0] && p[1] >= lo[1] && p[1] <= hi[1];
                        if inside && (m.xray || frame.visible(p)) {
                            m.selected[g] = true;
                        }
                    }
                }
            }
            Some(Drag::Transform { before, .. }) => {
                let moved = self.mesh.doc.as_ref().is_some_and(|d| d.positions() != before);
                if moved {
                    let triangles = self.mesh.doc.as_ref().map(|d| d.triangles.clone()).unwrap_or_default();
                    self.mesh.undo.push(Snapshot { positions: before, triangles });
                    self.mesh.redo.clear();
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn mesh_key(&mut self, key: &Keystroke, cx: &mut Context<Self>) -> bool {
        let m = &mut self.mesh;
        if m.doc.is_none() {
            return false;
        }
        let ctrl = key.modifiers.control || key.modifiers.platform;
        match key.key.as_str() {
            "q" if !ctrl => m.tool = Tool::Select,
            "g" if !ctrl => m.tool = Tool::Move,
            "r" if !ctrl => m.tool = Tool::Rotate,
            "s" if !ctrl => m.tool = Tool::Scale,
            "x" | "y" | "z" if !ctrl && !key.modifiers.alt => {
                let k = match key.key.as_str() {
                    "x" => 0,
                    "y" => 1,
                    _ => 2,
                };
                m.axis = if m.axis == Some(k) { None } else { Some(k) };
            }
            "z" if key.modifiers.alt => m.xray = !m.xray,
            "a" if key.modifiers.alt => m.selected.iter_mut().for_each(|s| *s = false),
            "a" => m.selected.iter_mut().for_each(|s| *s = true),
            "i" if ctrl => m.selected.iter_mut().for_each(|s| *s = !*s),
            "f" | "." => {
                self.mesh_frame(cx);
                return true;
            }
            "delete" | "backspace" => {
                self.mesh_delete(cx);
                return true;
            }
            "1" | "3" | "7" => {
                let (yaw, pitch) = match key.key.as_str() {
                    "1" => (0.0, 0.0),
                    "3" => (std::f32::consts::FRAC_PI_2, 0.0),
                    _ => (0.0, 1.55),
                };
                m.orbit.yaw = yaw;
                m.orbit.pitch = pitch;
                m.stale = true;
            }
            "escape" if m.drag.is_some() => {
                if let Some(Drag::Transform { before, .. }) = m.drag.take() {
                    if let Some(doc) = &mut m.doc {
                        for (v, p) in doc.vertices.iter_mut().zip(before) {
                            v.position = p;
                        }
                    }
                    m.stale = true;
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Frame: the selection, or the whole mesh, filling the view.
    fn mesh_frame(&mut self, cx: &mut Context<Self>) {
        let m = &mut self.mesh;
        let Some(doc) = &m.doc else { return };
        let picked: Vec<[f32; 3]> = m.selected_groups().map(|g| doc.group_position(g)).collect();
        let (min, max) = if picked.len() > 1 {
            let mut min = [f32::INFINITY; 3];
            let mut max = [f32::NEG_INFINITY; 3];
            for p in &picked {
                for k in 0..3 {
                    min[k] = min[k].min(p[k]);
                    max[k] = max[k].max(p[k]);
                }
            }
            (min, max)
        } else if let [p] = picked.as_slice() {
            let r = 0.5;
            (raster::sub(*p, [r; 3]), raster::add(*p, [r; 3]))
        } else {
            doc.bounds()
        };
        m.orbit = Orbit::framing(min, max, m.orbit);
        m.stale = true;
        cx.notify();
    }

    /// Delete: the selected vertices' faces go.
    fn mesh_delete(&mut self, cx: &mut Context<Self>) {
        if self.mesh.selected_groups().next().is_none() {
            return;
        }
        self.mesh.checkpoint();
        let m = &mut self.mesh;
        let Some(doc) = &mut m.doc else { return };
        let before = doc.triangles.len();
        doc.triangles.retain(|t| t.iter().all(|&i| !m.selected[doc.group_of[i as usize] as usize]));
        doc.edges = raster::edges(&doc.triangles, &doc.group_of);
        doc.dirty = true;
        let gone = before - doc.triangles.len();
        m.selected.iter_mut().for_each(|s| *s = false);
        m.stale = true;
        self.mesh_status(tn!(gone, "wavey-mesh-deleted"), cx);
    }

    /// The upper half of the vertices picked, for the scripted screenshots.
    /// The scripted steps' tool pick.
    pub(super) fn mesh_debug_tool(&mut self, name: &str, cx: &mut Context<Self>) {
        self.mesh.tool = match name {
            "move" => Tool::Move,
            "rotate" => Tool::Rotate,
            "scale" => Tool::Scale,
            _ => Tool::Select,
        };
        cx.notify();
    }

    pub(super) fn mesh_select_some(&mut self, cx: &mut Context<Self>) {
        let m = &mut self.mesh;
        let Some(doc) = &m.doc else { return };
        let (min, max) = doc.bounds();
        let middle = (min[1] + max[1]) / 2.0;
        for (g, s) in m.selected.iter_mut().enumerate() {
            *s = doc.group_position(g)[1] > middle;
        }
        m.tool = Tool::Move;
        cx.notify();
    }

    pub(super) fn undo_mesh(&mut self, cx: &mut Context<Self>) -> bool {
        if self.document != Document::Mesh {
            return false;
        }
        let Some(snapshot) = self.mesh.undo.pop() else { return false };
        if let Some(now) = self.mesh.snapshot() {
            self.mesh.redo.push(now);
        }
        self.mesh.restore(snapshot);
        cx.notify();
        true
    }

    pub(super) fn redo_mesh(&mut self, cx: &mut Context<Self>) -> bool {
        if self.document != Document::Mesh {
            return false;
        }
        let Some(snapshot) = self.mesh.redo.pop() else { return false };
        if let Some(now) = self.mesh.snapshot() {
            self.mesh.undo.push(now);
        }
        self.mesh.restore(snapshot);
        cx.notify();
        true
    }

    /// Opens `uri` in the Mesh Editor; `rel` is the project `.mesh` it is,
    /// `part` the MeshPart it came from with its texture.
    pub(in crate::shell) fn edit_mesh(
        &mut self,
        name: String,
        uri: String,
        rel: Option<String>,
        part: Option<(Ref, Option<String>)>,
        cx: &mut Context<Self>,
    ) {
        self.set_document(Document::Mesh, cx);
        // The texture list names the project's images.
        if self.asset_manager.project.is_empty() {
            self.refresh_project_files(cx);
        }
        self.mesh_status(t!("wavey-mesh-loading", name = name.clone()), cx);
        let texture = part.as_ref().and_then(|(_, t)| t.clone());
        let place = self.path.clone();
        cx.spawn(async move |shell, cx| {
            let read = cx
                .background_spawn(async move {
                    let (mesh, image) = super::texture_paint::read_uv_map(&uri, texture)?;
                    // A project file keeps the Roblox file it was copied from.
                    let origin = rel.as_ref().and_then(|rel| {
                        let open = crate::wavey::project::of_place(&place)?;
                        open.project().library().get(rel)?.roblox_origin().map(str::to_owned)
                    });
                    let roblox = matches!(wavey_assets::AssetRef::parse(&uri), Ok(wavey_assets::AssetRef::Id(_)))
                        || super::asset_manager::roblox::roblox_native(&uri).is_some();
                    let origin = origin.or_else(|| roblox.then(|| uri.clone()));
                    Ok::<_, String>((Doc::new(name, uri, rel, origin, mesh), image))
                })
                .await;
            let _ = shell.update(cx, |shell, cx| match read {
                Ok((doc, image)) => {
                    let m = &mut shell.mesh;
                    m.selected = vec![false; doc.members.len()];
                    let (min, max) = doc.bounds();
                    m.orbit = Orbit::framing(min, max, Orbit::default());
                    m.undo.clear();
                    m.redo.clear();
                    m.part = part;
                    m.texture = image.map(|i| (t!("wavey-mesh-texture-part").into(), Arc::new(i)));
                    m.status = None;
                    m.doc = Some(doc);
                    m.stale = true;
                    cx.notify();
                }
                Err(err) => shell.mesh_status(t!("wavey-mesh-failed", error = err), cx),
            });
        })
        .detach();
    }

    /// The selected MeshPart's mesh and texture.
    pub(super) fn mesh_open_selected(&mut self, cx: &mut Context<Self>) {
        let Some(part) = self.selected().filter(|&r| self.dom.get(r).is_some_and(|i| i.class() == "MeshPart")) else {
            return self.mesh_status(t!("wavey-texture-no-meshpart"), cx);
        };
        let instance = self.dom.get(part).expect("checked above");
        let properties = instance.properties();
        let Some(uri) = super::texture_paint::uri_of(properties, "MeshId", "MeshContent") else {
            return self.mesh_status(t!("wavey-texture-no-meshpart"), cx);
        };
        let texture = super::texture_paint::uri_of(properties, "TextureID", "TextureContent");
        let name = instance.name().to_owned();
        let rel = self.project_mesh_file(&uri);
        self.edit_mesh(name, uri, rel, Some((part, texture)), cx);
    }

    /// The project `.mesh` file a `waveyasset://` id names, if it is one.
    fn project_mesh_file(&self, uri: &str) -> Option<String> {
        let Ok(wavey_assets::AssetRef::Wavey { guid, key: None }) = wavey_assets::AssetRef::parse(uri) else {
            return None;
        };
        self.asset_manager
            .project
            .iter()
            .find(|r| r.guid == guid && r.path.to_ascii_lowercase().ends_with(".mesh"))
            .map(|r| r.path.clone())
    }

    /// Open…: a `.mesh` from the project's assets, or anywhere.
    pub(super) fn mesh_open_file(&mut self, cx: &mut Context<Self>) {
        let start = wavey_project::Project::find(&self.path)
            .map(|root| root.join("assets"))
            .filter(|dir| dir.is_dir());
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("wavey-mesh-open-file").into()),
        };
        let picked = match start {
            Some(dir) => crate::file_picker::prompt_for_paths_in(cx, options, dir),
            None => crate::file_picker::prompt_for_paths(cx, options),
        };
        let root = wavey_project::Project::find(&self.path);
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = shell.update(cx, |shell, cx| {
                let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let rel = root.as_ref().and_then(|root| path.strip_prefix(root).ok()).map(|r| {
                    r.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
                });
                let in_project = rel.as_ref().and_then(|rel| shell.asset_manager.project.iter().find(|r| &r.path == rel));
                match in_project {
                    Some(row) => {
                        let uri = wavey_assets::project::uri(&row.guid, None);
                        let rel = row.path.to_ascii_lowercase().ends_with(".mesh").then(|| row.path.clone());
                        shell.edit_mesh(name, uri, rel, None, cx);
                    }
                    None => shell.mesh_open_path(name, path, cx),
                }
            });
        })
        .detach();
    }

    /// A mesh file outside the project: Save puts a copy in.
    fn mesh_open_path(&mut self, name: String, path: std::path::PathBuf, cx: &mut Context<Self>) {
        self.set_document(Document::Mesh, cx);
        match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| wavey_mesh::parse(&b).map_err(|e| e.to_string())) {
            Ok(mesh) => {
                let doc = Doc::new(name, String::new(), None, None, mesh);
                let m = &mut self.mesh;
                m.selected = vec![false; doc.members.len()];
                let (min, max) = doc.bounds();
                m.orbit = Orbit::framing(min, max, Orbit::default());
                m.undo.clear();
                m.redo.clear();
                m.part = None;
                m.status = None;
                m.doc = Some(doc);
                m.stale = true;
                cx.notify();
            }
            Err(err) => self.mesh_status(t!("wavey-mesh-failed", error = err), cx),
        }
    }

    fn mesh_load_texture(&mut self, label: SharedString, uri: String, cx: &mut Context<Self>) {
        cx.spawn(async move |shell, cx| {
            let read = cx
                .background_spawn(async move {
                    let bytes = super::texture_paint::fetch(&uri)?;
                    image::load_from_memory(&bytes).map(|i| i.to_rgba8()).map_err(|e| e.to_string())
                })
                .await;
            let _ = shell.update(cx, |shell, cx| match read {
                Ok(image) => {
                    shell.mesh.texture = Some((label, Arc::new(image)));
                    shell.mesh.stale = true;
                    cx.notify();
                }
                Err(err) => shell.mesh_status(t!("wavey-mesh-texture-failed", error = err), cx),
            });
        })
        .detach();
    }

    /// From file…: any image, shown on the mesh only.
    fn mesh_texture_file(&mut self, cx: &mut Context<Self>) {
        let picked = crate::file_picker::prompt_for_paths(
            cx,
            PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(t!("wavey-mesh-texture-file").into()) },
        );
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let label: SharedString = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().into();
            let read = cx
                .background_spawn(async move { image::open(&path).map(|i| i.to_rgba8()).map_err(|e| e.to_string()) })
                .await;
            let _ = shell.update(cx, |shell, cx| match read {
                Ok(image) => {
                    shell.mesh.texture = Some((label, Arc::new(image)));
                    shell.mesh.stale = true;
                    cx.notify();
                }
                Err(err) => shell.mesh_status(t!("wavey-mesh-texture-failed", error = err), cx),
            });
        })
        .detach();
    }

    /// Save: over the project's `.mesh`, or a new one the old mesh's users
    /// then name.
    fn mesh_save(&mut self, cx: &mut Context<Self>) {
        if !self.require_project(t!("wavey-mesh-save-action"), Shell::mesh_save, cx) {
            return;
        }
        let Some(doc) = &self.mesh.doc else { return };
        let bytes = doc.bytes();
        let place = self.path.clone();
        if let Some(rel) = doc.rel.clone() {
            let origin = doc.origin.clone();
            cx.spawn(async move |shell, cx| {
                let done = cx
                    .background_spawn(async move {
                        let open = crate::wavey::project::of_place(&place).ok_or_else(|| t!("waveyproject-not-open").to_owned())?;
                        let temp = std::env::temp_dir().join(format!("wavey-mesh-{}.mesh", std::process::id()));
                        std::fs::write(&temp, &bytes).map_err(|e| e.to_string())?;
                        let result = open.with(|project| {
                            project.replace_source(&rel, &temp)?;
                            project.set_roblox_origin(&rel, origin.as_deref())
                        });
                        let _ = std::fs::remove_file(&temp);
                        result.map(|_| rel)
                    })
                    .await;
                let _ = shell.update(cx, |shell, cx| shell.mesh_saved(done, None, cx));
            })
            .detach();
            return;
        }
        // A new file, named where it goes.
        let root = wavey_project::Project::find(&self.path);
        let folder = root.as_ref().map(|r| r.join("assets").join("meshes")).filter(|d| d.is_dir() || std::fs::create_dir_all(d).is_ok());
        let Some(folder) = folder else { return };
        let suggested = format!("{}.mesh", doc.name);
        let picked = crate::file_picker::prompt_for_new_path(cx, &folder, Some(&suggested));
        let (old_uri, origin) = (doc.uri.clone(), doc.origin.clone());
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(path))) = picked.await else { return };
            let done = cx
                .background_spawn(async move {
                    let open = crate::wavey::project::of_place(&place).ok_or_else(|| t!("waveyproject-not-open").to_owned())?;
                    let dest = path.parent().and_then(|p| open.project().relative(p)).ok_or_else(|| t!("wavey-assets-outside-project").to_owned())?;
                    let mut name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    if !name.to_ascii_lowercase().ends_with(".mesh") {
                        name.push_str(".mesh");
                    }
                    let temp_dir = std::env::temp_dir().join(format!("wavey-mesh-{}", std::process::id()));
                    std::fs::create_dir_all(&temp_dir).map_err(|e| e.to_string())?;
                    let temp = temp_dir.join(&name);
                    std::fs::write(&temp, &bytes).map_err(|e| e.to_string())?;
                    let summary = open.import_once(std::slice::from_ref(&temp), &dest);
                    let _ = std::fs::remove_file(&temp);
                    let summary = summary?;
                    if let Some((_, why)) = summary.failed.first() {
                        return Err(why.clone());
                    }
                    let rel = summary
                        .imported
                        .first()
                        .map(|item| item.path.clone())
                        .or_else(|| summary.referenced.first().map(|(_, p)| p.clone()))
                        .ok_or_else(|| t!("wavey-roblox-not-imported").to_owned())?;
                    if origin.is_some() {
                        open.with(|project| project.set_roblox_origin(&rel, origin.as_deref()))?;
                    }
                    Ok(rel)
                })
                .await;
            let _ = shell.update(cx, |shell, cx| shell.mesh_saved(done, Some(old_uri), cx));
        })
        .detach();
    }

    fn mesh_saved(&mut self, done: Result<String, String>, old_uri: Option<String>, cx: &mut Context<Self>) {
        let rel = match done {
            Ok(rel) => rel,
            Err(err) => return self.mesh_status(t!("wavey-mesh-save-failed", error = err), cx),
        };
        let guid = crate::wavey::project::of_place(&self.path)
            .and_then(|open| open.project().library().get(&rel))
            .map(|meta| meta.guid);
        let mut repointed = 0;
        if let (Some(guid), Some(old)) = (&guid, old_uri.filter(|u| !u.is_empty())) {
            let uri = wavey_assets::project::uri(guid, None);
            repointed = self.repoint_roblox_uses(&old, &uri, cx);
            if let Some(doc) = &mut self.mesh.doc {
                doc.uri = uri;
            }
        }
        if let Some(doc) = &mut self.mesh.doc {
            doc.rel = Some(rel.clone());
            doc.dirty = false;
        }
        self.refresh_project_files(cx);
        self.mesh_status(t!("wavey-mesh-saved", path = rel, parts = repointed), cx);
    }
}

/// How far `p` is from the segment `a`-`b`.
fn segment_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if len2 < 1e-6 { 0.0 } else { ((ap[0] * ab[0] + ap[1] * ab[1]) / len2).clamp(0.0, 1.0) };
    let (dx, dy) = (ap[0] - ab[0] * t, ap[1] - ab[1] * t);
    (dx * dx + dy * dy).sqrt()
}

/// The gizmo: X red, Y green, Z blue, the axis held yellow; Move's lines
/// end in an arrow, Scale's in a square.
fn paint_gizmo(tool: Tool, axes: &[(usize, Vec<[f32; 2]>)], held: Option<usize>, window: &mut Window) {
    const COLORS: [u32; 3] = [0xe5484d, 0x46c35a, 0x3e8ef7];
    for (k, points) in axes {
        let color = if held == Some(*k) { rgb(0xffd23f) } else { rgb(COLORS[*k]) };
        let mut builder = PathBuilder::stroke(px(2.));
        builder.move_to(point(px(points[0][0]), px(points[0][1])));
        for p in &points[1..] {
            builder.line_to(point(px(p[0]), px(p[1])));
        }
        let (Some(a), Some(b)) = (points.first(), points.last()) else { continue };
        if tool == Tool::Move {
            // Two barbs back from the tip.
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = (dx * dx + dy * dy).sqrt().max(1e-3);
            let (ux, uy) = (dx / len * 9.0, dy / len * 9.0);
            for (sx, sy) in [(-uy * 0.5, ux * 0.5), (uy * 0.5, -ux * 0.5)] {
                builder.move_to(point(px(b[0]), px(b[1])));
                builder.line_to(point(px(b[0] - ux + sx), px(b[1] - uy + sy)));
            }
        }
        if let Ok(path) = builder.build() {
            window.paint_path(path, color);
        }
        if tool == Tool::Scale {
            window.paint_quad(gpui_kit::fill(Bounds::new(point(px(b[0] - 4.), px(b[1] - 4.)), size(px(8.), px(8.))), color));
        }
    }
}

fn paint_overlay(
    lines: &[[[f32; 2]; 2]],
    dots: &[[f32; 2]],
    picked: &[[f32; 2]],
    marquee: Option<(Point<Pixels>, Point<Pixels>)>,
    window: &mut Window,
) {
    if !lines.is_empty() {
        let mut builder = PathBuilder::stroke(px(1.));
        for [a, b] in lines {
            builder.move_to(point(px(a[0]), px(a[1])));
            builder.line_to(point(px(b[0]), px(b[1])));
        }
        if let Ok(path) = builder.build() {
            window.paint_path(path, rgba(0x10101090));
        }
    }
    let dot = |at: &[f32; 2], r: f32, color: Rgba| {
        gpui_kit::fill(Bounds::new(point(px(at[0] - r), px(at[1] - r)), size(px(r * 2.), px(r * 2.))), color)
    };
    for d in dots {
        window.paint_quad(dot(d, 1.5, rgb(0x101010)));
    }
    for d in picked {
        window.paint_quad(dot(d, 2.5, rgb(0xffa020)));
    }
    if let Some((a, b)) = marquee {
        let bounds = Bounds::from_corners(
            point(a.x.min(b.x), a.y.min(b.y)),
            point(a.x.max(b.x), a.y.max(b.y)),
        );
        window.paint_quad(gpui_kit::fill(bounds, rgba(0x3e8ef722)).border_widths(px(1.)).border_color(rgb(0x3e8ef7)));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_press_beside_a_handle_is_measured_to_its_nearest_point() {
        let d = super::segment_distance;
        assert_eq!(d([5.0, 3.0], [0.0, 0.0], [10.0, 0.0]), 3.0);
        assert_eq!(d([14.0, 3.0], [0.0, 0.0], [10.0, 0.0]), 5.0);
        assert_eq!(d([1.0, 1.0], [2.0, 2.0], [2.0, 2.0]), 2f32.sqrt());
    }
}
