//! wavey: the Filter menu: whole-layer effects, kept to the selection when
//! there is one.

use image::{imageops, RgbaImage};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Filter {
    Blur,
    Sharpen,
    Invert,
    Grayscale,
    Brighter,
    Darker,
    MoreContrast,
    LessContrast,
    HueShift,
}

impl Filter {
    pub(super) const ALL: [Filter; 9] = [
        Filter::Blur,
        Filter::Sharpen,
        Filter::Invert,
        Filter::Grayscale,
        Filter::Brighter,
        Filter::Darker,
        Filter::MoreContrast,
        Filter::LessContrast,
        Filter::HueShift,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Filter::Blur => t!("wavey-texture-filter-blur"),
            Filter::Sharpen => t!("wavey-texture-filter-sharpen"),
            Filter::Invert => t!("wavey-texture-filter-invert"),
            Filter::Grayscale => t!("wavey-texture-filter-grayscale"),
            Filter::Brighter => t!("wavey-texture-filter-brighter"),
            Filter::Darker => t!("wavey-texture-filter-darker"),
            Filter::MoreContrast => t!("wavey-texture-filter-more-contrast"),
            Filter::LessContrast => t!("wavey-texture-filter-less-contrast"),
            Filter::HueShift => t!("wavey-texture-filter-hue"),
        }
    }

    /// `image` with the filter applied all over; `strength` (1..100) sets
    /// how far blur, sharpen and the adjustments go.
    pub(super) fn run(self, image: &RgbaImage, strength: f32) -> RgbaImage {
        let s = strength.clamp(1.0, 100.0);
        match self {
            Filter::Blur => imageops::blur(image, s / 10.0),
            Filter::Sharpen => imageops::unsharpen(image, s / 20.0, 2),
            Filter::Invert => {
                let mut out = image.clone();
                for p in out.pixels_mut() {
                    for k in 0..3 {
                        p[k] = 255 - p[k];
                    }
                }
                out
            }
            Filter::Grayscale => {
                let mut out = image.clone();
                for p in out.pixels_mut() {
                    let l = (0.299 * f32::from(p[0])
                        + 0.587 * f32::from(p[1])
                        + 0.114 * f32::from(p[2]))
                    .round() as u8;
                    p[0] = l;
                    p[1] = l;
                    p[2] = l;
                }
                out
            }
            Filter::Brighter => imageops::brighten(image, s as i32),
            Filter::Darker => imageops::brighten(image, -(s as i32)),
            Filter::MoreContrast => imageops::contrast(image, s),
            Filter::LessContrast => imageops::contrast(image, -s),
            Filter::HueShift => imageops::huerotate(image, (s * 3.6) as i32),
        }
    }
}

/// `filtered` written back into `image`, only inside `selection` (0..255 a
/// pixel) when there is one.
pub(super) fn keep_to(image: &mut RgbaImage, filtered: RgbaImage, selection: Option<&[u8]>) {
    let Some(selection) = selection else {
        *image = filtered;
        return;
    };
    for ((p, f), &s) in image.pixels_mut().zip(filtered.pixels()).zip(selection) {
        let t = f32::from(s) / 255.0;
        for k in 0..4 {
            p[k] = (f32::from(p[k]) + (f32::from(f[k]) - f32::from(p[k])) * t).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{keep_to, Filter};
    use image::{Rgba, RgbaImage};

    #[test]
    fn invert_turns_colours_round_and_keeps_alpha() {
        let image = RgbaImage::from_pixel(1, 1, Rgba([10, 20, 30, 40]));
        assert_eq!(
            Filter::Invert.run(&image, 50.0).get_pixel(0, 0).0,
            [245, 235, 225, 40]
        );
    }

    #[test]
    fn a_filter_stays_inside_the_selection() {
        let mut image = RgbaImage::from_pixel(2, 1, Rgba([0, 0, 0, 255]));
        let filtered = Filter::Invert.run(&image, 50.0);
        keep_to(&mut image, filtered, Some(&[255, 0]));
        assert_eq!(image.get_pixel(0, 0).0, [255, 255, 255, 255]);
        assert_eq!(image.get_pixel(1, 0).0, [0, 0, 0, 255]);
    }
}
