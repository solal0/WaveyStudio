//! wavey: the Texture Painter's menus along the top, its side panel
//! (colours, the tool's settings, filters, UVs, layers) and what they do to
//! the layer stack and the selection.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::{imageops, RgbaImage};

use super::dialogs::Purpose;
use super::filters::{self, Filter};
use super::layers::{self, Blend, Layer};
use super::{heading, rgb_of, setting, Snapshot, Tool, TOOLS};
use crate::shell::chrome::Trigger;
use crate::shell::menu::{self, MenuId};
use crate::shell::{tooltip, Shell};
use crate::shortcuts::{self, Command};
use crate::tokens;

impl Shell {
    pub(super) fn snapshot(&self) -> Snapshot {
        let p = &self.paint;
        Snapshot {
            image: p.image.clone(),
            layers: p.layers.clone(),
            active: p.active,
        }
    }

    pub(super) fn restore(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        let p = &mut self.paint;
        p.image = snapshot.image;
        p.layers = snapshot.layers;
        p.active = snapshot.active;
        p.layer_synced = false;
        p.stale = true;
        self.fit_selection();
        cx.notify();
    }

    /// Every visible layer stacked: what the canvas shows and Save writes.
    pub(super) fn flattened(&self) -> RgbaImage {
        let p = &self.paint;
        // shortcut: recomposites the whole stack each stroke step; cache
        // the layers under and over the active one if big stacks lag.
        if p.layers.len() == 1 && p.layers[0].visible && p.layers[0].opacity >= 1.0 {
            return p.image.clone();
        }
        let (w, h) = p.image.dimensions();
        let mut out = RgbaImage::new(w, h);
        for (i, layer) in p.layers.iter().enumerate() {
            if layer.visible {
                let image = if i == p.active {
                    &p.image
                } else {
                    &layer.image
                };
                layers::composite(&mut out, image, layer.opacity, layer.blend);
            }
        }
        out
    }

    /// A one-layer document of `image`, its size the canvas's.
    pub(super) fn replace_document(&mut self, image: RgbaImage, cx: &mut Context<Self>) {
        self.paint_checkpoint();
        let p = &mut self.paint;
        p.image = image;
        p.layers = vec![Layer::new(
            t!("wavey-texture-layer-background").to_owned(),
            RgbaImage::new(0, 0),
        )];
        p.active = 0;
        p.layer_synced = false;
        p.selection = None;
        p.selection_stale = true;
        p.stale = true;
        cx.notify();
    }

    /// `image` as a new layer over the active one, scaled down to fit the
    /// canvas if it is bigger, centred.
    pub(super) fn place_layer(&mut self, name: String, image: RgbaImage, cx: &mut Context<Self>) {
        self.paint_checkpoint();
        let (w, h) = self.paint.image.dimensions();
        let (image, x, y) = super::dialogs::fitted(&image, w, h);
        let mut layer = RgbaImage::new(w, h);
        imageops::overlay(&mut layer, &image, x, y);
        self.insert_layer(Layer::new(name, layer), cx);
    }

    /// `layer` over the active one, made active.
    fn insert_layer(&mut self, layer: Layer, cx: &mut Context<Self>) {
        let p = &mut self.paint;
        let at = p.active + 1;
        p.layers.insert(at, layer);
        self.select_layer(at, cx);
    }

    /// Makes layer `index` the one the tools draw on.
    pub(super) fn select_layer(&mut self, index: usize, cx: &mut Context<Self>) {
        let p = &mut self.paint;
        if index >= p.layers.len() {
            return;
        }
        if index != p.active {
            if let Some(old) = p.layers.get_mut(p.active) {
                old.image = std::mem::replace(&mut p.image, RgbaImage::new(0, 0));
            }
            p.image = std::mem::replace(&mut p.layers[index].image, RgbaImage::new(0, 0));
            p.active = index;
        }
        p.layer_synced = false;
        p.stale = true;
        cx.notify();
    }

    pub(in crate::shell) fn add_paint_layer(&mut self, cx: &mut Context<Self>) {
        self.paint_checkpoint();
        let (w, h) = self.paint.image.dimensions();
        let name = t!("wavey-texture-layer-n", n = self.paint.layers.len() + 1);
        self.insert_layer(Layer::new(name, RgbaImage::new(w, h)), cx);
    }

