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

//! The chips behind parts of a [`Label`](crate::Label): questions and dates, as a text field shows
//! them. The field shapes each pill by itself; here the text stays one, so it wraps and ends in «…»
//! as any other, and a chip that a line break splits is drawn as two.

use std::ops::Range;

use gpui::{App, Bounds, Pixels, TextLayout, Window, point, px, size};

use crate::field::{CHIP_GAP, paint_chip};

/// The marks that hold a pill in the text, `[[` and `]]`: not seen, they keep the room at its ends.
pub(crate) const END: usize = 2;
/// The room at the end of a pill whose own end did not fit, as a share of the height of its line.
const CUT: f32 = 0.4;

/// What is seen of a pill.
pub(crate) fn inside(pill: &Range<usize>) -> Range<usize> {
    pill.start + END..pill.end - END
}

/// The text as it is read, without the ends of its pills.
pub(crate) fn read(text: &str, pills: &[Range<usize>]) -> String {
    let mut out = String::new();
    let mut done = 0;
    for pill in pills {
        out.push_str(&text[done..pill.start]);
        out.push_str(&text[inside(pill)]);
        done = pill.end;
    }
    out + &text[done..]
}

/// Where a part of a text is, row by row, in the window: what it takes of each, as high as the row.
/// `layout` is that of a `StyledText` that has been laid out and placed.
pub fn stretches(layout: &TextLayout, part: &Range<usize>) -> Vec<Bounds<Pixels>> {
    let (bounds, height) = (layout.bounds(), layout.line_height());
    let (mut y, mut before) = (bounds.top(), 0);
    let mut found = Vec::new();
    for line in layout.line_layouts() {
        let shaped = &line.unwrapped_layout;
        let breaks = line.wrap_boundaries.iter().map(|at| &shaped.runs[at.run_ix].glyphs[at.glyph_ix]);
        let mut rows = vec![(0, px(0.0))];
        rows.extend(breaks.map(|glyph| (glyph.index, glyph.position.x)));
        rows.push((shaped.len, shaped.width));
        for row in rows.windows(2) {
            let ((from, left), (to, right)) = (row[0], row[1]);
            let (start, end) = (part.start.max(before + from) - before, part.end.min(before + to).saturating_sub(before));
            if start < end {
                let (start, end) = (shaped.x_for_index(start), if end == to { right } else { shaped.x_for_index(end) });
                found.push(Bounds::new(point(bounds.left() + start - left, y), size(end - start, height)));
            }
            y += height;
        }
        before += shaped.len + 1;
    }
    found
}

/// Paints them. `text` is all there was to lay out, and `lift` how much higher than the middle of its
/// line it stands.
pub(crate) fn paint(layout: &TextLayout, text: &str, pills: &[Range<usize>], lift: Pixels, window: &mut Window, cx: &App) {
    let shown = layout.text();
    for pill in pills {
        let mut parts = stretches(layout, pill);
        if let Some(last) = parts.last_mut().filter(|_| shown.get(pill.clone()) != text.get(pill.clone())) {
            last.size.width += layout.line_height() * CUT;
        }
        for mut part in parts {
            part.origin.y += lift;
            paint_pill(part, 0.0, 1.0, window, cx);
        }
    }
}

/// Paints the pill behind the letters of one of its [`stretches`]: how much of it is `lit`, and how much
/// of it is `there`, from 0 to 1.
pub fn paint_pill(at: Bounds<Pixels>, lit: f32, there: f32, window: &mut Window, cx: &App) {
    let chip = Bounds::new(at.origin + point(px(0.0), CHIP_GAP), at.size - size(px(0.0), CHIP_GAP * 2.0));
    paint_chip(window.pixel_snap_bounds(chip), lit, there, window, cx);
}
