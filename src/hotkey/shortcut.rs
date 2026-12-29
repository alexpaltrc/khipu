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

//! A shortcut as a value: which ones may be chosen, how it is kept in the settings and how it is
//! named in each language, with what the keyboard layout calls its keys.
//!
//! **Not here:** claiming it from Windows and hearing it pressed ([`super`]).

use crate::i18n::Lang;

/// `RegisterHotKey`'s modifier bits, which are also what [`Shortcut::mods`] holds.
pub(super) const MOD_ALT: u32 = 0x0001;
pub(super) const MOD_CONTROL: u32 = 0x0002;
pub(super) const MOD_SHIFT: u32 = 0x0004;
pub(super) const MOD_WIN: u32 = 0x0008;

const VK_SPACE: u32 = 0x20;
pub(super) const VK_ESCAPE: u32 = 0x1B;

/// The shortcut the app starts with, and the one the reset button goes back to.
pub const DEFAULT: Shortcut = Shortcut { mods: MOD_ALT, input: Input::Key(VK_SPACE) };

/// Tried in order when the shortcut is the default one.
///
/// Alt+Space is popular — PowerToys Run and most launcher apps take it by default. Rather than
/// losing the window to whoever booted first, the second choice adds Shift, which is nearly always
/// free. Whichever one is won gets *named* in the tips screen, so the app never tells anybody to
/// press something that does nothing. A shortcut somebody chose has no second choice: if it is
/// taken, that is what they are told.
pub const CANDIDATES: [Shortcut; 2] =
    [DEFAULT, Shortcut { mods: MOD_ALT | MOD_SHIFT, input: Input::Key(VK_SPACE) }];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Middle,
    X1,
    X2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Input {
    /// A virtual-key code.
    Key(u32),
    Mouse(Button),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shortcut {
    /// `MOD_*` bits.
    pub mods: u32,
    pub input: Input,
}

impl Shortcut {
    /// How `settings.json` keeps it: "Alt+Space", "Ctrl+Mouse4", "F13". Always English, so the
    /// file means the same thing whatever the interface language was when it was written.
    pub fn to_config(self) -> String {
        let mut out = mods_text(self.mods, Lang::En);
        out.push_str(&match self.input {
            Input::Mouse(Button::Middle) => "Mouse3".to_string(),
            Input::Mouse(Button::X1) => "Mouse4".to_string(),
            Input::Mouse(Button::X2) => "Mouse5".to_string(),
            Input::Key(VK_SPACE) => "Space".to_string(),
            Input::Key(vk) if is_letter_or_digit(vk) => char::from(vk as u8).to_string(),
            Input::Key(vk) if is_function_key(vk) => format!("F{}", vk - 0x6F),
            Input::Key(vk) => format!("VK{vk:02X}"),
        });
        out
    }

    /// Reads back what [`to_config`](Self::to_config) wrote. Anything else is `None`, and the app
    /// then starts with the default rather than with something half understood.
    pub fn from_config(text: &str) -> Option<Shortcut> {
        let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let last = parts.pop()?;
        let mut mods = 0;
        for part in parts {
            mods |= match part {
                "Ctrl" => MOD_CONTROL,
                "Shift" => MOD_SHIFT,
                "Alt" => MOD_ALT,
                "Win" => MOD_WIN,
                _ => return None,
            };
        }
        let input = match last {
            "Mouse3" => Input::Mouse(Button::Middle),
            "Mouse4" => Input::Mouse(Button::X1),
            "Mouse5" => Input::Mouse(Button::X2),
            "Space" => Input::Key(VK_SPACE),
            _ if last.len() == 1 && is_letter_or_digit(u32::from(last.as_bytes()[0])) => {
                Input::Key(u32::from(last.as_bytes()[0]))
            }
            _ if last.starts_with('F') => {
                let n: u32 = last[1..].parse().ok()?;
                (1..=24).contains(&n).then_some(Input::Key(0x6F + n))?
            }
            _ if last.starts_with("VK") => {
                Input::Key(u32::from_str_radix(&last[2..], 16).ok().filter(|vk| *vk < 0x100)?)
            }
            _ => return None,
        };
        let shortcut = Shortcut { mods, input };
        shortcut.is_usable().then_some(shortcut)
    }

    /// Written the way Windows writes it in menus: "Alt+Espacio", "Ctrl+Ratón 4".
    pub fn label(self, lang: Lang) -> String {
        let mut out = mods_text(self.mods, lang);
        out.push_str(&input_name(self.input, lang));
        out
    }

    /// Whether this is something a person can be given as a shortcut without it taking away a key
    /// they type with.
    ///
    /// A key that writes something — a letter, a digit, Space, punctuation — needs Ctrl, Alt or
    /// Win with it: on its own, or with only Shift, it would stop typing that character anywhere
    /// in Windows. Keys that write nothing (F1 to F24, the media and browser keys, Pause) and the
    /// extra mouse buttons can stand alone. Modifiers, Esc, Enter, Tab and Backspace never can be
    /// the key.
    pub fn is_usable(self) -> bool {
        match self.input {
            Input::Mouse(_) => true,
            Input::Key(vk) => {
                if is_modifier(vk) || matches!(vk, VK_ESCAPE | 0x0D | 0x09 | 0x08) || vk < 0x08 {
                    false
                } else if writes_nothing(vk) {
                    true
                } else {
                    self.mods & (MOD_CONTROL | MOD_ALT | MOD_WIN) != 0
                }
            }
        }
    }
}

/// "Ctrl+Mayús+…", in the order the rest of the app writes them, with Win first, as Windows does.
pub fn mods_text(mods: u32, lang: Lang) -> String {
    let mut out = String::new();
    if mods & MOD_WIN != 0 {
        out.push_str("Win+");
    }
    if mods & MOD_CONTROL != 0 {
        out.push_str("Ctrl+");
    }
    if mods & MOD_SHIFT != 0 {
        out.push_str(if matches!(lang, Lang::Es) { "Mayús+" } else { "Shift+" });
    }
    if mods & MOD_ALT != 0 {
        out.push_str("Alt+");
    }
    out
}

fn is_letter_or_digit(vk: u32) -> bool {
    (0x30..=0x39).contains(&vk) || (0x41..=0x5A).contains(&vk)
}

fn is_function_key(vk: u32) -> bool {
    (0x70..=0x87).contains(&vk)
}

/// Shift, Ctrl, Alt and Win, left, right or either.
pub(super) fn is_modifier(vk: u32) -> bool {
    matches!(vk, 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C)
}

/// The `MOD_*` bit a modifier key stands for, or 0.
pub(super) fn modifier_bit(vk: u32) -> u32 {
    match vk {
        0x10 | 0xA0 | 0xA1 => MOD_SHIFT,
        0x11 | 0xA2 | 0xA3 => MOD_CONTROL,
        0x12 | 0xA4 | 0xA5 => MOD_ALT,
        0x5B | 0x5C => MOD_WIN,
        _ => 0,
    }
}

/// Keys that type nothing, and so can be a shortcut on their own: F1–F24, Pause, Scroll Lock,
/// Print Screen and the browser, media and launch keys.
fn writes_nothing(vk: u32) -> bool {
    is_function_key(vk) || matches!(vk, 0x13 | 0x91 | 0x2C | 0xA6..=0xB7)
}

fn input_name(input: Input, lang: Lang) -> String {
    let es = matches!(lang, Lang::Es);
    let pick = |en: &str, es_text: &str| if es { es_text } else { en }.to_string();
    match input {
        Input::Mouse(Button::Middle) => pick("Middle click", "Clic central"),
        Input::Mouse(Button::X1) => pick("Mouse 4", "Ratón 4"),
        Input::Mouse(Button::X2) => pick("Mouse 5", "Ratón 5"),
        Input::Key(vk) => match vk {
            VK_SPACE => pick("Space", "Espacio"),
            _ if is_letter_or_digit(vk) => char::from(vk as u8).to_string(),
            _ if is_function_key(vk) => format!("F{}", vk - 0x6F),
            0x13 => pick("Pause", "Pausa"),
            0x91 => pick("Scroll Lock", "Bloq Despl"),
            0x2C => pick("Print Screen", "Impr Pant"),
            0x2D => pick("Insert", "Insert"),
            0x2E => pick("Del", "Supr"),
            0x24 => pick("Home", "Inicio"),
            0x23 => pick("End", "Fin"),
            0x21 => pick("Page Up", "Re Pág"),
            0x22 => pick("Page Down", "Av Pág"),
            0x25 => "←".to_string(),
            0x26 => "↑".to_string(),
            0x27 => "→".to_string(),
            0x28 => "↓".to_string(),
            0x60..=0x69 => format!("Num {}", vk - 0x60),
            0xA6 => pick("Back", "Atrás"),
            0xA7 => pick("Forward", "Adelante"),
            0xA8 => pick("Refresh", "Actualizar"),
            0xA9 => pick("Stop", "Detener"),
            0xAA => pick("Search", "Buscar"),
            0xAB => pick("Favorites", "Favoritos"),
            0xAC => pick("Home page", "Página de inicio"),
            0xAD => pick("Mute", "Silenciar"),
            0xAE => pick("Volume down", "Bajar volumen"),
            0xAF => pick("Volume up", "Subir volumen"),
            0xB0 => pick("Next track", "Pista siguiente"),
            0xB1 => pick("Previous track", "Pista anterior"),
            0xB2 => pick("Stop media", "Detener reproducción"),
            0xB3 => pick("Play/Pause", "Reproducir/Pausar"),
            0xB4 => pick("Mail", "Correo"),
            0xB5 => pick("Media", "Multimedia"),
            0xB6 => pick("App 1", "Aplicación 1"),
            0xB7 => pick("App 2", "Aplicación 2"),
            _ => layout_key_name(vk).unwrap_or_else(|| format!("0x{vk:02X}")),
        },
    }
}

/// What the keyboard layout calls a key: for punctuation, the character on it ("Ñ", "´").
fn layout_key_name(vk: u32) -> Option<String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyNameTextW, MapVirtualKeyW, MAPVK_VK_TO_VSC};
    let scan = unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) };
    if scan == 0 {
        return None;
    }
    let mut buffer = [0u16; 64];
    let len = unsafe { GetKeyNameTextW((scan << 16) as i32, &mut buffer) };
    (len > 0).then(|| String::from_utf16_lossy(&buffer[..len as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips() {
        let all = [
            DEFAULT,
            CANDIDATES[1],
            Shortcut { mods: MOD_CONTROL, input: Input::Mouse(Button::X1) },
            Shortcut { mods: 0, input: Input::Mouse(Button::Middle) },
            Shortcut { mods: 0, input: Input::Key(0x7C) },
            Shortcut { mods: MOD_WIN | MOD_ALT, input: Input::Key(0x4B) },
            Shortcut { mods: MOD_CONTROL | MOD_ALT, input: Input::Key(0xC0) },
        ];
        for shortcut in all {
            assert_eq!(Shortcut::from_config(&shortcut.to_config()), Some(shortcut));
        }
        assert_eq!(DEFAULT.to_config(), "Alt+Space");
        assert_eq!(Shortcut::from_config("Alt+Shift+Space"), Some(CANDIDATES[1]));
        assert_eq!(Shortcut::from_config("F13").map(|s| s.to_config()), Some("F13".to_string()));
    }

    #[test]
    fn nothing_that_takes_away_typing() {
        assert_eq!(Shortcut::from_config("A"), None);
        assert_eq!(Shortcut::from_config("Shift+A"), None);
        assert_eq!(Shortcut::from_config("Space"), None);
        assert_eq!(Shortcut::from_config("Alt+Esc"), None);
        assert_eq!(Shortcut::from_config("Nonsense+A"), None);
        assert_eq!(Shortcut::from_config(""), None);
        assert!(Shortcut::from_config("Mouse4").is_some());
        assert!(Shortcut::from_config("Shift+F24").is_some());
    }

    #[test]
    fn labels_in_each_language() {
        assert_eq!(DEFAULT.label(Lang::Es), "Alt+Espacio");
        assert_eq!(DEFAULT.label(Lang::En), "Alt+Space");
        assert_eq!(CANDIDATES[1].label(Lang::Es), "Mayús+Alt+Espacio");
        let mouse = Shortcut { mods: MOD_CONTROL, input: Input::Mouse(Button::X2) };
        assert_eq!(mouse.label(Lang::Es), "Ctrl+Ratón 5");
    }
}
