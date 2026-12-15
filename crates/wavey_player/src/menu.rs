//! The Wavey escape menu (spec §9.4, the core GUI's first piece): Escape
//! opens it over the game, and it offers Resume, Reset Character and Leave,
//! by click or by key (Escape, R, L). It is drawn on the CPU into the
//! frame the renderer read back, in Core Content's Manrope, so it needs
//! nothing from the game's DOM and no Roblox asset.

use cosmic_text::{fontdb, Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping};
use cosmic_text::{SwashCache, Weight};
use winit::keyboard::KeyCode;

/// What the player picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Resume,
    Reset,
    Leave,
}

impl Choice {
    const ALL: [Choice; 3] = [Choice::Resume, Choice::Reset, Choice::Leave];

    fn label(self) -> &'static str {
        match self {
            Choice::Resume => "Resume  (Esc)",
            Choice::Reset => "Reset Character  (R)",
            Choice::Leave => "Leave  (L)",
        }
    }

    /// The key that picks it while the menu is open.
    pub fn for_key(code: KeyCode) -> Option<Choice> {
        match code {
            KeyCode::Escape => Some(Choice::Resume),
            KeyCode::KeyR => Some(Choice::Reset),
            KeyCode::KeyL => Some(Choice::Leave),
            _ => None,
        }
    }
}

/// A rectangle in frame pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    fn contains(&self, [x, y]: [f32; 2]) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// Where the menu's parts sit in a `width` × `height` frame at `scale`
/// pixels a point, centred.
#[derive(Debug, PartialEq)]
pub struct Layout {
    pub panel: Rect,
    pub title: Rect,
    pub buttons: [(Choice, Rect); 3],
}

const PANEL_W: f32 = 340.0;
const PAD: f32 = 20.0;
const TITLE_H: f32 = 44.0;
const BUTTON_H: f32 = 44.0;
const GAP: f32 = 10.0;

pub fn layout(width: u32, height: u32, scale: f32) -> Layout {
    let s = scale.max(0.5);
    let panel_w = (PANEL_W * s).min(width as f32 - 2.0 * s);
    let panel_h = (PAD * 2.0 + TITLE_H + 3.0 * BUTTON_H + 3.0 * GAP) * s;
    let panel = Rect {
        x: ((width as f32 - panel_w) / 2.0).max(0.0),
        y: ((height as f32 - panel_h) / 2.0).max(0.0),
        w: panel_w,
        h: panel_h,
    };
    let inner_x = panel.x + PAD * s;
    let inner_w = panel.w - 2.0 * PAD * s;
    let title = Rect {
        x: inner_x,
        y: panel.y + PAD * s,
        w: inner_w,
        h: TITLE_H * s,
    };
    let button = |i: usize| Rect {
        x: inner_x,
        y: title.y + title.h + GAP * s + i as f32 * (BUTTON_H + GAP) * s,
        w: inner_w,
        h: BUTTON_H * s,
    };
    Layout {
        panel,
        title,
        buttons: [
            (Choice::ALL[0], button(0)),
            (Choice::ALL[1], button(1)),
            (Choice::ALL[2], button(2)),
        ],
    }
}

/// The menu's state; the text machinery loads on first draw.
#[derive(Default)]
pub struct Menu {
    pub open: bool,
    hover: Option<Choice>,
    text: Option<Text>,
}

struct Text {
    fonts: FontSystem,
    cache: SwashCache,
}

impl Menu {
    /// The choice under `cursor` (frame pixels), if the menu is open.
    pub fn hit(&self, cursor: [f32; 2], width: u32, height: u32, scale: f32) -> Option<Choice> {
        if !self.open {
            return None;
        }
        layout(width, height, scale)
            .buttons
            .into_iter()
            .find(|(_, rect)| rect.contains(cursor))
            .map(|(choice, _)| choice)
    }

    pub fn set_hover(&mut self, hover: Option<Choice>) {
        self.hover = hover;
    }

    /// Draws the open menu over `pixels` (RGBA8, `width` × `height`).
    pub fn draw(&mut self, pixels: &mut [u8], width: u32, height: u32, scale: f32, title: &str) {
        if !self.open || pixels.len() < (width * height * 4) as usize {
            return;
        }
        // The game dims behind the menu.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            for channel in &mut pixel[..3] {
                *channel = (*channel as u16 * 2 / 5) as u8;
            }
        }
        let at = layout(width, height, scale);
        let mut canvas = Canvas {
            pixels,
            width,
            height,
        };
        canvas.fill(at.panel, [24, 26, 34], 235);
        for (choice, rect) in at.buttons {
            let shade = if self.hover == Some(choice) {
                [74, 96, 168]
            } else {
                [46, 50, 64]
            };
            canvas.fill(rect, shade, 255);
        }
        let text = self.text.get_or_insert_with(Text::new);
        text.draw(&mut canvas, at.title, title, 22.0 * scale, true);
        for (choice, rect) in at.buttons {
            text.draw(&mut canvas, rect, choice.label(), 17.0 * scale, false);
        }
    }
}

struct Canvas<'a> {
    pixels: &'a mut [u8],
    width: u32,
    height: u32,
}

