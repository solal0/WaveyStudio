//! wavey: the Texture Painter's pop-ups. The colour picker is Photoshop's:
//! a saturation × brightness square, a hue strip and an alpha strip, the
//! new colour over the current one, and a hex field. A layer's right-click
//! menu and its Properties; a stroking tool's right-click brush settings
//! (size, hardness, opacity and the tip's shape).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::dialogs::Dialog;
use super::draw::Tip;
use super::filters::Filter;
use super::layers::Blend;
use super::{hex_of, rgb_of, setting, Tool};
use crate::launcher::ui::{self, Weight};
use crate::shell::menu::{self, MenuId};
use crate::shell::{tooltip, Shell};
use crate::tokens;

/// The colour picker's state while it is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ColorDialog {
    /// Editing the secondary colour rather than the primary.
    secondary: bool,
    /// Hue 0..360, saturation and brightness 0..1. Kept, not re-derived
    /// from the colour, so a grey keeps the hue it was dragged from.
    hsv: [f32; 3],
    alpha: f32,
    /// The colour before the picker opened, to compare with and go back to.
    old: [u8; 4],
}

impl ColorDialog {
    fn of(color: [u8; 4], secondary: bool) -> ColorDialog {
        ColorDialog {
            secondary,
            hsv: rgb_to_hsv([color[0], color[1], color[2]]),
            alpha: f32::from(color[3]) / 255.0,
            old: color,
        }
    }

    pub(super) fn color(&self) -> [u8; 4] {
        let [r, g, b] = hsv_to_rgb(self.hsv);
        [r, g, b, (self.alpha * 255.0).round() as u8]
    }
}

/// What a press on the picker is dragging.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Square,
    Hue,
    Alpha,
}

/// The picker's drawn strips and where they sit, kept across frames.
#[derive(Default)]
pub(super) struct Picker {
    drag: Option<Part>,
    bounds: [Rc<Cell<Bounds<Pixels>>>; 3],
    /// The square for a hue (in tenths of a degree).
    square: Option<(u32, Arc<RenderImage>)>,
    hue: Option<Arc<RenderImage>>,
    /// The alpha strip for a colour.
    alpha: Option<([u8; 3], Arc<RenderImage>)>,
}

/// Hue 0..360, saturation and value 0..1.
pub(super) fn rgb_to_hsv([r, g, b]: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = [r, g, b].map(|c| f32::from(c) / 255.0);
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let saturation = if max == 0.0 { 0.0 } else { delta / max };
    [hue, saturation, max]
}

