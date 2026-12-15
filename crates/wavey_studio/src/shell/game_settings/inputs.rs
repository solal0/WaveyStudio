//! The window's text boxes: one per number field, made once, wired to the
//! draft as the user types, and refilled from it when a revert or an edit
//! elsewhere replaces it.

use std::collections::BTreeMap;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use super::catalog::{LocalKind, LOCAL_FIELDS};
use super::model;
use super::GameSettingsWindow;

impl GameSettingsWindow {
    /// A box per `Float` field, by its `LOCAL_FIELDS` index.
    pub(super) fn make_inputs(
        window: &mut Window,
        subscriptions: &mut Vec<Subscription>,
        cx: &mut Context<Self>,
    ) -> BTreeMap<usize, Entity<InputState>> {
        let mut inputs = BTreeMap::new();
        for (i, field) in LOCAL_FIELDS.iter().enumerate() {
            if !matches!(field.kind, LocalKind::Float { .. }) {
                continue;
            }
            let input = cx.new(|cx| InputState::new(window, cx));
            subscriptions.push(
                cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        let text = input.read(cx).value().to_string();
                        this.on_input(i, &text, cx);
                    }
                }),
            );
            inputs.insert(i, input);
        }
        inputs
    }

    pub(super) fn on_input(&mut self, index: usize, text: &str, cx: &mut Context<Self>) {
        let parsed = model::parse_local(&LOCAL_FIELDS[index], &self.shell.read(cx).database, text);
        match parsed {
            Ok(value) => {
                self.invalid.remove(&index);
                self.set_local(index, value, cx);
            }
            Err(why) => {
                self.invalid.insert(index, why);
            }
        }
        cx.notify();
    }

    /// Fills each input with its draft's value; called from render. Setting
    /// a value emits no change, so the refilled inputs' errors are cleared here.
    pub(super) fn reseed_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reseed = false;
        for (&index, input) in &self.inputs {
            let text = match self.local.value(index) {
                Some(wavey_dom::Variant::Float32(v)) => format!("{v}"),
                _ => String::new(),
            };
            self.invalid.remove(&index);
            input.update(cx, |state, cx| state.set_value(text, window, cx));
        }
    }
}
