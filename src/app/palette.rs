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


//! What the window wears: every colour, the type ramp, and which theme they come from.
//!
//! One token set, defined once here, for every screen: Windows 11's own, as WinUI 3 states them.
//! WinUI gives most of its fills as a translucent white or black over the window; they are resolved
//! here over the surface they are drawn on, because a stored alpha would be mixed with whatever
//! happened to be behind it.
//!
//!                      dark       light
//!   window             #202020    #F3F3F3   the neutral grey Settings and Explorer sit on
//!   layer              #2B2B2B    #FBFBFB   a section, a dialog
//!   sunken             #1C1C1C    #F3F3F3   a block of content set into a layer
//!   control            #2D2D2D    #FFFFFF   a button's body, a field
//!   divider            #333333    #E0E0E0   between two rows; round a layer
//!   control border     #454545    #D4D4D4   round something you press or type in
//!   text               #FFFFFF    #1B1B1B
//!   secondary text     #CFCFCF    #5F5F5F   labels, the quieter half of a pair
//!   tertiary text      #9E9E9E    #707070   previews and captions — still AA on the window
//!
//! The accent is not ours at all — it is the one the user picked in Windows, in the shade Fluent
//! assigns to each theme (see [`crate::theme::system_accent`]) — and it is spent sparingly: the
//! trigger, the bar beside the chosen row, the one primary button, focus.
//!
//! **Contrast themes win.** While one is on, every role above resolves to the colour the user chose
//! for it in Windows (see [`crate::theme::ContrastPalette`]) and no tint is mixed at all: a contrast
//! theme is an accessibility setting, and a blend of two of its colours is a colour it did not pick.
//!
//! Everything below is a `fn(is_light)`, never a stored pair, so a frame can never be drawn half in
//! one theme and half in the other.
//!
//! The three themes that keep a solid page (the hidden one, «Ultra oscuro», contrast) and Mica under
//! the rest are decided in [`apply_theme`].

use super::window::set_title_bar_colours;
use crate::theme::ThemeMode;
use eframe::egui;

static CONTRAST: std::sync::RwLock<Option<crate::theme::ContrastPalette>> =
    std::sync::RwLock::new(None);

/// The contrast theme in force, if any. A read lock and a copy: cheap enough to ask per widget.
pub fn contrast() -> Option<crate::theme::ContrastPalette> {
    CONTRAST.read().ok().and_then(|c| *c)
}

/// Re-reads whether a contrast theme is on. `true` when that changed since the last read.
pub fn refresh_contrast() -> bool {
    let now = crate::theme::contrast_palette();
    let Ok(mut stored) = CONTRAST.write() else {
        return false;
    };
    let changed = *stored != now;
    *stored = now;
    changed
}

/// Whether the contrast theme in force is a light one, so egui's own widgets pick the right half.
pub fn contrast_is_light() -> Option<bool> {
    contrast().map(|c| {
        let w = rgb(c.window);
        0.2126 * w.r() as f32 + 0.7152 * w.g() as f32 + 0.0722 * w.b() as f32 > 128.0
    })
}

fn rgb(c: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(c[0], c[1], c[2])
}

