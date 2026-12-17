//! wavey: the Texture Painter's layers. Each is a whole image with its own
//! visibility, opacity and blend mode; the canvas shows them stacked, bottom
//! first, and saving writes that stack flattened.

use image::{Rgba, RgbaImage};

/// How a layer's colour mixes with what is under it (the W3C compositing
/// spec's separable modes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Blend {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    Add,
    Difference,
}

impl Blend {
    pub(super) const ALL: [Blend; 8] = [
        Blend::Normal,
        Blend::Multiply,
        Blend::Screen,
        Blend::Overlay,
        Blend::Darken,
        Blend::Lighten,
        Blend::Add,
        Blend::Difference,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Blend::Normal => t!("wavey-texture-blend-normal"),
            Blend::Multiply => t!("wavey-texture-blend-multiply"),
            Blend::Screen => t!("wavey-texture-blend-screen"),
            Blend::Overlay => t!("wavey-texture-blend-overlay"),
            Blend::Darken => t!("wavey-texture-blend-darken"),
            Blend::Lighten => t!("wavey-texture-blend-lighten"),
            Blend::Add => t!("wavey-texture-blend-add"),
            Blend::Difference => t!("wavey-texture-blend-difference"),
        }
    }

    /// The mode's result for one channel, `b` under and `s` over, 0..1.
    fn mix(self, b: f32, s: f32) -> f32 {
        match self {
            Blend::Normal => s,
            Blend::Multiply => b * s,
            Blend::Screen => b + s - b * s,
            Blend::Overlay => {
                if b <= 0.5 {
                    2.0 * b * s
                } else {
                    1.0 - 2.0 * (1.0 - b) * (1.0 - s)
                }
            }
            Blend::Darken => b.min(s),
            Blend::Lighten => b.max(s),
            Blend::Add => (b + s).min(1.0),
            Blend::Difference => (b - s).abs(),
        }
    }
}

#[derive(Clone)]
pub(super) struct Layer {
    pub(super) name: String,
    pub(super) image: RgbaImage,
    pub(super) visible: bool,
    /// 0..1.
    pub(super) opacity: f32,
    pub(super) blend: Blend,
}

impl Layer {
    pub(super) fn new(name: String, image: RgbaImage) -> Layer {
        Layer {
            name,
            image,
            visible: true,
            opacity: 1.0,
            blend: Blend::Normal,
        }
    }
}

/// `src` laid over `dst` at `opacity` through `blend`, straight alpha.
pub(super) fn composite(dst: &mut RgbaImage, src: &RgbaImage, opacity: f32, blend: Blend) {
    let opacity = opacity.clamp(0.0, 1.0);
    for (d, s) in dst.pixels_mut().zip(src.pixels()) {
        let sa = f32::from(s[3]) / 255.0 * opacity;
        if sa <= 0.0 {
            continue;
        }
        let ba = f32::from(d[3]) / 255.0;
        let out = sa + ba * (1.0 - sa);
        let mut pixel = [0u8; 4];
        for k in 0..3 {
            let (b, c) = (f32::from(d[k]) / 255.0, f32::from(s[k]) / 255.0);
            let mixed = (1.0 - ba) * c + ba * blend.mix(b, c);
            let value = (sa * mixed + ba * b * (1.0 - sa)) / out;
            pixel[k] = (value * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        pixel[3] = (out * 255.0).round() as u8;
        *d = Rgba(pixel);
    }
}

/// `upper` merged onto `lower`, keeping `lower`'s name, mode and opacity,
/// as Merge Down does.
pub(super) fn merge_down(lower: &mut Layer, upper: &Layer) {
    if upper.visible {
        composite(&mut lower.image, &upper.image, upper.opacity, upper.blend);
    }
}

#[cfg(test)]
mod tests {
    use super::{composite, Blend, Layer};
    use image::{Rgba, RgbaImage};

    fn flatten<'a>(layers: impl IntoIterator<Item = &'a Layer>, size: (u32, u32)) -> RgbaImage {
        let mut out = RgbaImage::new(size.0, size.1);
        for layer in layers.into_iter().filter(|l| l.visible) {
            composite(&mut out, &layer.image, layer.opacity, layer.blend);
        }
        out
    }

    fn solid(color: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(1, 1, Rgba(color))
    }

    #[test]
    fn a_normal_layer_covers_and_a_hidden_one_does_not() {
        let mut top = Layer::new("Top".into(), solid([255, 0, 0, 255]));
        let bottom = Layer::new("Bottom".into(), solid([0, 0, 255, 255]));
        assert_eq!(
            flatten([&bottom, &top], (1, 1)).get_pixel(0, 0).0,
            [255, 0, 0, 255]
        );
        top.visible = false;
        assert_eq!(
            flatten([&bottom, &top], (1, 1)).get_pixel(0, 0).0,
            [0, 0, 255, 255]
        );
    }

    #[test]
    fn multiply_darkens_and_half_opacity_mixes_halfway() {
        let mut under = solid([255, 128, 0, 255]);
        composite(
            &mut under,
            &solid([128, 128, 128, 255]),
            1.0,
            Blend::Multiply,
        );
        assert_eq!(under.get_pixel(0, 0).0, [128, 64, 0, 255]);
        let mut under = solid([0, 0, 0, 255]);
        composite(&mut under, &solid([255, 255, 255, 255]), 0.5, Blend::Normal);
        assert_eq!(under.get_pixel(0, 0).0, [128, 128, 128, 255]);
    }

    #[test]
    fn over_transparency_a_layer_keeps_its_own_colour_whatever_the_mode() {
        let mut under = RgbaImage::new(1, 1);
        composite(
            &mut under,
            &solid([10, 200, 30, 255]),
            1.0,
            Blend::Difference,
        );
        assert_eq!(under.get_pixel(0, 0).0, [10, 200, 30, 255]);
    }
}