    pub(super) fn duplicate_layer(&mut self, cx: &mut Context<Self>) {
        self.paint_checkpoint();
        let p = &self.paint;
        let mut copy = p.layers[p.active].clone();
        copy.image = p.image.clone();
        copy.name = t!("wavey-texture-layer-copy", name = copy.name.clone());
        self.insert_layer(copy, cx);
    }

    pub(super) fn delete_layer(&mut self, cx: &mut Context<Self>) {
        if self.paint.layers.len() < 2 {
            return;
        }
        self.paint_checkpoint();
        let p = &mut self.paint;
        p.layers.remove(p.active);
        let next = p.active.min(p.layers.len() - 1);
        // The removed layer's pixels were in `image`: take the next one's.
        p.image = std::mem::replace(&mut p.layers[next].image, RgbaImage::new(0, 0));
        p.active = next;
        p.layer_synced = false;
        p.stale = true;
        cx.notify();
    }

    /// Moves the active layer one place up (`up`) or down the stack.
    fn move_layer(&mut self, up: bool, cx: &mut Context<Self>) {
        let p = &self.paint;
        let to = if up {
            p.active + 1
        } else {
            p.active.wrapping_sub(1)
        };
        if to >= p.layers.len() {
            return;
        }
        self.paint_checkpoint();
        let p = &mut self.paint;
        p.layers.swap(p.active, to);
        p.active = to;
        p.stale = true;
        cx.notify();
    }

    pub(super) fn merge_down(&mut self, cx: &mut Context<Self>) {
        let below = match self.paint.active.checked_sub(1) {
            Some(below) => below,
            None => return,
        };
        self.paint_checkpoint();
        let p = &mut self.paint;
        let mut upper = p.layers.remove(p.active);
        upper.image = std::mem::replace(&mut p.image, RgbaImage::new(0, 0));
        let mut lower = std::mem::replace(
            &mut p.layers[below],
            Layer::new(String::new(), RgbaImage::new(0, 0)),
        );
        layers::merge_down(&mut lower, &upper);
        p.image = std::mem::replace(&mut lower.image, RgbaImage::new(0, 0));
        p.layers[below] = lower;
        p.active = below;
        p.layer_synced = false;
        p.stale = true;
        cx.notify();
    }

    /// Every visible layer into one, where the hidden ones stay.
    fn merge_visible(&mut self, cx: &mut Context<Self>) {
        self.paint_checkpoint();
        let flat = self.flattened();
        let p = &mut self.paint;
        // The active layer's pixels go home first: it may be a hidden one.
        p.layers[p.active].image = std::mem::replace(&mut p.image, RgbaImage::new(0, 0));
        p.layers.retain(|l| !l.visible);
        p.layers.push(Layer::new(
            t!("wavey-texture-layer-merged").to_owned(),
            RgbaImage::new(0, 0),
        ));
        p.active = p.layers.len() - 1;
        p.image = flat;
        p.layer_synced = false;
        p.stale = true;
        cx.notify();
    }

    fn flatten_image(&mut self, cx: &mut Context<Self>) {
        let flat = self.flattened();
        self.replace_document(flat, cx);
    }

    pub(super) fn toggle_layer(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(layer) = self.paint.layers.get_mut(index) {
            layer.visible = !layer.visible;
            self.paint.stale = true;
            cx.notify();
        }
    }

    pub(super) fn set_blend(&mut self, blend: Blend, cx: &mut Context<Self>) {
        let p = &mut self.paint;
        if let Some(layer) = p.layers.get_mut(p.active) {
            layer.blend = blend;
            p.stale = true;
            cx.notify();
        }
    }

    /// The selection, or none (everything). A selection with nothing in it
    /// is none too.
    pub(super) fn set_selection(&mut self, selection: Option<Vec<u8>>, cx: &mut Context<Self>) {
        let p = &mut self.paint;
        p.selection = selection.filter(|s| s.iter().any(|&v| v > 0)).map(Arc::new);
        p.selection_stale = true;
        cx.notify();
    }

    /// Drops a selection that no longer matches the canvas's size.
    fn fit_selection(&mut self) {
        let (w, h) = self.paint.image.dimensions();
        if self
            .paint
            .selection
            .as_ref()
            .is_some_and(|s| s.len() != (w * h) as usize)
        {
            self.paint.selection = None;
            self.paint.selection_stale = true;
        }
    }

    fn invert_selection(&mut self, cx: &mut Context<Self>) {
        let (w, h) = self.paint.image.dimensions();
        let inverted = match &self.paint.selection {
            Some(s) => s.iter().map(|&v| 255 - v).collect(),
            None => vec![0; (w * h) as usize],
        };
        self.set_selection(Some(inverted), cx);
    }