/// Whether the hidden theme («I got chiiills») is the one being worn. Set by [`set_khipu_palette`]
/// before the palette is (re)built, read by every token: a flag rather than an argument, because
/// the drawing code asks for colours by light or dark and has no business knowing there is a third.
static KHIPU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Puts the hidden theme's palette on, or takes it off. Takes effect at the next [`apply_theme`].
pub fn set_khipu_palette(on: bool) {
    KHIPU.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn khipu_palette() -> bool {
    KHIPU.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether «Ultra oscuro» is the one being worn: the dark palette with its surfaces on black. A
/// flag for the same reason as [`KHIPU`].
static ULTRA_DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn ultra_dark_palette() -> bool {
    ULTRA_DARK.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether the main window stands on Mica: the page is left clear and the backdrop Windows draws
/// shows through it. Set by [`apply_theme`] once Windows has said yes; a flag for the same reason as
/// [`KHIPU`].
static MICA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the main window could stand on Mica at all: Windows took the backdrop. Every palette but
/// the hidden theme, «Ultra oscuro» and a contrast theme then wears it.
pub(super) static MICA_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn mica() -> bool {
    MICA.load(std::sync::atomic::Ordering::Relaxed)
}

/// Keep a legible base even if a driver presents the transparent surface over black.
pub fn page_fill(is_light: bool) -> egui::Color32 {
    page_surface(win_background(is_light), mica())
}

fn page_surface(base: egui::Color32, backdrop: bool) -> egui::Color32 {
    if backdrop { base.gamma_multiply(0.90) } else { base }
}

/// Puts on the palette `mode` asks for, over light or dark. Takes effect at the next
/// [`apply_theme`].
pub fn set_palette_for(mode: ThemeMode) {
    set_khipu_palette(mode == ThemeMode::Khipu);
    ULTRA_DARK.store(mode == ThemeMode::UltraDark, std::sync::atomic::Ordering::Relaxed);
}

/// A dark surface as «Ultra oscuro» draws it. The window is black, the one colour an OLED screen
/// does not light at all; every layer keeps the step it had over the window in the dark theme,
/// only smaller, so a card, a field and a chosen row are still told apart. Text, the accent and
/// the status colours are not surfaces and pass through as they are: on black they only read
/// better.
fn ultra_dark_of(dark: u32) -> u32 {
    match dark {
        0x202020 => 0x000000, // window
        0x1C1C1C => 0x000000, // sunken: set into a layer, as the window is
        0x2B2B2B => 0x121212, // layer
        0x2D2D2D => 0x1C1C1C, // control, chosen row, InfoBar
        0x323232 => 0x242424, // control under the pointer, chosen row under it
        0x272727 => 0x171717, // control pressed
        0x292929 => 0x141414, // row under the pointer
        0x333333 => 0x262626, // divider
        0x454545 => 0x3A3A3A, // border of a control
        0x442726 => 0x3A1C1B, // InfoBar that failed
        other => other,
    }
}

/// One token: its dark value, its light value, its value in the hidden theme, and what it becomes
/// under a contrast theme.
///
/// The hidden theme is a light one, so its value stands in for the light value only; and a contrast
/// theme still wins over it, as over everything — that one is the user's accessibility choice.
/// Its values come from Khipu's own palette (`assets/khipu/`), and `khipu_palette_reads` holds
/// every pair that has to stay legible to the same floor or better.
fn token(
    is_light: bool,
    dark: u32,
    light: u32,
    khipu: u32,
    contrast_role: fn(&crate::theme::ContrastPalette) -> [u8; 3],
) -> egui::Color32 {
    if let Some(c) = contrast() {
        return rgb(contrast_role(&c));
    }
    let v = match (is_light, khipu_palette()) {
        (true, true) => khipu,
        (true, false) => light,
        (false, _) if ultra_dark_palette() => ultra_dark_of(dark),
        (false, _) => dark,
    };
    hex(v)
}

fn hex(v: u32) -> egui::Color32 {
    egui::Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// The hidden theme's accent: its ink, which is also its primary button — the darkest violet in
/// Khipu's palette, with white on it.
const KHIPU_ACCENT: u32 = 0x211B37;

/// The window itself — the surface every layer sits *on*, never the layer.
pub fn win_background(is_light: bool) -> egui::Color32 {
    token(is_light, 0x202020, 0xF3F3F3, 0xA99BE7, |c| c.window)
}

/// A layer: a section of a screen, a dialog.
pub fn win_card(is_light: bool) -> egui::Color32 {
    token(is_light, 0x2B2B2B, 0xFBFBFB, 0xDDD2F7, |c| c.window)
}

/// A block of content set *into* a layer: the full text of an expansion, a folder shown as a tag.
pub fn win_sunken(is_light: bool) -> egui::Color32 {
    token(is_light, 0x1C1C1C, 0xF3F3F3, 0xCBC0F2, |c| c.window)
}

/// The body of a button or field.
pub fn win_control(is_light: bool) -> egui::Color32 {
    token(is_light, 0x2D2D2D, 0xFFFFFF, 0xE9E3FA, |c| c.button_face)
}

/// The same control while the pointer is over it.
fn win_control_hover(is_light: bool) -> egui::Color32 {
    token(is_light, 0x323232, 0xF6F6F6, 0xE3DCF9, |c| c.button_face)
}

/// Pressed.
fn win_control_active(is_light: bool) -> egui::Color32 {
    token(is_light, 0x272727, 0xF0F0F0, 0xDCD3F6, |c| c.button_face)
}

/// The line between two rows, and the outline of a layer. The one divider colour.
pub fn hairline(is_light: bool) -> egui::Color32 {
    token(is_light, 0x333333, 0xE0E0E0, 0xBBADEC, |c| c.text)
}

/// Primary text.
fn win_text(is_light: bool) -> egui::Color32 {
    token(is_light, 0xFFFFFF, 0x1B1B1B, 0x211B37, |c| c.text)
}

/// Labels, and the quieter half of a pair.
pub fn secondary_text(is_light: bool) -> egui::Color32 {
    token(is_light, 0xCFCFCF, 0x5F5F5F, 0x392F52, |c| c.text)
}

/// The user's Windows accent, in the shade this theme uses.
///
/// A registry read, so it is called only when the palette is (re)built — never from drawing code.
/// Widgets that need the accent read it back out of the palette with [`accent`], which is a field
/// access. Under a contrast theme it is the colour Windows gives links: the one of its colours
/// meant to be read as coloured text on the window.
pub(super) fn read_system_accent(is_light: bool) -> egui::Color32 {
    if let Some(c) = contrast() {
        return rgb(c.hotlight);
    }
    // The hidden theme wears its own accent: a Windows blue on violet would be two brands at once.
    if is_light && khipu_palette() {
        return hex(KHIPU_ACCENT);
    }
    let (r, g, b) = crate::theme::system_accent(is_light);
    egui::Color32::from_rgb(r, g, b)
}

/// The accent colour currently in use.
///
/// [`tuned_visuals`] stores it in the palette, so every widget can read the same value for free
/// instead of each one going back to the registry. That distinction matters: this is called once
/// per row, on every frame, and a registry read in that position turns a list of eighty rows into
/// eighty registry reads sixty times a second.
pub fn accent(visuals: &egui::Visuals) -> egui::Color32 {
    visuals.hyperlink_color
}

/// A fill in the accent — the primary button, a ticked box — and the ink written on it.
pub fn accent_fill(visuals: &egui::Visuals) -> (egui::Color32, egui::Color32) {
    match contrast() {
        Some(c) => (rgb(c.highlight), rgb(c.highlight_text)),
        None => {
            let fill = accent(visuals);
            (fill, readable_on(fill))
        }
    }
}

/// Windows' «Efectos de animación», handed to what egui animates by itself: menus fading in, the
/// banner sliding, the list scrolling to a row. Off, all of it happens at once. What the app
/// animates itself — the hover wash, the switch, the saved row's tint — asks
/// [`crate::theme::animations_enabled`] directly.
pub(crate) fn apply_motion(ctx: &egui::Context) {
    let on = crate::theme::animations_enabled();
    let defaults = egui::Style::default();
    ctx.all_styles_mut(|style| {
        style.animation_time = if on { defaults.animation_time } else { 0.0 };
        style.scroll_animation = if on {
            defaults.scroll_animation
        } else {
            egui::style::ScrollAnimation::none()
        };
    });
}

/// Sets Windows 11's type ramp and control metrics.
///
/// Applied once at startup and never again: it only touches `text_styles` and `spacing`, which
/// `Context::set_visuals` does not overwrite — unlike the palette in [`tuned_visuals`], which has to
/// be re-applied on every theme switch.
pub(crate) fn apply_layout_style(ctx: &egui::Context, text_scale: f32) {
    // Windows 11's own ramp, in the same units egui measures in, rather than egui's defaults
    // multiplied by some factor:
    //
    //   Body / Button  14   the size nearly everything is set in
    //   Caption        12   counts, captions, key names — never a thing's name
    //   Subtitle       20   Semibold: the title of a screen or a dialog
    //   Monospace      13   triggers; a hair under body so they do not outweigh it
    //
    // Two weights, Regular and Semibold, as Fluent asks. Weight and colour do the separating, not
    // size; that is what keeps a hierarchy readable instead of merely small.
    let size = |points: f32| (points * text_scale).round();

    ctx.all_styles_mut(|style| {
        use egui::{FontFamily, FontId, TextStyle};
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(size(20.0), crate::fonts::semibold_family()),
        );
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new(size(14.0), FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(size(14.0), FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(size(12.0), FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(size(13.0), FontFamily::Monospace),
        );

        // Fluent's standard control is 32 tall with 11–12 of padding either side of its label.
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size.y = crate::ui::controls::FIELD_HEIGHT;
        style.spacing.indent = 20.0;
        style.spacing.menu_margin = egui::Margin::same(4);
    });
}

/// Repaints egui's stock palette in Windows 11's own colours.
///
/// Everything here is a plain colour/number swap the renderer already had to read anyway, so it
/// costs exactly nothing per frame — no extra textures or passes.
pub fn tuned_visuals(is_light: bool) -> egui::Visuals {
    let mut v = if is_light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    let accent = read_system_accent(is_light);
    let stroke = hairline(is_light);
    let text = win_text(is_light);
    let text_2 = secondary_text(is_light);

    // Fluent's control corner. See [`crate::ui::controls::RADIUS_CONTROL`], which is where every
    // other corner in the app is decided.
    let radius = egui::CornerRadius::same(crate::ui::controls::RADIUS_CONTROL);

    v.widgets.noninteractive.bg_fill = win_card(is_light);
    v.widgets.noninteractive.weak_bg_fill = win_card(is_light);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, stroke);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, text);

    v.widgets.inactive.bg_fill = win_control(is_light);
    v.widgets.inactive.weak_bg_fill = win_control(is_light);
    // Anything you can press or type in gets the firmer border: it marks the edge of a target,
    // where a divider only separates two things that are already apart.
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, line_strong(is_light));
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, text);

    v.widgets.hovered.bg_fill = win_control_hover(is_light);
    v.widgets.hovered.weak_bg_fill = win_control_hover(is_light);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, line_strong(is_light));
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, text);

    v.widgets.active.bg_fill = win_control_active(is_light);
    v.widgets.active.weak_bg_fill = win_control_active(is_light);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, stroke);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, text);

    v.widgets.open.bg_fill = win_control_hover(is_light);
    v.widgets.open.weak_bg_fill = win_control_hover(is_light);
    v.widgets.open.bg_stroke = egui::Stroke::new(1.0, line_strong(is_light));
    v.widgets.open.fg_stroke = egui::Stroke::new(1.0, text);

    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = radius;
        w.expansion = 0.0;
    }

    // egui draws a vertical rule down the left of anything indented; this design has no such line.
    // It lives in the visuals, so it has to be set here — anywhere else the next theme change wipes
    // it.
    v.indent_has_left_vline = false;

    v.panel_fill = page_fill(is_light);
    v.window_fill = win_card(is_light);
    v.window_stroke = egui::Stroke::new(1.0, stroke);
    v.window_corner_radius = egui::CornerRadius::same(crate::ui::controls::RADIUS_DIALOG);
    v.menu_corner_radius = egui::CornerRadius::same(crate::ui::controls::RADIUS_DIALOG);

    // Shadows belong to what floats — a menu, a dialog, a tooltip — and to nothing else. Fluent's
    // flyout shadow is soft and low; a contrast theme gets none, since it is not a colour it chose.
    let shadow = |offset: i8, blur: u8| egui::Shadow {
        offset: [0, offset],
        blur,
        spread: 0,
        color: egui::Color32::from_black_alpha(if is_light { 36 } else { 100 }),
    };
    let (popup, window) = if contrast().is_some() {
        (egui::Shadow::NONE, egui::Shadow::NONE)
    } else {
        (shadow(4, 16), shadow(12, 32))
    };
    v.popup_shadow = popup;
    v.window_shadow = window;

    v.extreme_bg_color = win_control(is_light);
    v.text_edit_bg_color = Some(win_control(is_light));
    v.faint_bg_color = win_card(is_light);
    v.override_text_color = Some(text);
    v.weak_text_color = Some(text_2);

    match contrast() {
        Some(c) => {
            v.selection.bg_fill = rgb(c.highlight);
            v.selection.stroke = egui::Stroke::new(1.0, rgb(c.highlight_text));
        }
        None => {
            v.selection.bg_fill = accent.gamma_multiply(if is_light { 0.28 } else { 0.38 });
            v.selection.stroke = egui::Stroke::new(1.0, accent);
        }
    }
    v.hyperlink_color = accent;

    v
}

