//! `UIBlur` (Studio beta): blurs what lies behind its parent, in the
//! parent's (rounded) shape, tinted by `Color` and `Transparency`.

use wavey_dom::{Ref, WeakDom};
use wavey_reflection::ReflectionDatabase;

use super::modifiers;
use super::props::{color, enum_of, flag, float};
use crate::scene::gui::style::Styled;

const CLASS: &str = "UIBlur";

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Blur {
    /// What the blurred backdrop is multiplied by: `Color` faded toward
    /// white by `Transparency`, the docs' "tint gradient".
    pub(crate) tint: [f32; 3],
    /// `UIBlurStrength`: 0 `Light`, 1 `Medium`, 2 `Heavy`.
    pub(crate) strength: u32,
}

/// The first enabled `UIBlur` among `children`. Defaults are the docs':
/// white, opaque tint, `Heavy`.
pub(super) fn read(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    styles: &Styled,
    children: &[Ref],
) -> Option<Blur> {
    modifiers(dom, database, children, CLASS)
        .map(|instance| styles.properties_of(instance))
        .find(|properties| flag(properties, "Enabled", true))
        .map(|properties| {
            let fade = float(properties, "Transparency", 0.0).clamp(0.0, 1.0);
            let tint = color(properties, "Color", [1.0, 1.0, 1.0]).map(|c| c + (1.0 - c) * fade);
            Blur {
                tint,
                strength: enum_of(properties, "Strength", 2).min(2),
            }
        })
}
