//! The Texture Painter's pixel work, apart from the UI so it can be tested.
//!
//! A stroke, shape or fill builds a coverage [`Mask`] over the image as it
//! stood when the press began, then [`Mask::compose`] lays the colour over
//! that base through the mask. Repainting a pixel within one stroke so
//! never builds up past the opacity, and a shape dragged about is redrawn
//! from the base each move.

use std::sync::Arc;

use image::{Rgba, RgbaImage};

/// A new image: white, or fully transparent.
pub(super) fn blank(width: u32, height: u32, transparent: bool) -> RgbaImage {
    let fill = if transparent { [0; 4] } else { [255; 4] };
    RgbaImage::from_pixel(width, height, Rgba(fill))
}

/// `color` laid over `under` at `alpha` (0..1), straight alpha.
pub(super) fn over(under: [u8; 4], color: [u8; 4], alpha: f32) -> [u8; 4] {
    let a = f32::from(color[3]) / 255.0 * alpha.clamp(0.0, 1.0);
    let ua = f32::from(under[3]) / 255.0;
    let out = a + ua * (1.0 - a);
    if out <= 0.0 {
        return [0; 4];
    }
    let mix = |c: u8, u: u8| {
        ((f32::from(c) * a + f32::from(u) * ua * (1.0 - a)) / out)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        mix(color[0], under[0]),
        mix(color[1], under[1]),
        mix(color[2], under[2]),
        (out * 255.0).round() as u8,
    ]
}

/// An inclusive pixel rectangle: `[x0, y0, x1, y1]`.
type Area = [u32; 4];

fn union(a: Option<Area>, b: Area) -> Area {
    match a {
        Some(a) => [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ],
        None => b,
    }
}

/// What one press has covered so far, 0..255 per pixel, over the image as
/// it stood when the press began.
/// wavey: a brush's shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tip {
    #[default]
    Round,
    Square,
    Diamond,
    /// A calligraphy nib, a thin ellipse at 45°.
    Flat,
}

impl Tip {
    pub(super) const ALL: [Tip; 4] = [Tip::Round, Tip::Square, Tip::Diamond, Tip::Flat];

    /// How far `(dx, dy)` lies from the centre, in this shape's measure:
    /// its edge is where this reaches the radius.
    fn distance(self, dx: f32, dy: f32) -> f32 {
        match self {
            Tip::Round => dx.hypot(dy),
            Tip::Square => dx.abs().max(dy.abs()),
            Tip::Diamond => dx.abs() + dy.abs(),
            Tip::Flat => {
                let (u, v) = (
                    (dx + dy) * std::f32::consts::FRAC_1_SQRT_2,
                    (dx - dy) * std::f32::consts::FRAC_1_SQRT_2,
                );
                u.hypot(v * 4.0)
            }
        }
    }
}

pub(super) struct Mask {
    pub(super) base: RgbaImage,
    /// The shape each dab takes.
    tip: Tip,
    cover: Vec<u8>,
    /// Everything covered since the press began.
    ever: Option<Area>,
    /// What [`Mask::compose`] still has to write.
    pending: Option<Area>,
    /// wavey: the selection, 0..255 per pixel: nothing lands outside it.
    clip: Option<Arc<Vec<u8>>>,
}

impl Mask {
    pub(super) fn new(base: RgbaImage) -> Mask {
        let (w, h) = base.dimensions();
        Mask {
            base,
            tip: Tip::Round,
            cover: vec![0; (w * h) as usize],
            ever: None,
            pending: None,
            clip: None,
        }
    }

    /// Dabs in `tip`'s shape rather than round.
    pub(super) fn tipped(mut self, tip: Tip) -> Mask {
        self.tip = tip;
        self
    }

    /// Keeps what this mask lays down inside `selection`.
    pub(super) fn clipped(mut self, selection: Option<Arc<Vec<u8>>>) -> Mask {
        self.clip = selection;
        self
    }

    /// How much of each pixel the press has covered so far.
    pub(super) fn coverage(&self) -> &[u8] {
        &self.cover
    }

    /// Covers pixel `x, y` by at least `amount`, for a shape drawn from
    /// outside (text). Off the image, nothing.
    pub(super) fn cover_pixel(&mut self, x: i64, y: i64, amount: u8) {
        let (w, h) = self.base.dimensions();
        if x < 0 || y < 0 || x >= i64::from(w) || y >= i64::from(h) || amount == 0 {
            return;
        }
        let (x, y) = (x as u32, y as u32);
        self.raise(x, y, amount);
        self.mark([x, y, x, y]);
    }