/// The border round something you can type in or press — firmer than a divider, because it marks
/// the edge of a *target* rather than a division between two things already separate.
pub fn line_strong(is_light: bool) -> egui::Color32 {
    token(is_light, 0x454545, 0xD4D4D4, 0x5B4878, |c| c.button_text)
}

/// Previews, captions, key names: the quietest text there is, and still legible on the window.
pub fn text_tertiary(is_light: bool) -> egui::Color32 {
    token(is_light, 0x9E9E9E, 0x707070, 0x3E3358, |c| c.text)
}

/// The outline that sets the hidden theme's option apart in Ajustes, in Khipu's violet: the
/// palette's pale violet where the card is dark, a deeper one where it is light, and its border
/// violet on the theme's own card. Each is 3:1 or more against the card it sits on.
pub fn khipu_outline(is_light: bool) -> egui::Color32 {
    token(is_light, 0xA99BE7, 0x8A78D6, 0x5B4878, |c| c.hotlight)
}

/// Text on something that cannot be used right now.
pub fn disabled_text(is_light: bool) -> egui::Color32 {
    token(is_light, 0x787878, 0xA0A0A0, 0x7A6CA8, |c| c.gray)
}

/// Applies a theme to *everything*, including the window's own title bar.
///
/// The title bar is drawn by Windows, not by us, so it follows the system setting unless the window
/// is explicitly told otherwise — which is how a dark window could end up wearing a light title bar
/// after the theme was pinned or switched. Handing winit the same theme we just gave egui keeps the
/// two halves of the window in step (it forwards this to DWM's immersive-dark-mode attribute).
pub fn apply_theme(
    ctx: &egui::Context,
    window: Option<&winit::window::Window>,
    hwnd: Option<windows::Win32::Foundation::HWND>,
    is_light: bool,
) {
    refresh_contrast();

    // egui does not keep *a* palette — it keeps two, one for light and one for dark, and swaps
    // between them by itself whenever the host reports that the system theme changed. Writing only
    // the currently active one therefore left the other as egui's stock palette, so a Windows theme
    // switch quietly replaced every Fluent colour with egui's defaults, and re-showing the window
    // from the tray brought that stale palette back with it.
    //
    // Mica first, since the page's colour in the visuals depends on it. The hidden theme and
    // «Ultra oscuro» are colours of their own, and a contrast theme's window colour is the one
    // everything is drawn against: those keep a solid page.
    let lit = contrast_is_light().unwrap_or(is_light);
    let own_colours = (khipu_palette() && lit) || (ultra_dark_palette() && !lit) || contrast().is_some();
    MICA.store(
        window.is_some_and(|_| MICA_READY.load(std::sync::atomic::Ordering::Relaxed)) && !own_colours,
        std::sync::atomic::Ordering::Relaxed,
    );

    // Both are written on every apply, so whichever one egui reaches for is ours.
    ctx.set_visuals_of(egui::Theme::Light, tuned_visuals(true));
    ctx.set_visuals_of(egui::Theme::Dark, tuned_visuals(false));

    // And the choice between them is made here, not by egui: someone who pinned "Tema claro" has
    // to stay on light even while Windows is dark, which egui's own following would override.
    // A contrast theme decides by itself: its window colour is what everything is drawn against.
    let is_light = contrast_is_light().unwrap_or(is_light);
    ctx.set_theme(if is_light {
        egui::ThemePreference::Light
    } else {
        egui::ThemePreference::Dark
    });

    if let Some(window) = window {
        window.set_theme(Some(if is_light {
            winit::window::Theme::Light
        } else {
            winit::window::Theme::Dark
        }));
        // The hidden theme dresses the title bar too, in the window's own violet and ink; every
        // other theme hands it back to Windows, Mica and all. Decided on every apply, so leaving
        // the theme — or a contrast theme taking over — undoes it on the same frame.
        // «Ultra oscuro» does the same in black, or the one grey strip left would be the title bar.
        let violet = khipu_palette() && is_light && contrast().is_none();
        let black = ultra_dark_palette() && !is_light && contrast().is_none();
        if let Some(hwnd) = hwnd {
            let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
            set_title_bar_colours(hwnd, (violet || black).then(|| (rgb(win_background(is_light)), rgb(win_text(is_light)))));
        }
    }
}