pub(super) fn hsv_to_rgb([h, s, v]: [f32; 3]) -> [u8; 3] {
    let c = v * s;
    let sector = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r, g, b].map(|channel| ((channel + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

const SQUARE_SIDE: u32 = 128;
const STRIP: (u32, u32) = (8, 180);

fn square_pixels(hue: f32) -> Vec<u8> {
    let n = SQUARE_SIDE - 1;
    (0..SQUARE_SIDE)
        .flat_map(|y| {
            (0..SQUARE_SIDE).flat_map(move |x| {
                let [r, g, b] = hsv_to_rgb([hue, x as f32 / n as f32, 1.0 - y as f32 / n as f32]);
                [r, g, b, 255]
            })
        })
        .collect()
}

fn hue_pixels() -> Vec<u8> {
    (0..STRIP.1)
        .flat_map(|y| {
            let [r, g, b] = hsv_to_rgb([y as f32 / (STRIP.1 - 1) as f32 * 360.0, 1.0, 1.0]);
            (0..STRIP.0).flat_map(move |_| [r, g, b, 255])
        })
        .collect()
}

/// `rgb` fading from opaque (top) to clear, over a checkerboard.
fn alpha_pixels(rgb: [u8; 3]) -> Vec<u8> {
    (0..STRIP.1)
        .flat_map(|y| {
            let a = 1.0 - y as f32 / (STRIP.1 - 1) as f32;
            (0..STRIP.0).flat_map(move |x| {
                let check = if (x / 4 + y / 4) % 2 == 0 { 204.0 } else { 255.0 };
                rgb.map(|c| (f32::from(c) * a + check * (1.0 - a)).round() as u8)
                    .into_iter()
                    .chain([255])
            })
        })
        .collect()
}

/// A press-and-drag area recording where it was laid out.
fn tracked(cell: &Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    let cell = cell.clone();
    canvas(move |bounds, _, _| cell.set(bounds), |_, _, _, _| {})
        .absolute()
        .size_full()
}

fn swap_image(slot: &mut Option<Arc<RenderImage>>, fresh: Option<Arc<RenderImage>>, window: &mut Window, cx: &mut App) {
    if let Some(old) = std::mem::replace(slot, fresh) {
        cx.drop_image(old, Some(window));
    }
}

impl Shell {
    // ---- colour picker -------------------------------------------------

    /// A colour chip's click: the picker, for that colour.
    pub(super) fn open_color_dialog(&mut self, secondary: bool, cx: &mut Context<Self>) {
        let color = if secondary { self.paint.secondary } else { self.paint.primary };
        self.paint.picker.drag = None;
        self.open_paint_dialog(Dialog::Color(ColorDialog::of(color, secondary)), cx);
    }

    fn color_state(&self) -> Option<ColorDialog> {
        match &self.paint.dialog {
            Some(Dialog::Color(state)) => Some(*state),
            _ => None,
        }
    }

    /// The picker's colour is now `state`'s; the hex field follows.
    pub(super) fn set_picked(&mut self, state: ColorDialog, window: &mut Window, cx: &mut Context<Self>) {
        self.paint.dialog = Some(Dialog::Color(state));
        if let Some(inputs) = &self.paint.inputs {
            let hex = hex_of(state.color());
            inputs.hex.update(cx, |input, cx| input.set_value(hex, window, cx));
        }
        cx.notify();
    }

    /// The hex field's Enter.
    pub(super) fn picked_hex(&mut self, color: [u8; 4], window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.color_state() {
            let mut next = ColorDialog::of(color, state.secondary);
            next.old = state.old;
            self.set_picked(next, window, cx);
        }
    }

    fn picker_drag(&mut self, part: Part, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut state) = self.color_state() else {
            return;
        };
        let index = part as usize;
        let bounds = self.paint.picker.bounds[index].get();
        if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
            return;
        }
        let fx = ((at.x - bounds.origin.x) / bounds.size.width).clamp(0.0, 1.0);
        let fy = ((at.y - bounds.origin.y) / bounds.size.height).clamp(0.0, 1.0);
        match part {
            Part::Square => {
                state.hsv[1] = fx;
                state.hsv[2] = 1.0 - fy;
            }
            Part::Hue => state.hsv[0] = (fy * 360.0).min(359.9),
            Part::Alpha => state.alpha = 1.0 - fy,
        }
        self.set_picked(state, window, cx);
    }

    fn confirm_color(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.color_state() else {
            return;
        };
        self.close_texture_dialog(cx);
        if state.secondary {
            self.paint.secondary = state.color();
            cx.notify();
        } else {
            self.sync_primary(state.color(), window, cx);
        }
    }

    /// The picker's images for `state`, remade when its hue or colour moved.
    fn refresh_picker(&mut self, state: ColorDialog, window: &mut Window, cx: &mut Context<Self>) {
        let picker = &mut self.paint.picker;
        let key = (state.hsv[0] * 10.0).round() as u32;
        if picker.square.as_ref().is_none_or(|(at, _)| *at != key) {
            let fresh = crate::render_image::to_render_image(square_pixels(state.hsv[0]), SQUARE_SIDE, SQUARE_SIDE);
            let mut slot = picker.square.take().map(|(_, image)| image);
            swap_image(&mut slot, None, window, cx);
            picker.square = fresh.map(|image| (key, image));
        }
        if picker.hue.is_none() {
            picker.hue = crate::render_image::to_render_image(hue_pixels(), STRIP.0, STRIP.1);
        }
        let [r, g, b, _] = state.color();
        if picker.alpha.as_ref().is_none_or(|(at, _)| *at != [r, g, b]) {
            let fresh = crate::render_image::to_render_image(alpha_pixels([r, g, b]), STRIP.0, STRIP.1);
            let mut slot = picker.alpha.take().map(|(_, image)| image);
            swap_image(&mut slot, None, window, cx);
            picker.alpha = fresh.map(|image| ([r, g, b], image));
        }
    }

    pub(super) fn color_dialog(&mut self, state: ColorDialog, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.refresh_picker(state, window, cx);
        let picker = &self.paint.picker;
        let side = px(200.);
        let strip = |id: &'static str, part: Part, image: Option<Arc<RenderImage>>, marker: f32, cx: &mut Context<Self>| {
            div()
                .id(id)
                .relative()
                .w(px(20.))
                .h(side)
                .rounded(px(3.))
                .overflow_hidden()
                .border_1()
                .border_color(tokens::border())
                .cursor_pointer()
                .child(tracked(&self.paint.picker.bounds[part as usize]))
                .when_some(image, |this, image| {
                    this.child(img(image).absolute().size_full().object_fit(ObjectFit::Fill))
                })
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .h(px(3.))
                        .top(side * marker - px(1.5))
                        .border_1()
                        .border_color(gpui_kit::white())
                        .bg(gpui_kit::black().opacity(0.4)),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                        shell.paint.picker.drag = Some(part);
                        shell.picker_drag(part, event.position, window, cx);
                    }),
                )
        };
        let square = div()
            .id("texture-color-square")
            .relative()
            .size(side)
            .rounded(px(3.))
            .overflow_hidden()
            .border_1()
            .border_color(tokens::border())
            .cursor_crosshair()
            .child(tracked(&picker.bounds[Part::Square as usize]))
            .when_some(picker.square.as_ref().map(|(_, image)| image.clone()), |this, image| {
                this.child(img(image).absolute().size_full().object_fit(ObjectFit::Fill))
            })
            .child(
                div()
                    .absolute()
                    .size(px(12.))
                    .left(side * state.hsv[1] - px(6.))
                    .top(side * (1.0 - state.hsv[2]) - px(6.))
                    .rounded_full()
                    .border_2()
                    .border_color(if state.hsv[2] > 0.6 && state.hsv[1] < 0.4 {
                        gpui_kit::black()
                    } else {
                        gpui_kit::white()
                    }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|shell, event: &MouseDownEvent, window, cx| {
                    shell.paint.picker.drag = Some(Part::Square);
                    shell.picker_drag(Part::Square, event.position, window, cx);
                }),
            );
        let hue_image = picker.hue.clone();
        let alpha_image = picker.alpha.as_ref().map(|(_, image)| image.clone());
        let hue = strip("texture-color-hue", Part::Hue, hue_image, state.hsv[0] / 360.0, cx);
        let alpha = strip("texture-color-alpha", Part::Alpha, alpha_image, 1.0 - state.alpha, cx);
        let color = state.color();
        let old = state.old;
        let swatch = |id: &'static str, color: [u8; 4]| div().id(id).w(px(72.)).h(px(34.)).bg(rgb_of(color));
        let readout = |text: String| {
            div()
                .text_size(tokens::text_xs())
                .text_color(tokens::text2())
                .child(text)
        };
        let hex = self.paint.inputs.as_ref().map(|inputs| inputs.hex.clone());
        let values = v_flex()
            .gap_2()
            .child(
                v_flex()
                    .w(px(74.))
                    .rounded(px(3.))
                    .overflow_hidden()
                    .border_1()
                    .border_color(tokens::border())
                    .child(swatch("texture-color-new", color))
                    .child(
                        swatch("texture-color-old", old)
                            .cursor_pointer()
                            .tooltip(|window, cx| tooltip::text(t!("wavey-texture-color-current"), window, cx))
                            .on_click(cx.listener(move |shell, _, window, cx| {
                                if let Some(state) = shell.color_state() {
                                    let mut back = ColorDialog::of(state.old, state.secondary);
                                    back.old = state.old;
                                    shell.set_picked(back, window, cx);
                                }
                            })),
                    ),
            )
            .child(readout(t!("wavey-texture-color-new-current").to_owned()))
            .when_some(hex, |this, hex| {
                this.child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(readout("#".to_owned()))
                        .child(div().w(px(84.)).child(Input::new(&hex).xsmall())),
                )
            })
            .child(readout(format!("R {}  G {}  B {}", color[0], color[1], color[2])))
            .child(readout(format!(
                "H {}°  S {}%  B {}%",
                state.hsv[0].round(),
                (state.hsv[1] * 100.0).round(),
                (state.hsv[2] * 100.0).round()
            )))
            .child(readout(format!("A {}%", (state.alpha * 100.0).round())));
        let body = h_flex()
            .mt(px(14.))
            .px(px(20.))
            .gap_3()
            .items_start()
            .child(square)
            .child(hue)
            .child(alpha)
            .child(values)
            .into_any_element();
        div()
            .size_full()
            .on_mouse_move(cx.listener(|shell, event: &MouseMoveEvent, window, cx| {
                if let (Some(part), Some(MouseButton::Left)) = (shell.paint.picker.drag, event.pressed_button) {
                    shell.picker_drag(part, event.position, window, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|shell, _: &MouseUpEvent, _, _| shell.paint.picker.drag = None),
            )
            .child(ui::dialog(
                560.,
                ui::dialog_glyph("palette", ui::accent(), tokens::accent_soft()),
                if state.secondary {
                    t!("wavey-texture-color-secondary")
                } else {
                    t!("wavey-texture-color-primary")
                },
                t!("wavey-texture-color-describe"),
                Some(body),
                vec![
                    ui::button("texture-color-cancel", t!("wavey-texture-cancel"), Weight::Secondary, false)
                        .on_click(cx.listener(|shell, _, _, cx| {
                            shell.close_texture_dialog(cx);
                        }))
                        .into_any_element(),
                    ui::button("texture-color-ok", t!("wavey-texture-ok"), Weight::Primary, false)
                        .on_click(cx.listener(|shell, _, window, cx| shell.confirm_color(window, cx)))
                        .into_any_element(),
                ],
            ))
            .into_any_element()
    }

    // ---- layers --------------------------------------------------------

    /// A layer row's right-click: that layer becomes the active one and
    /// its menu opens at the pointer.
    pub(super) fn open_layer_menu(
        &mut self,
        index: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_layer(index, cx);
        self.paint.menu_at = at;
        menu::focus_for_pointer_menu(self, MenuId::TextureLayerMenu, window, cx);
        cx.notify();
    }

    pub(super) fn layer_menu(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = &self.paint;
        let layer = p.layers.get(p.active)?;
        let filters = Filter::ALL
            .into_iter()
            .map(|filter| menu::item(filter.label()).on_click(move |shell, cx| shell.apply_filter(filter, cx)))
            .collect();
        // Rows that can't act are hidden, as every menu does.
        let off = |item: menu::Item, off: bool| if off { item.disabled() } else { item };
        let items = vec![
            menu::item(t!("wavey-texture-layer-properties")).on_click(|shell, cx| shell.open_layer_dialog(cx)),
            menu::item(t!("wavey-texture-layer-rename")).on_click(|shell, cx| shell.open_layer_dialog(cx)),
            menu::separator(),
            menu::item(t!("wavey-texture-layer-duplicate")).on_click(Shell::duplicate_layer),
            off(menu::item(t!("wavey-texture-layer-delete")).on_click(Shell::delete_layer), p.layers.len() < 2),
            off(menu::item(t!("wavey-texture-merge-down")).on_click(Shell::merge_down), p.active == 0),
            menu::separator(),
            menu::item(t!("wavey-texture-layer-fill")).on_click(|shell, cx| {
                let color = shell.paint.primary;
                shell.fill_layer(color, false, cx)
            }),
            menu::item(t!("wavey-texture-layer-clear")).on_click(|shell, cx| shell.fill_layer([0; 4], true, cx)),
            menu::submenu(t!("wavey-texture-filter"), filters),
            menu::separator(),
            menu::item(if layer.visible {
                t!("wavey-texture-layer-hide")
            } else {
                t!("wavey-texture-layer-show")
            })
            .on_click(|shell, cx| {
                let active = shell.paint.active;
                shell.toggle_layer(active, cx)
            }),
        ];
        menu::at_pointer(self, MenuId::TextureLayerMenu, p.menu_at, items, window, cx)
    }

    /// The active layer filled with `color` where the selection reaches
    /// (everywhere without one); `replace` writes it outright (Clear),
    /// otherwise it is laid over what is there.
    pub(super) fn fill_layer(&mut self, color: [u8; 4], replace: bool, cx: &mut Context<Self>) {
        self.paint_checkpoint();
        let p = &mut self.paint;
        let selection = p.selection.clone();
        for (i, pixel) in p.image.pixels_mut().enumerate() {
            let reach = selection.as_ref().map_or(1.0, |s| f32::from(s[i]) / 255.0);
            let amount = if replace {
                reach
            } else {
                reach * f32::from(color[3]) / 255.0
            };
            if amount <= 0.0 {
                continue;
            }
            let target = if replace { color } else { [color[0], color[1], color[2], 255] };
            for k in 0..4 {
                let old = f32::from(pixel.0[k]);
                let new = if !replace && k == 3 {
                    old + (255.0 - old) * amount
                } else {
                    old + (f32::from(target[k]) - old) * amount
                };
                pixel.0[k] = new.round().clamp(0.0, 255.0) as u8;
            }
        }
        p.stale = true;
        cx.notify();
    }

    fn open_layer_dialog(&mut self, cx: &mut Context<Self>) {
        let active = self.paint.active;
        self.open_paint_dialog(Dialog::Layer(active), cx);
    }

    pub(super) fn confirm_layer(&mut self, cx: &mut Context<Self>) {
        let (Some(Dialog::Layer(index)), Some(inputs)) = (&self.paint.dialog, &self.paint.inputs) else {
            return;
        };
        let (index, name) = (*index, inputs.name.read(cx).value().trim().to_owned());
        if let Some(layer) = self.paint.layers.get_mut(index).filter(|_| !name.is_empty()) {
            layer.name = name;
        }
        self.close_texture_dialog(cx);
    }

    pub(super) fn layer_dialog(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = &self.paint;
        let (Some(layer), Some(inputs), Some(controls)) = (p.layers.get(index), &p.inputs, &p.controls) else {
            return div().into_any_element();
        };
        let label = |text: &'static str| {
            div()
                .text_size(tokens::text_xs())
                .text_color(tokens::text2())
                .child(text)
        };
        let chip = |id: (&'static str, usize), text: &'static str, on: bool| {
            crate::shell::chrome::button(id, text, on)
        };
        let blends = h_flex().flex_wrap().gap_1().children(Blend::ALL.into_iter().enumerate().map(|(i, blend)| {
            chip(("texture-layer-blend", i), blend.label(), layer.blend == blend)
                .on_click(cx.listener(move |shell, _, _, cx| shell.set_blend(blend, cx)))
        }));
        let filters = h_flex().flex_wrap().gap_1().children(Filter::ALL.into_iter().enumerate().map(|(i, filter)| {
            chip(("texture-layer-filter", i), filter.label(), false)
                .on_click(cx.listener(move |shell, _, _, cx| shell.apply_filter(filter, cx)))
        }));
        let primary = p.primary;
        let body = v_flex()
            .mt(px(14.))
            .px(px(20.))
            .gap_2()
            .child(label(t!("wavey-texture-layer-name")))
            .child(
                div()
                    .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _, cx| {
                        if event.keystroke.key == "enter" {
                            shell.confirm_layer(cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(Input::new(&inputs.name).small()),
            )
            .child(setting(
                t!("wavey-texture-layer-opacity", value = (layer.opacity * 100.0).round()),
                &controls.layer_opacity,
            ))
            .child(label(t!("wavey-texture-layer-blend")))
            .child(blends)
            .child(label(t!("wavey-texture-layer-fill-color")))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .id("texture-layer-fill-chip")
                            .size(px(22.))
                            .rounded_sm()
                            .border_1()
                            .border_color(tokens::border())
                            .bg(rgb_of(primary)),
                    )
                    .child(
                        crate::shell::chrome::button("texture-layer-fill", t!("wavey-texture-layer-fill"), false)
                            .on_click(cx.listener(move |shell, _, _, cx| shell.fill_layer(primary, false, cx))),
                    )
                    .child(
                        crate::shell::chrome::button("texture-layer-clear", t!("wavey-texture-layer-clear"), false)
                            .on_click(cx.listener(|shell, _, _, cx| shell.fill_layer([0; 4], true, cx))),
                    ),
            )
            .child(label(t!("wavey-texture-filter")))
            .child(filters)
            .into_any_element();
        ui::dialog(
            460.,
            ui::dialog_glyph("layers", ui::accent(), tokens::accent_soft()),
            t!("wavey-texture-layer-properties-title"),
            t!("wavey-texture-layer-properties-describe"),
            Some(body),
            vec![
                ui::button("texture-layer-ok", t!("wavey-texture-ok"), Weight::Primary, false)
                    .on_click(cx.listener(|shell, _, _, cx| shell.confirm_layer(cx)))
                    .into_any_element(),
            ],
        )
        .into_any_element()
    }

    /// `RBX_STUDIO_ANIMATION`'s `texture-dialog=color|layer|brush|layer-menu`.
    pub(in crate::shell) fn debug_paint_popup(&mut self, what: &str, cx: &mut Context<Self>) {
        let at = point(px(700.), px(300.));
        match what {
            "color" => self.open_color_dialog(false, cx),
            "layer" => self.open_layer_dialog(cx),
            "layer-menu" => {
                self.paint.menu_at = at;
                self.open_menu = Some(MenuId::TextureLayerMenu);
                cx.notify();
            }
            _ => {
                self.paint.tool = Tool::Brush;
                self.open_brush_popup(at, cx);
            }
        }
    }

    // ---- brush ---------------------------------------------------------

    /// The tip buttons, for the side panel and the right-click pop-up.
    pub(super) fn tip_row(&self, id: &'static str, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.paint.tip;
        h_flex().gap_1().children(Tip::ALL.into_iter().enumerate().map(move |(i, tip)| {
            let (icon, name) = match tip {
                Tip::Round => ("circle", t!("wavey-texture-tip-round")),
                Tip::Square => ("square", t!("wavey-texture-tip-square")),
                Tip::Diamond => ("diamond", t!("wavey-texture-tip-diamond")),
                Tip::Flat => ("slash", t!("wavey-texture-tip-flat")),
            };
            div()
                .id((id, i))
                .size(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(tokens::radius())
                .cursor_pointer()
                .when(tip == current, |this| this.bg(tokens::accent_line()))
                .hover(|this| this.bg(tokens::field_select()))
                .child(ui::icon(icon, 14.))
                .tooltip(move |window, cx| tooltip::text(name, window, cx))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.paint.tip = tip;
                    cx.notify();
                }))
        }))
    }

    /// The canvas's right-click with a stroking tool: the brush's settings
    /// at the pointer.
    pub(super) fn open_brush_popup(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if !matches!(self.paint.tool, Tool::Brush | Tool::Eraser | Tool::Blur) {
            return false;
        }
        self.paint.brush_at = Some(at);
        cx.notify();
        true
    }

    pub(super) fn brush_popup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = &self.paint;
        let at = p.brush_at?;
        let controls = p.controls.as_ref()?;
        let card = v_flex()
            .id("texture-brush-popup")
            .w(px(232.))
            .gap_2()
            .p_3()
            .rounded(px(8.))
            .border_1()
            .border_color(tokens::border2())
            .bg(ui::panel())
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(|shell, _, _, cx| {
                shell.paint.brush_at = None;
                cx.notify();
            }))
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    shell.paint.brush_at = None;
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .child(setting(t!("wavey-texture-size", size = (p.radius * 2.0).round()), &controls.size))
            .child(setting(
                t!("wavey-texture-hardness", value = (p.hardness * 100.0).round()),
                &controls.hardness,
            ))
            .when(p.tool != Tool::Blur, |this| {
                this.child(setting(
                    t!("wavey-texture-opacity", value = (p.opacity * 100.0).round()),
                    &controls.opacity,
                ))
            })
            .child(
                div()
                    .text_size(tokens::text_xs())
                    .text_color(tokens::text2())
                    .child(t!("wavey-texture-tip")),
            )
            .child(self.tip_row("texture-popup-tip", cx));
        Some(deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(card)).with_priority(2).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::{hsv_to_rgb, rgb_to_hsv};

    #[test]
    fn hsv_round_trips_the_primaries_and_greys() {
        for rgb in [[255, 0, 0], [0, 255, 0], [0, 0, 255], [196, 40, 28], [128, 128, 128], [0, 0, 0], [255, 255, 255]] {
            assert_eq!(hsv_to_rgb(rgb_to_hsv(rgb)), rgb, "{rgb:?}");
        }
        assert_eq!(rgb_to_hsv([0, 0, 255])[0], 240.0);
        assert_eq!(hsv_to_rgb([359.9, 1.0, 1.0])[0], 255);
    }
}