    pub(super) fn apply_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.paint_checkpoint();
        let filtered = filter.run(&self.paint.image, self.paint.strength);
        let selection = self.paint.selection.clone();
        filters::keep_to(
            &mut self.paint.image,
            filtered,
            selection.as_deref().map(Vec::as_slice),
        );
        self.paint.stale = true;
        cx.notify();
    }

    /// The UV map's wireframe drawn into a new layer, to paint along.
    fn uv_to_layer(&mut self, cx: &mut Context<Self>) {
        let Some(map) = &self.paint.uv else {
            return self.paint_status(t!("wavey-texture-no-uv-map"), cx);
        };
        let (w, h) = self.paint.image.dimensions();
        let mut mask = super::Mask::new(RgbaImage::new(w, h));
        for [a, b] in map.edges() {
            let at = |i: u32| {
                let uv = map.uvs[i as usize];
                [uv[0] * w as f32, uv[1] * h as f32]
            };
            mask.segment(at(a), at(b), 0.75, 1.0);
        }
        let mut image = RgbaImage::new(w, h);
        mask.compose(&mut image, [0, 0, 0, 255], 1.0, false);
        self.paint_checkpoint();
        self.insert_layer(
            Layer::new(t!("wavey-texture-layer-uv").to_owned(), image),
            cx,
        );
    }

    /// The bar along the top: New, Open, Save, Select, Layer, Filter, UV.
    pub(super) fn texture_menus(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let trigger = |id: &'static str, label: &'static str| {
            Trigger::new(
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
                    .child(Icon::new(IconName::ChevronDown).size(px(10.))),
            )
        };
        let p = &self.paint;
        let open = vec![
            menu::submenu(
                t!("wavey-texture-open-place"),
                vec![
                    menu::item(t!("wavey-texture-from-asset"))
                        .hint(t!("wavey-texture-place-hint"))
                        .on_click(|shell, cx| shell.open_asset_picker(Purpose::Place, cx)),
                    menu::item(t!("wavey-texture-from-file"))
                        .hint(t!("wavey-texture-place-hint"))
                        .on_click(|shell, cx| shell.open_image_file(Purpose::Place, cx)),
                ],
            ),
            menu::submenu(
                t!("wavey-texture-replace"),
                vec![
                    menu::item(t!("wavey-texture-from-asset"))
                        .hint(t!("wavey-texture-replace-hint"))
                        .on_click(|shell, cx| shell.open_asset_picker(Purpose::Replace, cx)),
                    menu::item(t!("wavey-texture-from-file"))
                        .hint(t!("wavey-texture-replace-hint"))
                        .on_click(|shell, cx| shell.open_image_file(Purpose::Replace, cx)),
                ],
            ),
        ];
        let save = vec![
            menu::item(t!("wavey-texture-save-asset"))
                .hint(t!("wavey-texture-save-asset-hint"))
                .on_click(|shell, cx| shell.open_save_dialog(true, cx)),
            menu::item(t!("wavey-texture-save-file"))
                .hint(t!("wavey-texture-save-file-hint"))
                .on_click(|shell, cx| shell.open_save_dialog(false, cx)),
        ];
        let select = vec![
            menu::item(t!("wavey-texture-select-all")).on_click(|shell, cx| {
                let (w, h) = shell.paint.image.dimensions();
                shell.set_selection(Some(vec![255; (w * h) as usize]), cx);
            }),
            menu::item(t!("wavey-texture-select-none"))
                .on_click(|shell, cx| shell.set_selection(None, cx)),
            menu::item(t!("wavey-texture-select-invert"))
                .on_click(|shell, cx| shell.invert_selection(cx)),
        ];
        let many = p.layers.len() > 1;
        let mut layer = vec![
            menu::item(t!("wavey-texture-layer-new"))
                .icon(IconName::Plus)
                .on_click(|shell, cx| shell.add_paint_layer(cx)),
            menu::item(t!("wavey-texture-layer-duplicate"))
                .icon(IconName::Copy)
                .on_click(|shell, cx| shell.duplicate_layer(cx)),
            menu::item(t!("wavey-texture-layer-delete"))
                .icon(IconName::Trash)
                .on_click(|shell, cx| shell.delete_layer(cx)),
            menu::separator(),
            menu::item(t!("wavey-texture-merge-down")).on_click(|shell, cx| shell.merge_down(cx)),
            menu::item(t!("wavey-texture-merge-visible"))
                .on_click(|shell, cx| shell.merge_visible(cx)),
            menu::item(t!("wavey-texture-flatten")).on_click(|shell, cx| shell.flatten_image(cx)),
        ];
        if !many {
            // Delete, Merge Down and Merge Visible need a second layer.
            for at in [2, 4, 5] {
                layer[at] = std::mem::replace(&mut layer[at], menu::separator()).disabled();
            }
        } else if p.active == 0 {
            layer[4] = std::mem::replace(&mut layer[4], menu::separator()).disabled();
        }
        let filter = Filter::ALL
            .into_iter()
            .map(|f| menu::item(f.label()).on_click(move |shell, cx| shell.apply_filter(f, cx)))
            .collect();
        let mapped = p.uv.is_some();
        let gated = |item: menu::Item| if mapped { item } else { item.disabled() };
        let uv = vec![
            menu::item(t!("wavey-texture-uv-from-selection"))
                .on_click(|shell, cx| shell.open_uv_map(false, cx)),
            gated(menu::item(t!("wavey-texture-smart-unwrap")).on_click(Shell::smart_unwrap)),
            gated(
                menu::item(t!("wavey-texture-uv-show"))
                    .checked(p.show_uv)
                    .on_click(|shell, cx| {
                        shell.paint.show_uv = !shell.paint.show_uv;
                        cx.notify();
                    }),
            ),
            gated(
                menu::item(t!("wavey-texture-uv-to-layer"))
                    .on_click(|shell, cx| shell.uv_to_layer(cx)),
            ),
            gated(
                menu::item(t!("wavey-texture-uv-clear")).on_click(|shell, cx| {
                    shell.paint.uv = None;
                    cx.notify();
                }),
            ),
        ];
        let (w, h) = p.image.dimensions();
        h_flex()
            .flex_wrap()
            .gap_1()
            .px_2()
            .py_1()
            .items_center()
            .border_b_1()
            .border_color(tokens::border())
            .child(
                h_flex()
                    .id("texture-new")
                    .px_2()
                    .py(px(3.))
                    .rounded(tokens::radius())
                    .text_size(tokens::text_xs())
                    .cursor_pointer()
                    .hover(|this| this.bg(tokens::field_select()))
                    .child(t!("wavey-texture-new"))
                    .on_click(cx.listener(|shell, _, _, cx| shell.open_new_dialog(cx))),
            )
            .child(menu::dropdown(
                self,
                MenuId::TextureOpen,
                trigger("texture-open", t!("wavey-texture-open")),
                open,
                cx,
            ))
            .child(menu::dropdown(
                self,
                MenuId::TextureSave,
                trigger("texture-save", t!("wavey-texture-save")),
                save,
                cx,
            ))
            .child(menu::dropdown(
                self,
                MenuId::TextureSelect,
                trigger("texture-select", t!("wavey-texture-select")),
                select,
                cx,
            ))
            .child(menu::dropdown(
                self,
                MenuId::TextureLayer,
                trigger("texture-layer", t!("wavey-texture-layer")),
                layer,
                cx,
            ))
            .child(menu::dropdown(
                self,
                MenuId::TextureFilter,
                trigger("texture-filter", t!("wavey-texture-filter")),
                filter,
                cx,
            ))
            .child(menu::dropdown(
                self,
                MenuId::TextureUv,
                trigger("texture-uv-menu", t!("wavey-texture-uv")),
                uv,
                cx,
            ))
            .child(div().flex_1())
            .child(
                div()
                    .text_size(tokens::text_xs())
                    .text_color(tokens::text3())
                    .child(format!("{w} × {h}")),
            )
    }

    /// Colours, the tool's settings, filters, UVs and the layers.
    pub(super) fn texture_side(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &self.paint;
        let Some(controls) = p.controls.as_ref() else {
            return div().into_any_element();
        };
        let chip = |id: &'static str, color: [u8; 4], secondary: bool, tip: &'static str| {
            div()
                .id(id)
                .size(px(26.))
                .rounded_sm()
                .border_1()
                .border_color(tokens::border())
                .bg(rgb_of(color))
                .cursor_pointer()
                .tooltip(move |window, cx| tooltip::text(tip, window, cx))
                .on_click(cx.listener(move |shell, _, _, cx| shell.open_color_dialog(secondary, cx)))
        };
        let swap_tip = match shortcuts::hint(Command::TexSwap) {
            Some(key) => format!("{} ({key})", t!("wavey-texture-swap")),
            None => t!("wavey-texture-swap").to_owned(),
        };
        let tool_name = TOOLS
            .iter()
            .find(|(tool, ..)| *tool == p.tool)
            .map(|(_, _, name, ..)| crate::i18n::text(name))
            .unwrap_or_default();
        let strokes = matches!(
            p.tool,
            Tool::Brush | Tool::Eraser | Tool::Blur | Tool::Line | Tool::Rect | Tool::Ellipse
        );
        let lays = strokes || matches!(p.tool, Tool::Fill | Tool::Text);
        let tolerant = matches!(p.tool, Tool::Fill | Tool::Wand);
        let shapes = matches!(p.tool, Tool::Rect | Tool::Ellipse);
        let layer_rows = p
            .layers
            .iter()
            .enumerate()
            .rev()
            .map(|(i, layer)| {
                let active = i == p.active;
                h_flex()
                    .id(("texture-layer-row", i))
                    .gap_2()
                    .px_1()
                    .py(px(3.))
                    .items_center()
                    .rounded(tokens::radius_tiny())
                    .cursor_pointer()
                    .when(active, |this| this.bg(tokens::accent_soft()))
                    .hover(|this| this.bg(tokens::field_select()))
                    .on_click(cx.listener(move |shell, _, _, cx| shell.select_layer(i, cx)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                            shell.open_layer_menu(i, event.position, window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .id(("texture-layer-eye", i))
                            .cursor_pointer()
                            .child(
                                Icon::new(if layer.visible {
                                    IconName::Eye
                                } else {
                                    IconName::EyeOff
                                })
                                .size(px(13.)),
                            )
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.toggle_layer(i, cx);
                                cx.stop_propagation();
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(tokens::text_sm())
                            .text_color(if layer.visible {
                                tokens::text()
                            } else {
                                tokens::text3()
                            })
                            .child(layer.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(tokens::text_xs())
                            .text_color(tokens::text3())
                            .child(format!("{}%", (layer.opacity * 100.0).round())),
                    )
            })
            .collect::<Vec<_>>();
        let layer_button = |id: &'static str,
                            icon: IconName,
                            tip: &'static str,
                            run: fn(&mut Shell, &mut Context<Shell>)| {
            div()
                .id(id)
                .p_1()
                .rounded(tokens::radius_tiny())
                .cursor_pointer()
                .hover(|this| this.bg(tokens::field_select()))
                .child(Icon::new(icon).size(px(13.)))
                .tooltip(move |window, cx| tooltip::text(tip, window, cx))
                .on_click(cx.listener(move |shell, _, _, cx| run(shell, cx)))
        };
        let layer_buttons = h_flex()
            .gap_1()
            .child(layer_button(
                "texture-layer-add",
                IconName::Plus,
                t!("wavey-texture-layer-new"),
                Shell::add_paint_layer,
            ))
            .child(layer_button(
                "texture-layer-dup",
                IconName::Copy,
                t!("wavey-texture-layer-duplicate"),
                Shell::duplicate_layer,
            ))
            .child(layer_button(
                "texture-layer-del",
                IconName::Trash,
                t!("wavey-texture-layer-delete"),
                Shell::delete_layer,
            ))
            .child(layer_button(
                "texture-layer-up",
                IconName::ArrowUp,
                t!("wavey-texture-layer-up"),
                |s, cx| s.move_layer(true, cx),
            ))
            .child(layer_button(
                "texture-layer-down",
                IconName::ArrowDown,
                t!("wavey-texture-layer-down"),
                |s, cx| s.move_layer(false, cx),
            ))
            .child(layer_button(
                "texture-layer-merge",
                IconName::Layers,
                t!("wavey-texture-merge-down"),
                Shell::merge_down,
            ));
        let current_blend = p.layers.get(p.active).map_or(Blend::Normal, |l| l.blend);
        let blends = Blend::ALL
            .into_iter()
            .map(|b| {
                menu::item(b.label())
                    .checked(b == current_blend)
                    .on_click(move |shell, cx| shell.set_blend(b, cx))
            })
            .collect();
        v_flex()
            .id("texture-settings")
            .flex_none()
            .w(px(248.))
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
                    .child(chip("texture-primary", p.primary, false, t!("wavey-texture-color-primary")))
                    .child(chip("texture-secondary", p.secondary, true, t!("wavey-texture-color-secondary")))
                    .child(
                        div()
                            .id("texture-swap")
                            .cursor_pointer()
                            .child(Icon::new(IconName::ArrowLeftRight).size(px(14.)))
                            .tooltip(move |window, cx| tooltip::text(swap_tip.clone(), window, cx))
                            .on_click(
                                cx.listener(|shell, _, window, cx| shell.swap_colors(window, cx)),
                            ),
                    )
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .text_size(tokens::text_xs())
                            .text_color(tokens::text2())
                            .child(t!("wavey-texture-hex")),
                    )
                    .child(div().flex_1().child(Input::new(&controls.hex).xsmall())),
            )
            .child(heading(t!("wavey-texture-tool-settings")))
            .child(
                div()
                    .text_size(tokens::text_sm())
                    .text_color(tokens::text())
                    .child(tool_name),
            )
            .when(p.tool == Tool::Text, |this| {
                this.child(Input::new(&controls.text).xsmall())
                    .child(setting(
                        t!("wavey-texture-text-size", size = p.text_size.round()),
                        &controls.text_size,
                    ))
            })
            .when(strokes, |this| {
                this.child(setting(
                    t!("wavey-texture-size", size = (p.radius * 2.0).round()),
                    &controls.size,
                ))
                .child(setting(
                    t!(
                        "wavey-texture-hardness",
                        value = (p.hardness * 100.0).round()
                    ),
                    &controls.hardness,
                ))
            })
            .when(matches!(p.tool, Tool::Brush | Tool::Eraser | Tool::Blur), |this| {
                this.child(
                    div()
                        .text_size(tokens::text_xs())
                        .text_color(tokens::text2())
                        .child(t!("wavey-texture-tip")),
                )
                .child(self.tip_row("texture-side-tip", cx))
            })
            .when(lays, |this| {
                this.child(setting(
                    t!("wavey-texture-opacity", value = (p.opacity * 100.0).round()),
                    &controls.opacity,
                ))
            })
            .when(tolerant, |this| {
                this.child(setting(
                    t!("wavey-texture-tolerance", value = p.tolerance),
                    &controls.tolerance,
                ))
            })
            .when(shapes, |this| {
                this.child(
                    crate::shell::chrome::button(
                        "texture-filled",
                        if p.filled {
                            t!("wavey-texture-filled")
                        } else {
                            t!("wavey-texture-outlined")
                        },
                        p.filled,
                    )
                    .on_click(cx.listener(|shell, _, _, cx| {
                        shell.paint.filled = !shell.paint.filled;
                        cx.notify();
                    })),
                )
            })
            .when(p.tool == Tool::Wand, |this| {
                this.child(
                    div()
                        .text_size(tokens::text_xs())
                        .text_color(tokens::text3())
                        .child(t!("wavey-texture-wand-hint")),
                )
            })
            .child(heading(t!("wavey-texture-filter")))
            .child(setting(
                t!("wavey-texture-strength", value = p.strength.round()),
                &controls.strength,
            ))
            .when(p.uv.is_some(), |this| {
                this.child(heading(t!("wavey-texture-uv")))
                    .child(setting(
                        t!("wavey-texture-angle-limit", value = p.angle_limit.round()),
                        &controls.angle_limit,
                    ))
                    .child(setting(
                        t!(
                            "wavey-texture-margin",
                            value = format!("{:.1}", p.margin * 100.0)
                        ),
                        &controls.margin,
                    ))
            })
            .child(heading(t!("wavey-texture-layers")))
            .child(layer_buttons)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(menu::dropdown(
                        self,
                        MenuId::TextureBlend,
                        Trigger::new(
                            h_flex()
                                .id("texture-blend")
                                .gap_1()
                                .items_center()
                                .px_2()
                                .py(px(2.))
                                .rounded(tokens::radius())
                                .bg(tokens::field_select())
                                .text_size(tokens::text_xs())
                                .cursor_pointer()
                                .child(current_blend.label())
                                .child(Icon::new(IconName::ChevronDown).size(px(10.))),
                        ),
                        blends,
                        cx,
                    ))
                    .child(div().flex_1().child(setting(
                        t!(
                            "wavey-texture-layer-opacity",
                            value =
                                (p.layers.get(p.active).map_or(1.0, |l| l.opacity) * 100.0).round()
                        ),
                        &controls.layer_opacity,
                    ))),
            )
            .child(v_flex().gap(px(1.)).children(layer_rows))
            .into_any_element()
    }
}