/// Blends two colours, `t` of the way from `a` to `b`.
pub fn mix(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    egui::Color32::from_rgb(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
    )
}

/// Black or white, whichever is readable on `background`.
///
/// The accent is the user's, not ours — it can be pale yellow or near-black, and a primary button
/// with hard-coded white text becomes unreadable the moment somebody picks the wrong one. Uses the
/// standard luminance weights rather than a plain average, because the eye is far more sensitive to
/// green than to blue.
pub fn readable_on(background: egui::Color32) -> egui::Color32 {
    let luminance = 0.2126 * background.r() as f32
        + 0.7152 * background.g() as f32
        + 0.0722 * background.b() as f32;
    if luminance > 140.0 {
        egui::Color32::from_rgb(0x10, 0x10, 0x14)
    } else {
        egui::Color32::WHITE
    }
}

/// What every tint is mixed *from*: the window, which is what the list sits on.
pub fn tint_base(is_light: bool) -> egui::Color32 {
    win_background(is_light)
}

/// `colour`, `amount` of the way over the page: mixed into the window's own grey, or, over Mica,
/// laid on it as a wash, so the wallpaper the backdrop carries goes on showing under a lit row.
/// Over a plain window the two are the same colour.
pub fn wash(is_light: bool, colour: egui::Color32, amount: f32) -> egui::Color32 {
    if mica() {
        colour.gamma_multiply(amount.clamp(0.0, 1.0))
    } else {
        mix(tint_base(is_light), colour, amount)
    }
}

