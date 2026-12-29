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

//! What Windows itself is currently wearing: light or dark, the accent colour, whether contrast is
//! on, and whether things on screen may move.
//!
//! A few registry reads and a preference. `ThemeMode` is the user's choice — follow the system, or
//! pin one appearance. Only System needs the Windows light/dark preference.
//!
//! Every read falls back rather than failing: a missing `AppsUseLightTheme` means light, which is
//! Windows' own default on a fresh install, and a missing accent palette means Windows' default
//! blue. An app that refuses to draw because a registry value is absent would be a worse answer
//! than one drawn in the wrong appearance.
//!
//! The ordinary colours are not here: `app/palette.rs` and `icons.rs` hold their own palettes. This module
//! only answers *which* accent the user chose. Windows' contrast colours are returned verbatim
//! because those are the user's accessibility choices.

use khipu_kit::Accent;
use serde::{Deserialize, Serialize};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

/// Whether the interface follows Windows or is pinned to one appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
    /// «Ultra oscuro»: the dark theme on pure black, for OLED screens, where a black pixel is a pixel
    /// switched off. A dark theme with its surfaces taken down to black.
    ///
    /// Never written to disk under this name: see [`crate::settings::Settings::ultra_dark`].
    UltraDark,
    /// «I got chiiills»: the hidden theme, Khipu's own violet. Found in Consejos (↑ ↑ ↓ ↓ ← → ← →)
    /// and only offered once found. A light theme with colours of its own: its window is a pale violet.
    ///
    /// Never written to disk under this name: see [`crate::settings::Settings::khipu_theme`].
    Khipu,
}

impl ThemeMode {
    /// The four anyone is offered. The hidden one is added by Ajustes once it has been found.
    pub const ALL: [ThemeMode; 4] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark, ThemeMode::UltraDark];

    /// The theme one click moves on to: sistema, claro, oscuro, ultra oscuro and, once `found` in
    /// Consejos, «I got chiiills», then round again.
    pub fn next(self, found: bool) -> ThemeMode {
        let mut modes = Self::ALL.to_vec();
        if found {
            modes.push(ThemeMode::Khipu);
        }
        let at = modes.iter().position(|m| *m == self).unwrap_or(0);
        modes[(at + 1) % modes.len()]
    }

    /// Resolves to the appearance that should actually be drawn right now.
    pub fn is_light(self) -> bool {
        self.resolve(is_light_theme)
    }

    fn resolve(self, system: impl FnOnce() -> bool) -> bool {
        match self {
            ThemeMode::System => system(),
            ThemeMode::Light | ThemeMode::Khipu => true,
            ThemeMode::Dark | ThemeMode::UltraDark => false,
        }
    }
}

/// Reads whether Windows 11 is currently set to a light theme for apps. Defaults to light if the
/// registry value is missing (matches Windows' own default on a fresh install).
pub fn is_light_theme() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|v| v != 0)
        .unwrap_or(true)
}

/// Windows' default blue, in the shades Fluent takes from it on light and on dark: what there is when
/// the real palette cannot be read, or the accent chosen has no colour to speak of.
const BLUE_ON_LIGHT: Accent = Accent { fill: [0x00, 0x67, 0xC0], text: [0x00, 0x3E, 0x92] };
const BLUE_ON_DARK: Accent = Accent { fill: [0x4C, 0xC2, 0xFF], text: [0x99, 0xEB, 0xFF] };

/// The user's own accent colour, in the shades Fluent specifies for the given theme.
///
/// Picking the same shades is what makes the app read as part of the system rather than as something
/// with its own idea of blue.
pub fn system_accent(is_light: bool) -> Accent {
    accent_from(&read_accent_palette().unwrap_or_default(), is_light)
}

/// Windows keeps the chosen accent in `AccentPalette`, four bytes a shade and lightest first: Light3,
/// Light2, Light1, the colour itself, Dark1, Dark2 and Dark3. Fluent fills with *Light2* and writes with
/// *Light3* on dark, and fills with *Dark1* and writes with *Dark2* on light.
fn accent_from(palette: &[u8], is_light: bool) -> Accent {
    let shade = |index: usize| palette.get(index * 4..index * 4 + 3).and_then(|c| <[u8; 3]>::try_from(c).ok());
    let coloured = shade(3).is_some_and(|[r, g, b]| {
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        // Below this a grey has a tint, and nothing in the accent would stand out from the rest.
        f32::from(most - least) >= 0.35 * f32::from(most.max(1))
    });
    let (fill, text) = if is_light { (4, 5) } else { (1, 0) };
    match (shade(fill), shade(text)) {
        (Some(fill), Some(text)) if coloured => Accent { fill, text },
        _ if is_light => BLUE_ON_LIGHT,
        _ => BLUE_ON_DARK,
    }
}

fn read_accent_palette() -> Option<Vec<u8>> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent")
        .ok()?;
    let value: winreg::RegValue = key.get_raw_value("AccentPalette").ok()?;
    Some(value.bytes.into_owned())
}

/// The notification area follows Windows mode, even when app mode is pinned to the opposite theme.
pub fn is_light_taskbar() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
        .and_then(|key| key.get_value::<u32, _>("SystemUsesLightTheme"))
        .map(|v| v != 0)
        .unwrap_or(false)
}

/// Whether Windows' «Efectos de animación» switch is on. Off means nothing travels, slides or
/// fades: everything appears and goes at once, as Windows' own menus and switches then do.
/// Unreadable counts as on, Windows' own default.
pub fn animations() -> bool {
    use windows::core::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut on = BOOL(1);
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut on as *mut BOOL as *mut std::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || on.as_bool()
}

