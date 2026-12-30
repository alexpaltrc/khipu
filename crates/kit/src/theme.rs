/*
 * This file is part of Khipu.
 *
 * Copyright (C) 2026 Alex Palacios
 *
 * Khipu is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * Khipu is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with Khipu.  If not, see <https://www.gnu.org/licenses/>.
 */

//! Every colour, by role, for each theme, and the one global that says which is on.
//!
//! A palette is made from what Windows says (the accent, or the colours of a contrast theme) as
//! plain bytes: reading Windows is the app's business, not this crate's. In a contrast theme every
//! role is one of the user's colours exactly as it is, never mixed, and what is chosen or
//! pointed at takes a pair of its own, ground and ink ([`crate::ground`]).

use crate::ground::{self, Ground};

use gpui::{App, BoxShadow, Global, HighlightStyle, Hsla, Rgba, UnderlineStyle, WindowAppearance, WindowBackgroundAppearance, black, px, white};

/// How much of a surface there is over Mica.
const LAID: f32 = 0.7;
/// How much of the page's colour there is over acrylic, which has whatever is under the window in it.
const FLOATING: f32 = 0.85;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
    pub light: bool,
    pub contrast: bool,
    /// How much of the page is its own colour where Mica could show: all of it in the themes that are a
    /// colour of their own, and something in between only while one turns into another.
    pub(crate) solid: f32,
    /// How dark the theme is, from 0 to 1, for what is as strong as that ([`Palette::by_depth`]).
    pub(crate) depth: f32,

    pub window: Hsla,
    /// Dialogs, menus, sections.
    pub card: Hsla,
    /// Set into a card.
    pub sunken: Hsla,
    /// Fields and cards of rows, where words are read or written.
    pub paper: Hsla,
    /// Buttons and whatever else is pressed. What is drawn on one goes through
    /// [`Palette::on_control`].
    pub control: Hsla,
    pub control_hover: Hsla,
    pub control_pressed: Hsla,
    pub(crate) control_text: Hsla,
    /// Dividers and the edge of a card.
    pub hairline: Hsla,
    /// The edge of something that can be pressed or typed in.
    pub line_strong: Hsla,
    /// What there is to see of a control that is empty: the edge of a box or a switch, the foot of a field.
    pub stroke: Hsla,

    pub text: Hsla,
    pub secondary: Hsla,
    pub tertiary: Hsla,
    pub disabled: Hsla,

    /// Washes, laid over whatever is beneath: the grey of the design on the page, and the same step
    /// on a card.
    pub hover: Hsla,
    pub selected: Hsla,
    pub selected_hover: Hsla,

    pub danger: Hsla,
    pub caution: Hsla,
    pub success: Hsla,

    /// Lines and washes in the accent.
    pub accent: Hsla,
    /// Words and icons in the accent: a step further from the page, so that they are easy to read.
    pub accent_text: Hsla,
    /// A fill in the accent, and the ink on it.
    pub accent_fill: Hsla,
    pub on_accent: Hsla,
    /// The ring that points at the hidden theme.
    pub spotlight: Hsla,
}

/// The accent the user chose, in the two shades a theme takes from it. A colour alone is both.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Accent {
    pub fill: [u8; 3],
    pub text: [u8; 3],
}

impl From<[u8; 3]> for Accent {
    fn from(color: [u8; 3]) -> Self {
        Self { fill: color, text: color }
    }
}

/// The colours of the contrast theme the user chose, by Windows' own names.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Contrast {
    pub window: [u8; 3],
    pub text: [u8; 3],
    pub highlight: [u8; 3],
    pub highlight_text: [u8; 3],
    pub hotlight: [u8; 3],
    pub gray: [u8; 3],
    pub button_face: [u8; 3],
    pub button_text: [u8; 3],
}

fn hex(c: u32) -> Hsla {
    gpui::rgb(c).into()
}