/// A grey drawn on the page, as the same grey seen through: white over a dark page, black over a
/// light one, just strong enough to land where the opaque grey did. Only over Mica; a plain window
/// keeps the grey.
fn on_page(is_light: bool, grey: egui::Color32) -> egui::Color32 {
    if !mica() {
        return grey;
    }
    let page = win_background(is_light).r() as f32;
    let g = grey.r() as f32;
    if is_light {
        egui::Color32::from_black_alpha(((page - g) / page * 255.0).round().clamp(0.0, 255.0) as u8)
    } else {
        egui::Color32::from_white_alpha(((g - page) / (255.0 - page) * 255.0).round().clamp(0.0, 255.0) as u8)
    }
}

/// The fill under a chosen row: Fluent's subtle fill, neutral rather than accented. The accent is
/// carried by the short bar beside it instead, so a trigger written in that same accent keeps its
/// contrast on the row.
pub fn selection_tint(is_light: bool) -> egui::Color32 {
    on_page(is_light, token(is_light, 0x2D2D2D, 0xEAEAEA, 0xC2B6F0, |c| c.window))
}

/// The wash under the row the pointer is over. Weaker than the selection, so "where my mouse is"
/// never competes with "what I have chosen".
pub fn hover_tint(is_light: bool) -> egui::Color32 {
    on_page(is_light, token(is_light, 0x292929, 0xEDEDED, 0xB6A9EC, |c| c.window))
}

