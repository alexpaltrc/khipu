//! Every colour the window uses, by role, for each theme. The values are the app's own
//! (`src/app/palette.rs`), so a difference between the two windows is never a different colour.

use gpui::{Hsla, Rgba};

use crate::theme::{self, ThemeMode};

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub light: bool,
    /// Mica shows through the page. Off for the themes that are a colour of their own.
    pub mica: bool,
    pub contrast: bool,
    pub window: Hsla,
    pub card: Hsla,
    pub control: Hsla,
    pub hairline: Hsla,
    pub line_strong: Hsla,
    pub text: Hsla,
    pub secondary: Hsla,
    pub tertiary: Hsla,
    pub disabled: Hsla,
    pub selected: Hsla,
    pub hover: Hsla,
    pub selected_hover: Hsla,
    pub danger: Hsla,
    pub caution: Hsla,
    pub success: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    /// The title bar's colour and its words, where it is not Windows' own.
    pub caption: Option<([u8; 3], [u8; 3])>,
}

fn hex(c: u32) -> Hsla {
    gpui::rgb(c).into()
}

fn rgb(c: [u8; 3]) -> Hsla {
    let [r, g, b] = c.map(|v| f32::from(v) / 255.0);
    Rgba { r, g, b, a: 1.0 }.into()
}

/// `a` with `k` of `b` mixed in, channel by channel as it is written on the screen.
pub fn mix(a: Hsla, b: Hsla, k: f32) -> Hsla {
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let m = |x: f32, y: f32| x + (y - x) * k;
    Rgba { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: m(a.a, b.a) }.into()
}

/// Ink that reads on `fill`: near black on a light one, white on a dark one.
fn ink_on(fill: Hsla) -> Hsla {
    let c = fill.to_rgb();
    if 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b > 140.0 / 255.0 { hex(0x101014) } else { gpui::white() }
}

impl Palette {
    pub fn of(mode: ThemeMode) -> Self {
        if let Some(c) = theme::contrast_palette() {
            return Self::contrast(c);
        }
        let light = mode.is_light();
        let (r, g, b) = theme::system_accent(light);
        let accent = if mode == ThemeMode::Khipu { hex(0x211B37) } else { rgb([r, g, b]) };
        let veil = |alpha: f32| if light { gpui::black().opacity(alpha / 255.0) } else { gpui::white().opacity(alpha / 255.0) };
        let base = if light {
            Self {
                light,
                mica: true,
                contrast: false,
                window: hex(0xF3F3F3),
                card: hex(0xFBFBFB),
                control: hex(0xFFFFFF),
                hairline: hex(0xE0E0E0),
                line_strong: hex(0xD4D4D4),
                text: hex(0x1B1B1B),
                secondary: hex(0x5F5F5F),
                tertiary: hex(0x707070),
                disabled: hex(0xA0A0A0),
                selected: veil(9.0),
                hover: veil(6.0),
                selected_hover: veil(16.0),
                danger: hex(0xC42B1C),
                caution: hex(0x9D5D00),
                success: hex(0x0F7B0F),
                accent,
                on_accent: ink_on(accent),
                caption: None,
            }
        } else {
            Self {
                light,
                mica: true,
                contrast: false,
                window: hex(0x202020),
                card: hex(0x2B2B2B),
                control: hex(0x2D2D2D),
                hairline: hex(0x333333),
                line_strong: hex(0x454545),
                text: gpui::white(),
                secondary: hex(0xCFCFCF),
                tertiary: hex(0x9E9E9E),
                disabled: hex(0x787878),
                selected: veil(15.0),
                hover: veil(10.0),
                selected_hover: veil(21.0),
                danger: hex(0xFF99A4),
                caution: hex(0xFCE100),
                success: hex(0x6CCB5F),
                accent,
                on_accent: ink_on(accent),
                caption: None,
            }
        };
        match mode {
            ThemeMode::UltraDark => Self {
                mica: false,
                window: hex(0x000000),
                card: hex(0x121212),
                control: hex(0x1C1C1C),
                hairline: hex(0x262626),
                line_strong: hex(0x3A3A3A),
                selected: hex(0x1C1C1C),
                hover: hex(0x141414),
                selected_hover: hex(0x242424),
                caption: Some(([0, 0, 0], [255, 255, 255])),
                ..base
            },
            ThemeMode::Khipu => Self {
                mica: false,
                window: hex(0xA99BE7),
                card: hex(0xDDD2F7),
                control: hex(0xE9E3FA),
                hairline: hex(0xBBADEC),
                line_strong: hex(0x5B4878),
                text: hex(0x211B37),
                secondary: hex(0x392F52),
                tertiary: hex(0x3E3358),
                disabled: hex(0x7A6CA8),
                selected: hex(0xC2B6F0),
                hover: hex(0xB6A9EC),
                selected_hover: hex(0xCABFF3),
                danger: hex(0x700B1B),
                caution: hex(0x533100),
                success: hex(0x08430A),
                caption: Some(([0xA9, 0x9B, 0xE7], [0x21, 0x1B, 0x37])),
                ..base
            },
            _ => base,
        }
    }

    /// Every role handed to a colour the user chose for it in Windows' contrast settings.
    fn contrast(c: theme::ContrastPalette) -> Self {
        let (window, text) = (rgb(c.window), rgb(c.text));
        Self {
            light: window.l > 0.5,
            mica: false,
            contrast: true,
            window,
            card: window,
            control: window,
            hairline: rgb(c.gray),
            line_strong: text,
            text,
            secondary: text,
            tertiary: text,
            disabled: rgb(c.gray),
            // The bar beside a row says it is chosen; an outline says where the pointer is.
            selected: window,
            hover: window,
            selected_hover: window,
            danger: text,
            caution: text,
            success: text,
            accent: rgb(c.hotlight),
            on_accent: window,
            caption: None,
        }
    }

    /// The page: nine tenths of the window's colour over Mica, or all of it without.
    pub fn page(&self) -> Hsla {
        self.window.opacity(if self.mica { 0.90 } else { 1.0 })
    }

    /// Behind a question or a date inside an expansion.
    pub fn pill(&self) -> Hsla {
        self.accent.opacity(if self.light { 0.14 } else { 0.24 })
    }

    /// The outline that takes the place of a wash in a contrast theme.
    pub fn ring(&self) -> Option<Hsla> {
        self.contrast.then_some(self.text)
    }

    pub fn selection(&self) -> Hsla {
        self.accent.opacity(if self.light { 0.28 } else { 0.38 })
    }
}