/// Whether this Windows can draw Mica behind a window that asks for it: 11 from its 22H2 on.
pub fn mica() -> bool {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion")
        .and_then(|key| key.get_value::<String, _>("CurrentBuild"))
        .is_ok_and(|build| build.parse::<u32>().is_ok_and(|build| build >= 22621))
}

/// Native contrast themes override branded icon colours. Return background/foreground in RGB.
pub fn contrast_colors() -> Option<([u8; 3], [u8; 3])> {
    use windows::Win32::UI::Accessibility::{HIGHCONTRASTW, HCF_HIGHCONTRASTON};
    use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};
    use windows::Win32::Graphics::Gdi::{GetSysColor, COLOR_WINDOW, COLOR_WINDOWTEXT};
    let mut contrast = HIGHCONTRASTW { cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let enabled = unsafe {
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, contrast.cbSize, Some(&mut contrast as *mut _ as *mut std::ffi::c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    }.is_ok() && (contrast.dwFlags.0 & HCF_HIGHCONTRASTON.0) != 0;
    if !enabled { return None; }
    let rgb = |c: u32| [c as u8, (c >> 8) as u8, (c >> 16) as u8];
    Some(unsafe { (rgb(GetSysColor(COLOR_WINDOW)), rgb(GetSysColor(COLOR_WINDOWTEXT))) })
}

/// The colours of the contrast theme the user picked, when one is on — each one a role Windows
/// names, so the app can hand every role to the colour the user chose for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ContrastPalette {
    /// Behind text.
    pub window: [u8; 3],
    /// Text.
    pub text: [u8; 3],
    /// A chosen item, and the text on it.
    pub highlight: [u8; 3],
    pub highlight_text: [u8; 3],
    /// Links — here, anything written in the accent.
    pub hotlight: [u8; 3],
    /// Disabled text.
    pub gray: [u8; 3],
    /// A button's face and its words.
    pub button_face: [u8; 3],
    pub button_text: [u8; 3],
}

/// The whole contrast palette, or `None` when no contrast theme is on.
pub fn contrast_palette() -> Option<ContrastPalette> {
    use windows::Win32::Graphics::Gdi::{
        GetSysColor, COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT,
        COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, SYS_COLOR_INDEX,
    };
    contrast_colors()?;
    let rgb = |index: SYS_COLOR_INDEX| {
        let c = unsafe { GetSysColor(index) };
        [c as u8, (c >> 8) as u8, (c >> 16) as u8]
    };
    Some(ContrastPalette {
        window: rgb(COLOR_WINDOW),
        text: rgb(COLOR_WINDOWTEXT),
        highlight: rgb(COLOR_HIGHLIGHT),
        highlight_text: rgb(COLOR_HIGHLIGHTTEXT),
        hotlight: rgb(COLOR_HOTLIGHT),
        gray: rgb(COLOR_GRAYTEXT),
        button_face: rgb(COLOR_BTNFACE),
        button_text: rgb(COLOR_BTNTEXT),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_system_follows_windows_and_pinned_modes_survive_contrast_changes() {
        for light in [false, true, false] {
            assert_eq!(ThemeMode::System.resolve(|| light), light);
            for mode in [ThemeMode::Light, ThemeMode::Khipu, ThemeMode::Dark, ThemeMode::UltraDark] {
                let pinned = matches!(mode, ThemeMode::Light | ThemeMode::Khipu);
                for contrast in [None, Some(!pinned), None] {
                    let active = contrast.unwrap_or_else(|| mode.resolve(|| unreachable!()));
                    assert_eq!(active, contrast.unwrap_or(pinned));
                }
            }
        }
    }

    #[test]
    fn the_accent_comes_in_a_shade_to_fill_and_one_to_write() {
        let shades = |colors: [u32; 7]| colors.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8, 0]).collect::<Vec<u8>>();
        let violet = shades([0xE8E3F8, 0xC5C1EC, 0x9F9CDE, 0x6B69D6, 0x6D6BCD, 0x36349B, 0x1A1956]);
        assert_eq!(accent_from(&violet, true), Accent { fill: [0x6D, 0x6B, 0xCD], text: [0x36, 0x34, 0x9B] });
        assert_eq!(accent_from(&violet, false), Accent { fill: [0xC5, 0xC1, 0xEC], text: [0xE8, 0xE3, 0xF8] });
        // A grey, with the faint tint Windows' own greys have, and a palette that is not whole.
        let grey = shades([0xD0D4D8, 0xB0B5BA, 0x8D9399, 0x69797E, 0x565F66, 0x3C4349, 0x22272B]);
        for palette in [&grey[..], &violet[..9], &[]] {
            assert_eq!((accent_from(palette, true), accent_from(palette, false)), (BLUE_ON_LIGHT, BLUE_ON_DARK));
        }
    }

    /// One click at a time, the button visits every theme once and comes back to the first; the
    /// hidden one only once it has been found.
    #[test]
    fn the_theme_button_walks_every_theme_and_back() {
        for found in [false, true] {
            let mut mode = ThemeMode::System;
            let mut seen = Vec::new();
            loop {
                seen.push(mode);
                mode = mode.next(found);
                if mode == ThemeMode::System {
                    break;
                }
            }
            assert_eq!(seen.len(), if found { 5 } else { 4 });
            assert_eq!(seen.contains(&ThemeMode::Khipu), found);
        }
        // Wearing the hidden theme after it was forgotten still leads somewhere.
        assert_eq!(ThemeMode::Khipu.next(false), ThemeMode::Light);
    }
}