/// The chosen row while the pointer is over it too.
pub fn selection_hover_tint(is_light: bool) -> egui::Color32 {
    on_page(is_light, token(is_light, 0x323232, 0xE4E4E4, 0xCABFF3, |c| c.window))
}

/// Fluent's critical colour: for errors and for what cannot be undone.
pub fn danger(is_light: bool) -> egui::Color32 {
    token(is_light, 0xFF99A4, 0xC42B1C, 0x700B1B, |c| c.text)
}

/// Fluent's caution colour — louder than a hint, quieter than an error, because nothing is wrong
/// yet. Used for "Pausado".
pub fn caution(is_light: bool) -> egui::Color32 {
    token(is_light, 0xFCE100, 0x9D5D00, 0x533100, |c| c.text)
}

/// Fluent's success colour. It means "running", and nothing else: the dot beside «Activo».
pub fn success(is_light: bool) -> egui::Color32 {
    token(is_light, 0x6CCB5F, 0x0F7B0F, 0x08430A, |c| c.text)
}

/// The InfoBar's fill when it only has news: Fluent's secondary card, a step off the page.
pub(super) fn infobar_info(is_light: bool) -> egui::Color32 {
    token(is_light, 0x2D2D2D, 0xF6F6F6, 0xDDD2F7, |c| c.window)
}

