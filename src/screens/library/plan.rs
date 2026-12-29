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

//! Where each expansion is in the list, by arithmetic: everything in it is as high as everything else.
//! The list itself is laid out by GPUI; this answers for what is out of sight, for the box dragged
//! over the rows, and for whatever is on its way from one place to another.

use gpui::{App, Bounds, Pixels, Point, Size, point, px, size};
use khipu_kit::Face;
use khipu_kit::metrics::{CARD_Y, GAP, TIGHT, grown};

use super::FOOT;
use crate::settings::Settings;

/// Above and below the words of a row, comfortable and compact.
const PAD: Pixels = px(12.0);
const PAD_COMPACT: Pixels = px(8.0);
/// The narrowest card.
const CARD: Pixels = px(220.0);
/// The lines of text a card always has room for.
pub const CARD_LINES: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Look {
    #[default]
    Comfortable,
    Compact,
    Grid,
}

impl Look {
    pub fn of(settings: &Settings) -> Self {
        match (settings.grid_view, settings.compact_view) {
            (true, _) => Self::Grid,
            (_, true) => Self::Compact,
            _ => Self::Comfortable,
        }
    }

    /// The one after it. From the grid, whatever rows were like before, back to the comfortable ones.
    pub fn next(self) -> Self {
        match self {
            Self::Comfortable => Self::Compact,
            Self::Compact => Self::Grid,
            Self::Grid => Self::Comfortable,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Plan {
    pub look: Look,
    /// None before the first frame.
    pub columns: usize,
    /// One row or one card.
    pub size: Size<Pixels>,
    /// From the top of one line to the top of the next.
    pub pitch: Pixels,
    /// What floats over the foot of the list takes.
    pub foot: Pixels,
}

impl Plan {
    pub fn new(look: Look, width: Pixels, cx: &App) -> Self {
        let line = Face::BODY.line_height(cx);
        let foot = Face::BODY.around(FOOT, cx);
        let row = |height: Pixels| Self { look, columns: 1, size: size(width, height), pitch: height, foot };
        match look {
            Look::Comfortable => row(PAD * 2.0 + line * 2.0 + TIGHT),
            Look::Compact => row(PAD_COMPACT * 2.0 + line),
            Look::Grid => {
                let columns = ((width + GAP) / (grown(CARD, cx) + GAP)).floor().max(1.0);
                let height = CARD_Y * 2.0 + line * (1 + CARD_LINES) as f32 + GAP;
                Self { look, columns: columns as usize, size: size((width - GAP * (columns - 1.0)) / columns, height), pitch: height + GAP, foot }
            }
        }
    }

    /// How many lines `count` of them take.
    pub fn lines(&self, count: usize) -> usize {
        count.div_ceil(self.columns.max(1))
    }

    /// The empty lines after the last, so that it scrolls clear of what floats over the foot, and so
    /// does whatever comes after it, `more` high.
    pub fn spare(&self, more: Pixels) -> usize {
        ((self.foot - px(12.0) + more) / self.pitch).ceil() as usize
    }

    /// Where whatever comes after `count` of them starts.
    pub fn end(&self, count: usize) -> Pixels {
        self.pitch * self.lines(count) as f32
    }

    /// The line that is `y` down the list.
    pub fn line_at(&self, y: Pixels) -> usize {
        (y / self.pitch).max(0.0) as usize
    }

    /// Where one of them is, from the top of the list.
    pub fn place(&self, i: usize) -> Bounds<Pixels> {
        let (line, column) = (i / self.columns.max(1), i % self.columns.max(1));
        Bounds::new(point((self.size.width + GAP) * column as f32, self.pitch * line as f32), self.size)
    }

    /// Which of `count` are touched by a part of the list.
    pub fn touched(&self, part: Bounds<Pixels>, count: usize) -> impl Iterator<Item = usize> + '_ {
        let from = self.line_at(part.top()) * self.columns;
        let to = ((self.line_at(part.bottom()) + 1) * self.columns).min(count);
        (from..to).filter(move |&i| self.place(i).intersects(&part))
    }

    /// Which of them is at a point of the list.
    pub fn at(&self, p: Point<Pixels>, count: usize) -> Option<usize> {
        (p.y >= px(0.0)).then(|| self.touched(Bounds::new(p, size(px(1.0), px(1.0))), count).next()).flatten()
    }
}

/// Where the list is in the window.
#[derive(Clone, Copy, Default, Debug)]
pub struct Area {
    /// What can be seen of it.
    pub view: Bounds<Pixels>,
    /// Its top left corner, which scrolling moves.
    pub origin: Point<Pixels>,
}

impl Area {
    /// The part of the list that is in sight.
    pub fn seen(&self) -> Bounds<Pixels> {
        Bounds::new(self.view.origin - self.origin, self.view.size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_go_round() {
        assert_eq!(Look::Comfortable.next(), Look::Compact);
        assert_eq!(Look::Compact.next(), Look::Grid);
        for compact_view in [false, true] {
            let grid = Look::of(&Settings { grid_view: true, compact_view, ..Default::default() });
            assert_eq!((grid, grid.next()), (Look::Grid, Look::Comfortable));
        }
    }

    #[test]
    fn a_grid_fills_its_width_and_finds_what_is_under_a_point() {
        let plan = Plan { look: Look::Grid, columns: 3, size: size(px(200.0), px(100.0)), pitch: px(108.0), foot: FOOT };
        assert_eq!(plan.place(4).origin, point(px(208.0), px(108.0)));
        assert_eq!((plan.lines(7), plan.lines(6)), (3, 2));
        assert_eq!(plan.at(point(px(210.0), px(110.0)), 7), Some(4));
        assert_eq!(plan.at(point(px(203.0), px(110.0)), 7), None, "between two cards");
        assert_eq!(plan.at(point(px(210.0), px(220.0)), 7), None, "after the last");
        let part = Bounds::new(point(px(150.0), px(50.0)), size(px(100.0), px(100.0)));
        assert_eq!(plan.touched(part, 7).collect::<Vec<_>>(), [0, 1, 3, 4]);
    }
}
