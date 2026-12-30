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

//! The icons Khipu uses, by what they mean. Codepoints of Segoe Fluent Icons; Segoe MDL2 Assets, on
//! Windows 10, has the same ones except three, which `older` stands in for.

pub const ADD: &str = "\u{E710}";
pub const MORE: &str = "\u{E712}";
pub const SEARCH: &str = "\u{E721}";
pub const PLAY: &str = "\u{E768}";
pub const PAUSE: &str = "\u{E769}";
pub const CLOSE: &str = "\u{E711}";
pub const DELETE: &str = "\u{E74D}";
pub const EDIT: &str = "\u{E70F}";
pub const FOLDER: &str = "\u{E8B7}";
pub const MOVE_TO_FOLDER: &str = "\u{E8DE}";
pub const CUT: &str = "\u{E8C6}";
pub const COPY: &str = "\u{E8C8}";
pub const PASTE: &str = "\u{E77F}";
pub const BACK: &str = "\u{E72B}";
pub const SETTINGS: &str = "\u{E713}";
pub const HELP: &str = "\u{E897}";
pub const CHEVRON_DOWN: &str = "\u{E70D}";
pub const CHEVRON_RIGHT: &str = "\u{E76C}";
pub const CHECK: &str = "\u{E73E}";
pub const MULTI_SELECT: &str = "\u{E762}";
pub const SELECT_ALL: &str = "\u{E8B3}";
pub const CLEAR_SELECTION: &str = "\u{E8E6}";
pub const POWER: &str = "\u{E7E8}";
pub const RENAME: &str = "\u{E8AC}";
pub const TEXT: &str = "\u{E8E4}";
pub const TAG: &str = "\u{E8EC}";
pub const INFO: &str = "\u{E946}";
pub const ERROR: &str = "\u{EA39}";
pub const UNDO: &str = "\u{E7A7}";
pub const REDO: &str = "\u{E7A6}";
pub const WIFI: &str = "\u{E701}";
pub const VOLUME: &str = "\u{E767}";
pub const STAR: &str = "\u{E734}";
pub const STAR_FILLED: &str = "\u{E735}";
pub const VIEW: &str = "\u{E890}";
pub const VIEW_COMFORTABLE: &str = "\u{E8FD}";
pub const VIEW_COMPACT: &str = "\u{E15C}";
pub const VIEW_GRID: &str = "\u{E8A9}";
pub const NEWS: &str = "\u{E789}";
pub const CALENDAR: &str = "\u{E787}";
pub const CLOCK: &str = "\u{E121}";
pub const SUN: &str = "\u{E706}";
pub const MOON: &str = "\u{E708}";
pub const MOON_FILLED: &str = "\u{F1DB}";
pub const THEME_SYSTEM: &str = "\u{E793}";
pub const SPARKLE: &str = "\u{F4A5}";
pub const LANGUAGE: &str = "\u{F2B7}";
pub const LOCK: &str = "\u{E72E}";
pub const REFRESH: &str = "\u{E72C}";

// The buttons of the title bar.
pub(crate) const MINIMIZE: &str = "\u{E921}";
pub(crate) const MAXIMIZE: &str = "\u{E922}";
pub(crate) const RESTORE: &str = "\u{E923}";
pub(crate) const CLOSE_WINDOW: &str = "\u{E8BB}";

/// The nearest one Windows 10 can draw.
pub(crate) fn older(glyph: &'static str) -> &'static str {
    match glyph {
        MOON_FILLED => MOON,
        SPARKLE => STAR,
        LANGUAGE => "\u{E774}",
        other => other,
    }
}