/// The InfoBar's fill when something failed: Fluent's critical background, a tint and not a
/// siren, so the words on it read as plainly as anywhere else.
pub(super) fn infobar_error(is_light: bool) -> egui::Color32 {
    token(is_light, 0x442726, 0xFDE7E9, 0xF0D4E4, |c| c.window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_remains_legible_even_over_a_black_or_white_backdrop() {
        let light = egui::Color32::from_gray(243);
        let dark = egui::Color32::from_gray(32);
        let over_black = page_surface(light, true);
        let over_white = page_surface(dark, true);
        assert!(over_black.r() >= 215);
        assert!(over_white.r() + (255 - over_white.a()) <= 60);
        assert_eq!(page_surface(light, false), light);
        assert_eq!(page_surface(dark, false), dark);
    }

    /// WCAG's contrast ratio between two colours.
    fn contrast_ratio(a: egui::Color32, b: egui::Color32) -> f32 {
        let lum = |c: egui::Color32| {
            let ch = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Every pair of the hidden theme that somebody has to read, held to the floors of Khipu's own
    /// palette (`planes/tema-oculto-paleta.png`) — 6.68 for text on the window, 5.01 for the
    /// quieter text, 14.96 for the primary button, 5.5 for a field's border — and to WCAG's 4.5 for every
    /// other piece of text, 3 for an outline. A colour nudged later cannot quietly go under.
    ///
    /// The palette is read through the real tokens, with the theme's flag up for the length of the
    /// test only. No other test reads a colour.
    #[test]
    fn khipu_palette_reads() {
        set_khipu_palette(true);
        let window = win_background(true);
        let card = win_card(true);
        let control = win_control(true);
        let text = win_text(true);
        let accent = read_system_accent(true);
        let pairs = [
            ("text / window", text, window, 6.68),
            ("text / card", text, card, 6.68),
            ("secondary / window", secondary_text(true), window, 5.01),
            ("secondary / card", secondary_text(true), card, 5.01),
            ("tertiary / window", text_tertiary(true), window, 4.5),
            ("tertiary / selection", text_tertiary(true), selection_tint(true), 4.5),
            ("secondary / hover", secondary_text(true), hover_tint(true), 4.5),
            ("secondary / chosen + hover", secondary_text(true), selection_hover_tint(true), 4.5),
            ("text / field", text, control, 6.68),
            ("button ink / button", readable_on(accent), accent, 14.96),
            ("field border / field", line_strong(true), control, 5.5),
            ("field border / card", line_strong(true), card, 5.5),
            ("danger / window", danger(true), window, 4.5),
            ("danger / error bar", danger(true), infobar_error(true), 4.5),
            ("caution / window", caution(true), window, 4.5),
            ("success / window", success(true), window, 4.5),
            ("outline / card", khipu_outline(true), card, 3.0),
        ];
        set_khipu_palette(false);
        let outlines = [
            ("light outline / card", khipu_outline_off(true), 0xFBFBFB, 3.0),
            ("dark outline / card", khipu_outline_off(false), 0x2B2B2B, 3.0),
        ];
        for (name, fg, bg, floor) in pairs {
            let ratio = contrast_ratio(fg, bg);
            assert!(ratio >= floor, "{name}: {ratio:.2} < {floor}");
        }
        for (name, fg, bg, floor) in outlines {
            let ratio = contrast_ratio(fg, hex(bg));
            assert!(ratio >= floor, "{name}: {ratio:.2} < {floor}");
        }
    }

    /// The outline as the other two themes draw it, read once the flag is down again.
    fn khipu_outline_off(is_light: bool) -> egui::Color32 {
        token(is_light, 0xA99BE7, 0x8A78D6, 0x5B4878, |c| c.hotlight)
    }
}