impl Canvas<'_> {
    /// Blends `rgb` at `alpha` (0 to 255) over one pixel.
    fn blend(&mut self, x: i32, y: i32, rgb: [u8; 3], alpha: u8) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 || alpha == 0 {
            return;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        let a = u16::from(alpha);
        for (c, value) in rgb.into_iter().enumerate() {
            let under = u16::from(self.pixels[i + c]);
            self.pixels[i + c] = ((u16::from(value) * a + under * (255 - a)) / 255) as u8;
        }
    }

    fn fill(&mut self, rect: Rect, rgb: [u8; 3], alpha: u8) {
        let (x0, y0) = (rect.x.round() as i32, rect.y.round() as i32);
        let (x1, y1) = (
            (rect.x + rect.w).round() as i32,
            (rect.y + rect.h).round() as i32,
        );
        for y in y0..y1 {
            for x in x0..x1 {
                self.blend(x, y, rgb, alpha);
            }
        }
    }
}

impl Text {
    fn new() -> Text {
        let mut db = fontdb::Database::new();
        for path in [
            "fonts/wavey/Manrope-Bold.ttf",
            "fonts/wavey/Manrope-Medium.ttf",
        ] {
            if let Some(bytes) = wavey_core_content::get(path) {
                db.load_font_data(bytes.to_vec());
            }
        }
        Text {
            fonts: FontSystem::new_with_locale_and_db("en-US".into(), db),
            cache: SwashCache::new(),
        }
    }

    /// `text` centred in `rect`, white, at `size` pixels.
    fn draw(&mut self, canvas: &mut Canvas, rect: Rect, text: &str, size: f32, bold: bool) {
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.25));
        let mut buffer = buffer.borrow_with(&mut self.fonts);
        buffer.set_size(Some(rect.w), Some(rect.h));
        let attrs = Attrs::new()
            .family(Family::Name("Manrope"))
            .weight(if bold { Weight::BOLD } else { Weight::MEDIUM });
        buffer.set_text(text, &attrs, Shaping::Advanced, Some(Align::Center));
        let height: f32 = buffer.layout_runs().map(|run| run.line_height).sum();
        let top = rect.y + ((rect.h - height) / 2.0).max(0.0);
        let (left, top) = (rect.x.round() as i32, top.round() as i32);
        buffer.draw(
            &mut self.cache,
            Color::rgb(255, 255, 255),
            |x, y, w, h, color| {
                let rgb = [color.r(), color.g(), color.b()];
                for dy in 0..h as i32 {
                    for dx in 0..w as i32 {
                        canvas.blend(left + x + dx, top + y + dy, rgb, color.a());
                    }
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_stack_inside_the_centred_panel() {
        let at = layout(1280, 720, 1.0);
        assert!((at.panel.x + at.panel.w / 2.0 - 640.0).abs() < 1.0);
        assert!((at.panel.y + at.panel.h / 2.0 - 360.0).abs() < 1.0);
        for pair in at.buttons.windows(2) {
            assert!(pair[0].1.y + pair[0].1.h <= pair[1].1.y);
        }
        let last = at.buttons[2].1;
        assert!(last.y + last.h <= at.panel.y + at.panel.h);
        let big = layout(2560, 1440, 2.0);
        assert!(
            (big.panel.w - 2.0 * at.panel.w).abs() < 1.0,
            "scales with the display"
        );
    }

    #[test]
    fn a_click_lands_on_the_button_under_it_only_while_open() {
        let mut menu = Menu::default();
        let at = layout(800, 600, 1.0);
        let middle = |r: Rect| [r.x + r.w / 2.0, r.y + r.h / 2.0];
        assert_eq!(menu.hit(middle(at.buttons[1].1), 800, 600, 1.0), None);
        menu.open = true;
        for (choice, rect) in at.buttons {
            assert_eq!(menu.hit(middle(rect), 800, 600, 1.0), Some(choice));
        }
        assert_eq!(menu.hit([1.0, 1.0], 800, 600, 1.0), None);
    }

    #[test]
    fn keys_pick_what_the_labels_say() {
        assert_eq!(Choice::for_key(KeyCode::Escape), Some(Choice::Resume));
        assert_eq!(Choice::for_key(KeyCode::KeyR), Some(Choice::Reset));
        assert_eq!(Choice::for_key(KeyCode::KeyL), Some(Choice::Leave));
        assert_eq!(Choice::for_key(KeyCode::KeyW), None);
    }

    #[test]
    fn drawing_dims_the_game_and_writes_the_labels() {
        let (w, h) = (400, 300);
        let mut pixels = vec![200u8; (w * h * 4) as usize];
        let mut menu = Menu::default();
        menu.draw(&mut pixels, w, h, 1.0, "Obby");
        assert!(pixels.iter().all(|p| *p == 200), "closed: untouched");
        menu.open = true;
        menu.draw(&mut pixels, w, h, 1.0, "Obby");
        assert_eq!(&pixels[..3], &[80, 80, 80], "a corner is dimmed");
        let at = layout(w, h, 1.0);
        let rect = at.buttons[0].1;
        let row = |y: f32| -> Vec<u8> {
            let y = y as u32;
            (rect.x as u32..(rect.x + rect.w) as u32)
                .map(|x| pixels[((y * w + x) * 4) as usize])
                .collect()
        };
        let brightest = (0..rect.h as u32)
            .flat_map(|dy| row(rect.y + dy as f32))
            .max()
            .unwrap();
        assert!(
            brightest > 180,
            "white label text on the button: {brightest}"
        );
    }
}