    /// The mask's cover at index `i`, through the selection.
    fn cover_at(&self, i: usize) -> f32 {
        let cover = f32::from(self.cover[i]) / 255.0;
        match &self.clip {
            Some(clip) => cover * f32::from(clip[i]) / 255.0,
            None => cover,
        }
    }

    /// Writes what changed into `image`: the base moved towards `source`
    /// through the mask (the Blur brush, `source` the blurred base).
    pub(super) fn compose_from(&mut self, image: &mut RgbaImage, source: &RgbaImage, opacity: f32) {
        let Some([x0, y0, x1, y1]) = self.pending.take() else {
            return;
        };
        let w = self.base.width();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let base = self.base.get_pixel(x, y).0;
                let to = source.get_pixel(x, y).0;
                let t = (self.cover_at((y * w + x) as usize) * opacity).clamp(0.0, 1.0);
                let pixel = std::array::from_fn(|k| {
                    (f32::from(base[k]) + (f32::from(to[k]) - f32::from(base[k])) * t).round() as u8
                });
                image.put_pixel(x, y, Rgba(pixel));
            }
        }
    }

    /// Forgets the coverage, for a shape redrawn from its anchor.
    pub(super) fn clear(&mut self) {
        let Some([x0, y0, x1, y1]) = self.ever else {
            return;
        };
        let w = self.base.width();
        for y in y0..=y1 {
            let row = (y * w) as usize;
            self.cover[row + x0 as usize..=row + x1 as usize].fill(0);
        }
        self.pending = Some(union(self.pending, [x0, y0, x1, y1]));
    }

    fn mark(&mut self, area: Area) {
        self.ever = Some(union(self.ever, area));
        self.pending = Some(union(self.pending, area));
    }

    fn raise(&mut self, x: u32, y: u32, amount: u8) {
        let i = (y * self.base.width() + x) as usize;
        self.cover[i] = self.cover[i].max(amount);
    }

    /// The pixels a circle of `radius` round `at` reaches, clipped.
    fn reach(&self, at: [f32; 2], radius: f32) -> Option<Area> {
        let (w, h) = self.base.dimensions();
        let x0 = (at[0] - radius).floor().max(0.0) as u32;
        let y0 = (at[1] - radius).floor().max(0.0) as u32;
        let x1 = ((at[0] + radius).ceil() as i64).min(i64::from(w) - 1);
        let y1 = ((at[1] + radius).ceil() as i64).min(i64::from(h) - 1);
        (x1 >= i64::from(x0) && y1 >= i64::from(y0) && x0 < w && y0 < h)
            .then_some([x0, y0, x1 as u32, y1 as u32])
    }

    /// A dab in the mask's tip shape: full inside `hardness` of its
    /// radius, fading to nothing at the edge.
    pub(super) fn dab(&mut self, at: [f32; 2], radius: f32, hardness: f32) {
        let r = radius.max(0.5);
        let Some(area) = self.reach(at, r) else {
            return;
        };
        let inner = r * hardness.clamp(0.0, 1.0);
        for y in area[1]..=area[3] {
            for x in area[0]..=area[2] {
                let d = self.tip.distance(x as f32 + 0.5 - at[0], y as f32 + 0.5 - at[1]);
                let cover = if d <= inner {
                    1.0
                } else if d >= r {
                    0.0
                } else {
                    1.0 - (d - inner) / (r - inner)
                };
                if cover > 0.0 {
                    self.raise(x, y, (cover * 255.0).round() as u8);
                }
            }
        }
        self.mark(area);
    }

    /// Dabs from `from` to `to`, close enough together to leave no gaps.
    pub(super) fn segment(&mut self, from: [f32; 2], to: [f32; 2], radius: f32, hardness: f32) {
        let length = (to[0] - from[0]).hypot(to[1] - from[1]);
        let steps = (length / (radius * 0.4).max(0.5)).ceil().max(1.0) as usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let at = [
                from[0] + (to[0] - from[0]) * t,
                from[1] + (to[1] - from[1]) * t,
            ];
            self.dab(at, radius, hardness);
        }
    }

    /// The rectangle with corners `a` and `b`: its outline `radius` thick,
    /// or filled.
    pub(super) fn rect(&mut self, a: [f32; 2], b: [f32; 2], radius: f32, filled: bool) {
        let (lo, hi) = (
            [a[0].min(b[0]), a[1].min(b[1])],
            [a[0].max(b[0]), a[1].max(b[1])],
        );
        if filled {
            let (w, h) = self.base.dimensions();
            let x0 = lo[0].round().clamp(0.0, w as f32) as u32;
            let y0 = lo[1].round().clamp(0.0, h as f32) as u32;
            let x1 = hi[0].round().clamp(0.0, w as f32) as u32;
            let y1 = hi[1].round().clamp(0.0, h as f32) as u32;
            if x1 <= x0 || y1 <= y0 {
                return;
            }
            for y in y0..y1 {
                for x in x0..x1 {
                    self.raise(x, y, 255);
                }
            }
            self.mark([x0, y0, x1 - 1, y1 - 1]);
            return;
        }
        let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]], lo];
        for pair in corners.windows(2) {
            self.segment(pair[0], pair[1], radius, 1.0);
        }
    }

    /// The ellipse inside the box with corners `a` and `b`: its outline
    /// `radius` thick, or filled.
    pub(super) fn ellipse(&mut self, a: [f32; 2], b: [f32; 2], radius: f32, filled: bool) {
        let c = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let (rx, ry) = (((b[0] - a[0]) / 2.0).abs(), ((b[1] - a[1]) / 2.0).abs());
        if rx < 0.5 || ry < 0.5 {
            return;
        }
        if filled {
            let Some(area) = self.reach(c, rx.max(ry)) else {
                return;
            };
            for y in area[1]..=area[3] {
                for x in area[0]..=area[2] {
                    let dx = (x as f32 + 0.5 - c[0]) / rx;
                    let dy = (y as f32 + 0.5 - c[1]) / ry;
                    if dx * dx + dy * dy <= 1.0 {
                        self.raise(x, y, 255);
                    }
                }
            }
            self.mark(area);
            return;
        }
        let steps = ((rx + ry) * 2.0).clamp(24.0, 2048.0) as usize;
        let at = |i: usize| {
            let t = i as f32 / steps as f32 * std::f32::consts::TAU;
            [c[0] + rx * t.cos(), c[1] + ry * t.sin()]
        };
        for i in 0..steps {
            self.segment(at(i), at(i + 1), radius, 1.0);
        }
    }

    /// The area round `at` whose colour is within `tolerance` (per channel)
    /// of the one there, as a paint bucket finds it.
    pub(super) fn flood(&mut self, at: [u32; 2], tolerance: u8) {
        let (w, h) = self.base.dimensions();
        if at[0] >= w || at[1] >= h {
            return;
        }
        let target = self.base.get_pixel(at[0], at[1]).0;
        let near = |p: [u8; 4]| (0..4).all(|k| p[k].abs_diff(target[k]) <= tolerance);
        let mut seen = vec![false; (w * h) as usize];
        let mut pending = vec![at];
        let mut area = [at[0], at[1], at[0], at[1]];
        while let Some([x, y]) = pending.pop() {
            let i = (y * w + x) as usize;
            if seen[i] || !near(self.base.get_pixel(x, y).0) {
                continue;
            }
            seen[i] = true;
            self.cover[i] = 255;
            area = union(Some(area), [x, y, x, y]);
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
        self.mark(area);
    }

    /// Writes what changed into `image`: `color` at `opacity` over the base
    /// through the mask, or, `erase`, the base's alpha taken away.
    pub(super) fn compose(
        &mut self,
        image: &mut RgbaImage,
        color: [u8; 4],
        opacity: f32,
        erase: bool,
    ) {
        let Some([x0, y0, x1, y1]) = self.pending.take() else {
            return;
        };
        let w = self.base.width();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let base = self.base.get_pixel(x, y).0;
                let cover = self.cover_at((y * w + x) as usize) * opacity;
                let pixel = if cover <= 0.0 {
                    base
                } else if erase {
                    let alpha = (f32::from(base[3]) * (1.0 - cover.min(1.0))).round() as u8;
                    [base[0], base[1], base[2], alpha]
                } else {
                    over(base, color, cover)
                };
                image.put_pixel(x, y, Rgba(pixel));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{blank, over, Mask};

    const RED: [u8; 4] = [255, 0, 0, 255];

    fn painted(mask: &mut Mask, color: [u8; 4], opacity: f32) -> image::RgbaImage {
        let mut image = mask.base.clone();
        mask.compose(&mut image, color, opacity, false);
        image
    }

    #[test]
    fn a_stroke_leaves_no_gap_between_its_ends() {
        let mut mask = Mask::new(blank(64, 16, false));
        mask.segment([4.0, 8.0], [60.0, 8.0], 2.0, 1.0);
        let image = painted(&mut mask, [0, 0, 0, 255], 1.0);
        assert!((4..60).all(|x| image.get_pixel(x, 8).0 == [0, 0, 0, 255]));
        assert_eq!(
            image.get_pixel(30, 1).0,
            [255; 4],
            "nothing outside the brush"
        );
    }

    #[test]
    fn going_over_a_pixel_twice_in_one_stroke_does_not_build_up() {
        let mut mask = Mask::new(blank(16, 16, false));
        mask.dab([8.0, 8.0], 3.0, 1.0);
        mask.dab([8.0, 8.0], 3.0, 1.0);
        let image = painted(&mut mask, RED, 0.5);
        assert_eq!(image.get_pixel(8, 8).0, over([255; 4], RED, 0.5));
    }

    #[test]
    fn each_tip_reaches_its_own_shape() {
        use super::Tip;
        let cover = |tip: Tip, x: u32, y: u32| {
            let mut mask = Mask::new(blank(32, 32, false)).tipped(tip);
            mask.dab([16.0, 16.0], 8.0, 1.0);
            mask.cover[(y * 32 + x) as usize]
        };
        // A corner of the square the radius spans: only the square reaches.
        assert_eq!(cover(Tip::Square, 22, 22), 255);
        assert_eq!(cover(Tip::Round, 22, 22), 0);
        // Along an axis, near the edge: round and square, not the diamond.
        assert_eq!(cover(Tip::Round, 22, 16), 255);
        assert_eq!(cover(Tip::Diamond, 22, 19), 0);
        // The nib is long one diagonal way and thin the other.
        assert_eq!(cover(Tip::Flat, 20, 20), 255);
        assert_eq!(cover(Tip::Flat, 20, 12), 0);
    }

    #[test]
    fn a_soft_brush_fades_towards_its_edge() {
        let mut mask = Mask::new(blank(32, 32, true));
        mask.dab([16.0, 16.0], 10.0, 0.0);
        let image = painted(&mut mask, RED, 1.0);
        let (centre, edge) = (image.get_pixel(16, 16).0[3], image.get_pixel(24, 16).0[3]);
        assert!(centre > 200 && edge < centre && edge > 0, "{centre} {edge}");
    }

    #[test]
    fn a_shape_redrawn_from_its_anchor_leaves_no_trace_of_the_last_one() {
        let mut mask = Mask::new(blank(32, 32, false));
        let mut image = mask.base.clone();
        mask.rect([2.0, 2.0], [30.0, 30.0], 1.0, true);
        mask.compose(&mut image, RED, 1.0, false);
        mask.clear();
        mask.rect([2.0, 2.0], [10.0, 10.0], 1.0, true);
        mask.compose(&mut image, RED, 1.0, false);
        assert_eq!(image.get_pixel(5, 5).0, RED);
        assert_eq!(image.get_pixel(20, 20).0, [255; 4]);
    }

    #[test]
    fn a_filled_ellipse_covers_its_centre_but_not_its_box_corner() {
        let mut mask = Mask::new(blank(32, 32, false));
        mask.ellipse([0.0, 0.0], [32.0, 20.0], 1.0, true);
        let image = painted(&mut mask, RED, 1.0);
        assert_eq!(image.get_pixel(16, 10).0, RED);
        assert_eq!(image.get_pixel(0, 0).0, [255; 4]);
    }

    #[test]
    fn a_fill_stops_at_a_line_of_another_colour_unless_tolerant() {
        let mut base = blank(16, 16, false);
        for y in 0..16 {
            base.put_pixel(8, y, image::Rgba([240, 240, 240, 255]));
        }
        let mut strict = Mask::new(base.clone());
        strict.flood([2, 2], 0);
        let image = painted(&mut strict, RED, 1.0);
        assert_eq!(image.get_pixel(0, 15).0, RED);
        assert_eq!(image.get_pixel(12, 3).0, [255; 4]);

        let mut loose = Mask::new(base);
        loose.flood([2, 2], 32);
        let image = painted(&mut loose, RED, 1.0);
        assert_eq!(image.get_pixel(12, 3).0, RED);
    }

    #[test]
    fn nothing_lands_outside_the_selection() {
        let base = blank(4, 1, false);
        let mut selection = vec![0; 4];
        selection[..2].fill(255);
        let mut mask = Mask::new(base).clipped(Some(std::sync::Arc::new(selection)));
        for x in 0..4 {
            mask.cover_pixel(x, 0, 255);
        }
        let image = painted(&mut mask, RED, 1.0);
        assert_eq!(image.get_pixel(1, 0).0, RED);
        assert_eq!(image.get_pixel(2, 0).0, [255; 4]);
    }

    #[test]
    fn the_eraser_takes_alpha_away() {
        let mut mask = Mask::new(blank(8, 8, false));
        mask.dab([4.0, 4.0], 2.0, 1.0);
        let mut image = mask.base.clone();
        mask.compose(&mut image, RED, 1.0, true);
        assert_eq!(image.get_pixel(4, 4).0[3], 0);
        assert_eq!(image.get_pixel(0, 0).0[3], 255);
    }
}
