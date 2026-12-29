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

//! An icon in a square that never changes size, so whatever is beside it never moves.
//!
//! Most come from Segoe Fluent Icons ([`crate::glyph`]), each drawn in the middle of its em. The
//! ones that turn or change shape are SVG, the only thing GPUI can rotate.

use std::f32::consts::TAU;

use gpui::{App, FontWeight, IntoElement, Pixels, RenderOnce, Transformation, Window, div, prelude::*, px, radians, svg};

use crate::glyph;
use crate::label::{Ink, icon_family, lacks_fluent_icons};
use crate::metrics::grown;

/// Decorative: what an icon says is said by the name of the control that holds it.
#[derive(IntoElement)]
pub struct Icon {
    drawing: Drawing,
    size: Pixels,
    /// How large it is drawn, as a share of its square.
    drawn: f32,
    fixed: bool,
    ink: Option<Ink>,
    turns: f32,
}

enum Drawing {
    Glyph(&'static str),
    Svg(&'static [u8]),
}

impl Icon {
    pub fn new(glyph: &'static str) -> Self {
        Self::of(Drawing::Glyph(glyph))
    }

    /// A drawing in one colour, the ink's; its own colours are not used.
    pub fn svg(source: &'static [u8]) -> Self {
        Self::of(Drawing::Svg(source))
    }

    fn of(drawing: Drawing) -> Self {
        Self { drawing, size: px(16.0), drawn: 1.0, fixed: false, ink: None, turns: 0.0 }
    }

    /// 16 unless told otherwise, the size the font's icons are drawn for. Larger with larger letters.
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// As large as that whatever the letters are, for the icon of something that does not grow.
    pub fn fixed(mut self) -> Self {
        self.fixed = true;
        self
    }

    /// Draws it larger or smaller without changing the room it takes.
    pub fn drawn(mut self, share: f32) -> Self {
        self.drawn = share;
        self
    }

    /// The ink of whatever holds it, unless told otherwise.
    pub fn ink(mut self, ink: Ink) -> Self {
        self.ink = Some(ink);
        self
    }

    /// In the ink of whatever holds it after all.
    pub(crate) fn plain(mut self) -> Self {
        self.ink = None;
        self
    }

    /// Turns an SVG by this many turns, clockwise.
    pub fn turned(mut self, turns: f32) -> Self {
        self.turns = turns;
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = if self.fixed { self.size } else { grown(self.size, cx) };
        let square = div().flex_none().size(size).flex().items_center().justify_center();
        let square = square.when_some(self.ink, |el, ink| el.text_color(ink.color(cx)));
        let drawn = size * self.drawn;
        match self.drawing {
            Drawing::Glyph(name) => square
                .font_family(icon_family(cx))
                .font_weight(FontWeight::NORMAL)
                .text_size(drawn)
                .line_height(size)
                .child(if lacks_fluent_icons(cx) { glyph::older(name) } else { name }),
            Drawing::Svg(source) => {
                let ink = self.ink.map_or_else(|| window.text_style().color, |ink| ink.color(cx));
                let turned = Transformation::rotate(radians(self.turns * TAU));
                square.child(svg().data(source).size(drawn).flex_none().text_color(ink).with_transformation(turned))
            }
        }
    }
}
