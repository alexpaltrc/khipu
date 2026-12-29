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

//! Sizes and distances, in logical pixels, on a grid of four. A number that two places share lives
//! here; one that only a single control uses stays with it.

use gpui::{App, Pixels, px};

use crate::label::Face;
use crate::theme::Theme;

/// Between things that belong together.
pub const TIGHT: Pixels = px(4.0);
/// Between neighbours.
pub const GAP: Pixels = px(8.0);
pub const ROW_GAP: Pixels = px(10.0);
pub const WIDE: Pixels = px(12.0);
/// Between groups.
pub const SECTION_GAP: Pixels = px(16.0);
pub const STACK_GAP: Pixels = px(18.0);

/// The height of a button, a field or a line of a menu.
pub fn control_height(cx: &App) -> Pixels {
    Face::BODY.around(px(32.0), cx)
}
pub const CHECKBOX: Pixels = px(20.0);

pub const RADIUS: Pixels = px(4.0);
/// Sections, dialogs, menus and cards.
pub const RADIUS_LARGE: Pixels = px(8.0);

/// Inside a card.
pub const CARD_X: Pixels = px(14.0);
pub const CARD_Y: Pixels = px(13.0);
pub const SECTION_PAD: Pixels = px(18.0);

/// `length` for whoever asked Windows for larger letters: an icon, or something as wide as the words in
/// it. It never gets smaller.
pub fn grown(length: Pixels, cx: &App) -> Pixels {
    (length * Theme::of(cx).text_scale.max(1.0)).round()
}

/// The page's margin, for a window this wide.
pub fn page_margin(width: Pixels) -> Pixels {
    if width < px(480.0) { px(16.0) } else { px(24.0) }
}