fn bytes([r, g, b]: [u8; 3]) -> Hsla {
    hex(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
}

/// A shadow of which only a share is there.
pub(crate) fn faint(shadow: Vec<BoxShadow>, share: f32) -> Vec<BoxShadow> {
    shadow.into_iter().map(|shadow| BoxShadow { color: shadow.color.opacity(share), ..shadow }).collect()
}

/// `a` with `amount` of `b` mixed in, channel by channel as it is written on the screen.
pub fn mix(a: Hsla, b: Hsla, amount: f32) -> Hsla {
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let m = |x: f32, y: f32| x + (y - x) * amount;
    Rgba { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: m(a.a, b.a) }.into()
}

/// How far apart two colours are, as the web measures it.
pub(crate) fn apart(a: Hsla, b: Hsla) -> f32 {
    let light = |c: Hsla| {
        let c = c.to_rgb();
        let [r, g, b] = [c.r, c.g, c.b].map(|v| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The ink that reads on `fill`: near black on a light one, white on a dark one.
fn ink_on(fill: Hsla) -> Hsla {
    let c = fill.to_rgb();
    if 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b > 140.0 / 255.0 { hex(0x101014) } else { white() }
}

impl Palette {
    pub fn light(accent: impl Into<Accent>) -> Self {
        let Accent { fill, text } = accent.into();
        let accent = bytes(fill);
        let wash = |alpha: f32| black().opacity(alpha / 255.0);
        Self {
            light: true,
            contrast: false,
            solid: 0.0,
            depth: 0.0,
            window: hex(0xF3F3F3),
            card: hex(0xFBFBFB),
            sunken: hex(0xF3F3F3),
            paper: hex(0xFFFFFF),
            control: hex(0xFFFFFF),
            control_hover: hex(0xF6F6F6),
            control_pressed: hex(0xF0F0F0),
            control_text: hex(0x1B1B1B),
            hairline: hex(0xE0E0E0),
            line_strong: hex(0xD4D4D4),
            stroke: hex(0x868686),
            text: hex(0x1B1B1B),
            secondary: hex(0x5F5F5F),
            tertiary: hex(0x696969),
            disabled: hex(0xA0A0A0),
            hover: wash(6.0),
            selected: wash(9.0),
            selected_hover: wash(16.0),
            danger: hex(0xC42B1C),
            caution: hex(0x9D5D00),
            success: hex(0x0F7B0F),
            accent,
            accent_text: bytes(text),
            accent_fill: accent,
            on_accent: ink_on(accent),
            spotlight: hex(0x8A78D6),
        }
        .with_legible_accent()
    }

    pub fn dark(accent: impl Into<Accent>) -> Self {
        let Accent { fill, text } = accent.into();
        let accent = bytes(fill);
        let wash = |alpha: f32| white().opacity(alpha / 255.0);
        Self {
            light: false,
            contrast: false,
            solid: 0.0,
            depth: 1.0,
            window: hex(0x202020),
            card: hex(0x2B2B2B),
            sunken: hex(0x1C1C1C),
            paper: hex(0x2D2D2D),
            control: hex(0x2D2D2D),
            control_hover: hex(0x323232),
            control_pressed: hex(0x272727),
            control_text: white(),
            hairline: hex(0x333333),
            line_strong: hex(0x454545),
            stroke: hex(0x9A9A9A),
            text: white(),
            secondary: hex(0xCFCFCF),
            tertiary: hex(0x9E9E9E),
            disabled: hex(0x787878),
            hover: wash(10.0),
            selected: wash(15.0),
            selected_hover: wash(21.0),
            danger: hex(0xFF99A4),
            caution: hex(0xFCE100),
            success: hex(0x6CCB5F),
            accent,
            accent_text: bytes(text),
            accent_fill: accent,
            on_accent: ink_on(accent),
            spotlight: hex(0xA99BE7),
        }
        .with_legible_accent()
    }

    /// «Ultra oscuro»: a black window, which an OLED screen does not light at all, and every layer
    /// over it the same step apart as in the dark theme, only smaller.
    pub fn ultra_dark(accent: impl Into<Accent>) -> Self {
        Self {
            solid: 1.0,
            window: hex(0x000000),
            card: hex(0x121212),
            sunken: hex(0x000000),
            paper: hex(0x1C1C1C),
            control: hex(0x1C1C1C),
            control_hover: hex(0x242424),
            control_pressed: hex(0x171717),
            hairline: hex(0x262626),
            line_strong: hex(0x3A3A3A),
            hover: white().opacity(20.0 / 255.0),
            selected: white().opacity(28.0 / 255.0),
            selected_hover: white().opacity(36.0 / 255.0),
            ..Self::dark(accent)
        }
    }

    /// The hidden theme, in the colours of Khipu's own identity. Its accent is its ink.
    pub fn khipu() -> Self {
        Self {
            solid: 1.0,
            window: hex(0xA99BE7),
            card: hex(0xDDD2F7),
            sunken: hex(0xCBC0F2),
            paper: hex(0xE9E3FA),
            control: hex(0xE9E3FA),
            control_hover: hex(0xE3DCF9),
            control_pressed: hex(0xDCD3F6),
            control_text: hex(0x211B37),
            hairline: hex(0xBBADEC),
            line_strong: hex(0x5B4878),
            stroke: hex(0x5B4878),
            text: hex(0x211B37),
            secondary: hex(0x392F52),
            tertiary: hex(0x3E3358),
            disabled: hex(0x7A6CA8),
            hover: hex(0xB6A9EC),
            selected: hex(0xC2B6F0),
            selected_hover: hex(0xCABFF3),
            danger: hex(0x700B1B),
            caution: hex(0x533100),
            success: hex(0x08430A),
            spotlight: hex(0x5B4878),
            ..Self::light([0x21, 0x1B, 0x37])
        }
    }

    pub fn contrast(c: Contrast) -> Self {
        let (window, text, gray) = (bytes(c.window), bytes(c.text), bytes(c.gray));
        let face = bytes(c.button_face);
        Self {
            light: window.l > 0.5,
            contrast: true,
            solid: 1.0,
            depth: if window.l > 0.5 { 0.0 } else { 1.0 },
            window,
            card: window,
            sunken: window,
            paper: window,
            control: face,
            control_hover: face,
            control_pressed: face,
            control_text: bytes(c.button_text),
            hairline: text,
            line_strong: bytes(c.button_text),
            stroke: bytes(c.button_text),
            text,
            secondary: text,
            tertiary: text,
            disabled: gray,
            hover: bytes(c.highlight),
            selected: bytes(c.highlight),
            selected_hover: bytes(c.highlight),
            danger: text,
            caution: text,
            success: text,
            accent: bytes(c.hotlight),
            accent_text: bytes(c.hotlight),
            accent_fill: bytes(c.highlight),
            on_accent: bytes(c.highlight_text),
            spotlight: bytes(c.hotlight),
        }
    }

    /// A contrast theme on something else than its page: one ground and one ink for everything there.
    fn grounded(self, ground: Ground) -> Self {
        let (ground, ink) = match ground {
            Ground::Page => return self,
            Ground::Lit => (self.accent_fill, self.on_accent),
            Ground::Turned => (self.on_accent, self.accent_fill),
        };
        Self {
            light: self.light,
            contrast: self.contrast,
            solid: self.solid,
            depth: self.depth,
            window: ground,
            card: ground,
            sunken: ground,
            paper: ground,
            control: ground,
            control_hover: ground,
            control_pressed: ground,
            control_text: ink,
            hairline: ink,
            line_strong: ink,
            stroke: ink,
            text: ink,
            secondary: ink,
            tertiary: ink,
            disabled: ink,
            hover: ink,
            selected: ink,
            selected_hover: ink,
            danger: ink,
            caution: ink,
            success: ink,
            accent: ink,
            accent_text: ink,
            accent_fill: ink,
            on_accent: ground,
            spotlight: ink,
        }
    }

    /// Some accents are too close to the page even in the shade meant for words: those go on, away from
    /// it, until they can be read.
    fn with_legible_accent(mut self) -> Self {
        let (given, away) = (self.accent_text, if self.light { black() } else { white() });
        let further = (1..=20).map(|step| mix(given, away, step as f32 / 20.0));
        self.accent_text = std::iter::once(given).chain(further).find(|ink| self.can_read(*ink)).unwrap_or(away);
        self
    }

    /// Whether words in `ink` can be read on every surface, on a pill and on a row that is chosen.
    fn can_read(&self, ink: Hsla) -> bool {
        let over = |ground: Hsla, wash: Hsla| mix(ground, wash.alpha(1.0), wash.a);
        let bare = [self.window, self.card, self.sunken, self.paper, over(self.window, self.selected_hover)];
        bare.into_iter().chain(bare.map(|ground| over(ground, self.pill()))).all(|ground| apart(ink, ground) >= 4.5)
    }

    /// How strong a shadow or a wash is: one share on light and another on dark.
    pub fn by_depth(&self, light: f32, dark: f32) -> f32 {
        light + (dark - light) * self.depth
    }

    /// `ink` as it is on something that is pressed: in a contrast theme there is only one that can be
    /// read there.
    pub fn on_control(&self, ink: Hsla) -> Hsla {
        if self.contrast { self.control_text } else { ink }
    }

    /// What a search found, in the middle of other words: in the accent, as strong as it can be read, and
    /// where that is no colour of its own, underlined.
    pub fn mark(&self) -> HighlightStyle {
        // In a contrast theme the words may be on anything, and only their own ink is sure to be read.
        let ink = if self.can_read(self.accent) { self.accent } else { self.accent_text };
        let color = (!self.contrast).then_some(ink);
        let line = if self.contrast { None } else { Some(ink.opacity(0.6)) };
        let underline = (self.contrast || ink == self.text).then(|| UnderlineStyle { thickness: px(1.0), color: line, wavy: false });
        HighlightStyle { color, underline, ..Default::default() }
    }

    /// Behind a question or a date inside an expansion.
    pub fn pill(&self) -> Hsla {
        if self.contrast { self.window } else { self.accent.opacity(self.by_depth(0.14, 0.24)) }
    }

    /// Behind selected text, and the ink of what is selected where it has to change.
    pub fn selection(&self) -> (Hsla, Option<Hsla>) {
        if self.contrast {
            (self.accent_fill, Some(self.on_accent))
        } else {
            (self.accent.opacity(self.by_depth(0.28, 0.38)), None)
        }
    }

    /// One role on its way to being another. A contrast theme goes from one to the other at once:
    /// what is in between is not one of its colours.
    pub fn melt(&self, from: Hsla, to: Hsla, share: f32) -> Hsla {
        if self.contrast { if share < 0.5 { from } else { to } } else { mix(from, to, share.clamp(0.0, 1.0)) }
    }

    /// Behind a whole notice in this colour.
    pub fn tint(&self, color: Hsla) -> Hsla {
        if self.contrast { self.window } else { color.opacity(self.by_depth(0.09, 0.16)) }
    }

    /// The shadow of a tooltip, too short to reach the control it is about.
    pub fn tip_shadow(&self) -> Vec<BoxShadow> {
        self.shadow(4.0, 8.0)
    }

    /// The shadow of a menu or a card that floats.
    pub fn popup_shadow(&self) -> Vec<BoxShadow> {
        self.shadow(4.0, 16.0)
    }

    /// The shadow of a dialog.
    pub fn dialog_shadow(&self) -> Vec<BoxShadow> {
        self.shadow(12.0, 32.0)
    }

    fn shadow(&self, y: f32, blur: f32) -> Vec<BoxShadow> {
        if self.contrast {
            return Vec::new();
        }
        let ink = black().opacity(self.by_depth(36.0, 100.0) / 255.0);
        vec![BoxShadow::new(px(0.0), px(y), ink).blur_radius(px(blur))]
    }
}

/// What is on right now. Everything drawn reads it; only [`Theme::install`] and [`Theme::turn`] change it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    pub palette: Palette,
    /// How large the letters are, over the size Windows gives them: more when the person asked Windows for
    /// larger text, and a little less where the screen is short.
    pub text_scale: f32,
    /// Whether this Windows can draw Mica. Without it the page is solid.
    pub mica: bool,
}

impl Global for Theme {}

impl Default for Theme {
    fn default() -> Self {
        Self { palette: Palette::light([0x00, 0x67, 0xC0]), text_scale: 1.0, mica: false }
    }
}

impl Theme {
    /// In a contrast theme, as it is on the ground of what is being drawn ([`crate::ground`]).
    pub fn of(cx: &App) -> Self {
        let theme: Self = cx.try_global().copied().unwrap_or_default();
        if theme.palette.contrast { Self { palette: theme.palette.grounded(ground::now()), ..theme } } else { theme }
    }

    /// Puts it on at once: every window is drawn again in it, and Windows' own edges follow.
    pub fn install(self, cx: &mut App) {
        crate::turn::stop(cx);
        if cx.try_global() == Some(&self) {
            return;
        }
        crate::label::choose_families(cx);
        self.dress_windows(cx);
        self.wear(cx);
    }

    /// Tells Windows whether its part of a window is light or dark.
    pub(crate) fn dress_windows(&self, cx: &App) {
        cx.set_window_appearance(Some(if self.palette.light { WindowAppearance::Light } else { WindowAppearance::Dark }));
    }

    /// Draws every window in it, if it is another.
    pub(crate) fn wear(self, cx: &mut App) {
        if cx.try_global() != Some(&self) {
            cx.set_global(self);
            cx.refresh_windows();
        }
    }

    /// What a window is made of. The app gives the quick bar acrylic instead, for [`Theme::floating`].
    pub fn backdrop(&self) -> WindowBackgroundAppearance {
        if self.mica && self.palette.solid < 1.0 { WindowBackgroundAppearance::MicaBackdrop } else { WindowBackgroundAppearance::Opaque }
    }

    /// Whether a page has Mica behind it instead of a colour.
    fn on_mica(&self) -> bool {
        self.backdrop() != WindowBackgroundAppearance::Opaque
    }

    /// What a page is painted with: over Mica, nothing.
    pub fn page(&self) -> Hsla {
        if self.on_mica() { self.palette.window.opacity(self.palette.solid) } else { self.palette.window }
    }

    /// What a window that comes and goes over others is painted with, where a page would have [`Theme::page`].
    pub fn floating(&self) -> Hsla {
        if self.on_mica() { self.palette.window.opacity(FLOATING + (1.0 - FLOATING) * self.palette.solid) } else { self.palette.window }
    }

    /// One of the palette's surfaces as it lies on a page: over Mica, some of it comes through.
    pub fn laid(&self, surface: Hsla) -> Hsla {
        if self.on_mica() { surface.opacity(LAID + (1.0 - LAID) * self.palette.solid) } else { surface }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A contrast theme is the user's eight colours and nothing in between, which is what makes it
    /// legible to whoever chose it.
    #[test]
    fn a_contrast_theme_is_only_its_own_colours() {
        let named = [[1, 0, 0], [2, 0, 0], [3, 0, 0], [4, 0, 0], [5, 0, 0], [6, 0, 0], [7, 0, 0], [8, 0, 0]];
        let [window, text, highlight, highlight_text, hotlight, gray, button_face, button_text] = named;
        let p = Palette::contrast(Contrast { window, text, highlight, highlight_text, hotlight, gray, button_face, button_text });
        let (selection, selected) = p.selection();
        let used = [
            p.window, p.card, p.sunken, p.paper, p.control, p.control_hover, p.control_pressed, p.control_text, p.hairline, p.line_strong, p.stroke, p.text,
            p.secondary, p.tertiary, p.disabled, p.hover, p.selected, p.selected_hover, p.danger, p.caution, p.success, p.accent, p.accent_text, p.accent_fill,
            p.on_accent, p.spotlight, p.pill(), selection,
        ];
        assert!(used.into_iter().chain(selected).all(|color| named.contains(&bytes_of(color))));
        assert!(p.popup_shadow().is_empty());
        // What is chosen or pointed at takes the pair Windows has for it, ground and ink.
        assert_eq!([p.hover, p.selected, p.selected_hover].map(bytes_of), [highlight; 3]);
        for (lit, (under, over)) in [(p.grounded(Ground::Lit), (highlight, highlight_text)), (p.grounded(Ground::Turned), (highlight_text, highlight))] {
            let grounds = [lit.window, lit.card, lit.sunken, lit.paper, lit.control, lit.control_hover, lit.control_pressed, lit.on_accent, lit.pill()];
            assert!(grounds.into_iter().all(|color| bytes_of(color) == under));
            let inks = [
                lit.text, lit.secondary, lit.tertiary, lit.disabled, lit.control_text, lit.hairline, lit.line_strong, lit.stroke, lit.danger, lit.caution, lit.success,
                lit.accent, lit.accent_text, lit.accent_fill, lit.spotlight, lit.hover, lit.selected, lit.selected_hover,
            ];
            assert!(inks.into_iter().all(|color| bytes_of(color) == over));
        }
        // Each ink stands on its own surface, however the user has paired them.
        assert_eq!([p.window, p.card, p.paper].map(bytes_of), [window; 3]);
        assert_eq!((bytes_of(p.control), bytes_of(p.on_control(p.danger))), (button_face, button_text));
    }

    /// What Mica makes of a wallpaper of one colour: as light as the theme's own page, with some of its hue.
    fn mica_over(wallpaper: Hsla, p: &Palette) -> Hsla {
        let light = |c: [f32; 3]| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
        let rgb = |c: Hsla| { let c = c.to_rgb(); [c.r, c.g, c.b] };
        let (page, paper) = (light(rgb(p.window)), rgb(wallpaper));
        let moved = paper.map(|v| v + page - light(paper));
        let (least, most) = (moved.iter().copied().fold(f32::MAX, f32::min), moved.iter().copied().fold(f32::MIN, f32::max));
        let fit = moved.map(|v| {
            let v = if least < 0.0 { page + (v - page) * page / (page - least) } else { v };
            if most > 1.0 { page + (v - page) * (1.0 - page) / (most - page) } else { v }
        });
        let tinted = Hsla::from(Rgba { r: fit[0], g: fit[1], b: fit[2], a: 1.0 });
        mix(tinted, p.window, if p.light { 0.5 } else { 0.8 })
    }

    /// Whatever the wallpaper, on the page itself and on a card that lets it through.
    #[test]
    fn words_can_be_read_over_mica() {
        let wallpapers = [0xFFFFFF, 0x000000, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x7A1FA2].map(hex);
        for palette in [Theme::default().palette, Palette::dark([0x4C, 0xC2, 0xFF])] {
            let theme = Theme { palette, mica: true, ..Theme::default() };
            assert_eq!(theme.page().a, 0.0, "nothing is over Mica");
            for ground in wallpapers.map(|wallpaper| mica_over(wallpaper, &palette)) {
                let laid = [palette.card, palette.sunken, palette.paper].map(|surface| mix(ground, surface, theme.laid(surface).a));
                for ink in [palette.text, palette.secondary, palette.tertiary, palette.danger, palette.caution, palette.success, palette.accent_text] {
                    for ground in [ground, laid[0], laid[1], laid[2]] {
                        let ratio = apart(ink, ground);
                        assert!(ratio >= 4.5, "{:?} on {:?}: {ratio}", ink.to_rgb(), ground.to_rgb());
                    }
                }
            }
        }
        // The themes that are a colour of their own, and a Windows without it, have all of theirs.
        for (palette, mica) in [(Palette::khipu(), true), (Palette::ultra_dark([0; 3]), true), (Theme::default().palette, false)] {
            let theme = Theme { palette, mica, ..Theme::default() };
            assert_eq!((theme.page(), theme.laid(palette.card)), (palette.window, palette.card));
        }
    }

    /// Over the grounds acrylic was seen to leave at worst: dark over a white page and light over a black
    /// one, and over the strongest colours in them.
    #[test]
    fn words_can_be_read_over_acrylic() {
        let light = [0x949494, 0x81A7B6, 0xCB9280, 0xB5A67F];
        let dark = [0x909090, 0xA46A59, 0x907E56, 0x5C8090];
        for (palette, grounds) in [(Theme::default().palette, light), (Palette::dark([0x4C, 0xC2, 0xFF]), dark)] {
            let theme = Theme { palette, mica: true, ..Theme::default() };
            for ground in grounds.map(hex) {
                let ground = mix(ground, palette.window, theme.floating().a);
                let row = mix(ground, Hsla { a: 1.0, ..palette.selected }, palette.selected.a);
                let foot = mix(ground, palette.sunken, theme.laid(palette.sunken).a);
                for ink in [palette.text, palette.secondary, palette.accent_text] {
                    for ground in [ground, row, foot] {
                        let ratio = apart(ink, ground);
                        assert!(ratio >= 4.5, "{:?} on {:?}: {ratio}", ink.to_rgb(), ground.to_rgb());
                    }
                }
            }
        }
        let still = Theme { palette: Palette::khipu(), mica: true, ..Theme::default() };
        assert_eq!(still.floating(), still.palette.window);
    }

    fn bytes_of(color: Hsla) -> [u8; 3] {
        let c = color.to_rgb();
        assert_eq!(c.a, 1.0);
        [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
    }

    /// Words keep the contrast the web asks for on everything they can stand on.
    #[test]
    fn words_can_be_read_on_every_surface() {
        for (_, p) in crate::studio::themes() {
            for ink in [p.text, p.secondary, p.tertiary, p.danger, p.caution, p.success] {
                for (ink, surface) in [(ink, p.window), (ink, p.card), (ink, p.paper), (p.on_control(ink), p.control)] {
                    let ratio = apart(ink, surface);
                    assert!(ratio >= 4.5, "{:?} on {:?}: {ratio}", ink.to_rgb(), surface.to_rgb());
                }
            }
        }
    }

    /// Whatever the accent, and however close its shades are to the page.
    #[test]
    fn words_in_the_accent_can_be_read() {
        let blue = (Accent { fill: [0x00, 0x67, 0xC0], text: [0x00, 0x3E, 0x92] }, Accent { fill: [0x4C, 0xC2, 0xFF], text: [0x99, 0xEB, 0xFF] });
        let alone = [[0x6B, 0x69, 0xD6], [0xFF, 0xB9, 0x00], [0xE8, 0x11, 0x23], [0x10, 0x7C, 0x10], [0xE3, 0x00, 0x8C], [0x00, 0xB7, 0xC3], [0xF7, 0x63, 0x0C]];
        for (light, dark) in alone.map(|color| (color.into(), color.into())).into_iter().chain([blue]) {
            for p in [Palette::light(light), Palette::dark(dark), Palette::ultra_dark(dark)] {
                for ground in [p.window, p.card, p.sunken, p.paper] {
                    let pill = mix(ground, p.accent, p.pill().a);
                    assert!([ground, pill].iter().all(|ground| apart(p.accent_text, *ground) >= 4.5), "{light:?} on {:?}", ground.to_rgb());
                }
            }
        }
        // A shade that is far enough is the one Windows gives.
        assert_eq!(bytes_of(Palette::light(blue.0).accent_text), blue.0.text);
        assert_eq!(bytes_of(Palette::dark(blue.1).accent_text), blue.1.text);
        assert_eq!(Palette::khipu().accent_text, Palette::khipu().text);
    }

    /// An empty box, a switch that is off and the foot of a field are there to be seen, wherever they stand.
    #[test]
    fn an_empty_control_can_be_told() {
        for (name, p) in crate::studio::themes().into_iter().filter(|(_, p)| !p.contrast) {
            for surface in [p.window, p.card, p.sunken, p.paper, p.control, p.control_hover] {
                let ratio = apart(p.stroke, surface);
                assert!(ratio >= 3.0, "{name}: {ratio} on {:?}", surface.to_rgb());
            }
        }
    }

    #[test]
    fn ink_follows_its_fill() {
        assert_eq!(ink_on(hex(0x0067C0)), white());
        assert_eq!(ink_on(hex(0x4CC2FF)), hex(0x101014));
        assert_eq!(ink_on(Palette::khipu().accent_fill), white());
    }
}
