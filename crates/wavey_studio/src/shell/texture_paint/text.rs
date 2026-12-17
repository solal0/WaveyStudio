//! wavey: the Text tool's lettering, rasterised into a press's mask so it
//! lands like any other stroke (colour, opacity, selection, undo).

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};

use super::draw::Mask;

/// The editor's own UI face, already embedded for games.
fn font() -> Option<FontRef<'static>> {
    let bytes = wavey_core_content::get("fonts/wavey/Manrope-Regular.ttf")?;
    FontRef::try_from_slice(bytes).ok()
}

/// Covers `mask` with `text` at `size` pixels, its first line's top-left at
/// `at`; each `\n` starts a new line.
pub(super) fn letter(mask: &mut Mask, at: [f32; 2], text: &str, size: f32) {
    let Some(font) = font() else {
        return;
    };
    let scaled = font.as_scaled(PxScale::from(size.max(1.0)));
    let line_height = scaled.height() + scaled.line_gap();
    for (row, line) in text.lines().enumerate() {
        let baseline = at[1] + scaled.ascent() + row as f32 * line_height;
        let mut x = at[0];
        let mut last = None;
        for ch in line.chars() {
            let id = scaled.glyph_id(ch);
            if let Some(previous) = last {
                x += scaled.kern(previous, id);
            }
            let glyph = id.with_scale_and_position(size.max(1.0), ab_glyph::point(x, baseline));
            x += scaled.h_advance(id);
            last = Some(id);
            let Some(outlined) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                let px = bounds.min.x as i64 + i64::from(gx);
                let py = bounds.min.y as i64 + i64::from(gy);
                mask.cover_pixel(px, py, (coverage.clamp(0.0, 1.0) * 255.0).round() as u8);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::draw::{blank, Mask};
    use super::letter;

    #[test]
    fn a_letter_covers_pixels_near_where_it_was_placed() {
        let mut mask = Mask::new(blank(64, 64, true));
        letter(&mut mask, [4.0, 4.0], "H", 32.0);
        let covered: Vec<usize> = mask
            .coverage()
            .iter()
            .enumerate()
            .filter(|(_, &c)| c > 128)
            .map(|(i, _)| i)
            .collect();
        assert!(!covered.is_empty());
        assert!(
            covered.iter().all(|i| i % 64 >= 4 && i / 64 >= 4),
            "nothing above or left of the anchor"
        );
    }
}
