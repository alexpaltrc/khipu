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

/// Paints them. `text` is all there was to lay out, and `lift` how much higher than the middle of its
/// line it stands.
pub(crate) fn paint(layout: &TextLayout, text: &str, pills: &[Range<usize>], lift: Pixels, window: &mut Window, cx: &App) {
    let (bounds, height, shown) = (layout.bounds(), layout.line_height(), layout.text());
    let (mut y, mut before) = (bounds.top() + lift, 0);
    for line in layout.line_layouts() {
        let shaped = &line.unwrapped_layout;
        let breaks = line.wrap_boundaries.iter().map(|at| &shaped.runs[at.run_ix].glyphs[at.glyph_ix]);
        let mut rows = vec![(0, px(0.0))];
        rows.extend(breaks.map(|glyph| (glyph.index, glyph.position.x)));
        rows.push((shaped.len, shaped.width));
        for row in rows.windows(2) {
            let ((from, left), (to, right)) = (row[0], row[1]);
            for pill in pills {
                let (start, end) = (pill.start.max(before + from) - before, pill.end.min(before + to).saturating_sub(before));
                if start >= end {
                    continue;
                }
                let cut = end == shaped.len && shown.get(pill.clone()) != text.get(pill.clone());
                let end = if end == to { right } else { shaped.x_for_index(end) } + if cut { height * CUT } else { px(0.0) };
                let start = shaped.x_for_index(start);
                let chip = Bounds::new(point(bounds.left() + start - left, y + CHIP_GAP), size(end - start, height - CHIP_GAP * 2.0));
                paint_chip(window.pixel_snap_bounds(chip), 0.0, 1.0, false, window, cx);
            }
            y += height;
        }
        before += shaped.len + 1;
    }
}
