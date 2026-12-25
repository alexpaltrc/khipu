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

//! Draws the text of a field: the letters, the chips, the selection and the caret, inside whatever
//! room the box gives it. It decides nothing; everything it draws is the [`Editor`]'s.
//!
//! What is under the letters is painted before them and the caret after, and all of it is cut at
//! the edge of the text's own room. Only the pill being carried leaves it, and that one is not
//! painted here.

use std::rc::Rc;

use gpui::{
    App, AvailableSpace, BorderStyle, Bounds, ContentMask, CursorStyle, DispatchPhase, Element, ElementId, ElementInputHandler, Entity, GlobalElementId, Hsla,
    InspectorElementId, LayoutId, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, Style, Window, fill, linear_color_stop, linear_gradient, point, px, quad,
    relative, size,
};

use super::editor::{Editor, FADE};
use super::lines::{CHIP_GAP, Lines, Row};
use crate::theme::Theme;

const CARET: Pixels = px(1.0);
/// The mark where a pill would be dropped.
const DROP: Pixels = px(2.0);
/// How small a chip is when it comes, as a share of its size.
const SMALL: f32 = 0.7;
/// Of the chip that is being carried, what is left in its place.
const LEFT: f32 = 0.4;

pub(super) struct Letters {
    pub editor: Entity<Editor>,
    /// How many rows it is tall, at least and at most.
    pub rows: (usize, usize),
    /// Off while the box writes them itself, ending in «…».
    pub letters: bool,
    /// What is behind them, for a line that goes on past an edge to melt into.
    pub behind: Option<Hsla>,
}

impl Element for Letters {
    type RequestLayoutState = ();
    type PrepaintState = Rc<Lines>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, _: &mut App) -> (LayoutId, ()) {
        let (editor, (least, most)) = (self.editor.clone(), self.rows);
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        let layout = window.request_measured_layout(style, move |known, available, window, cx| {
            let width = known.width.or(if let AvailableSpace::Definite(width) = available.width { Some(width) } else { None }).unwrap_or_default();
            let lines = editor.update(cx, |field, cx| field.measure(width, window, cx));
            size(width, lines.ink.row * lines.rows.len().clamp(least, most))
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Rc<Lines> {
        self.editor.update(cx, |field, cx| field.settle_in(window.pixel_snap_bounds(bounds), window, cx))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        lines: &mut Rc<Lines>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (focus, view) = (self.editor.read(cx).focus.clone(), self.editor.read(cx).view);
        window.handle_input(&focus, ElementInputHandler::new(view, self.editor.clone()), cx);
        self.follow_pointer(window, cx);
        window.with_content_mask(Some(ContentMask { bounds: view }), |window| self.draw(lines, window, cx));
    }
}

impl Letters {
    /// What began inside the field goes on outside of it, until the button is let go.
    fn follow_pointer(&self, window: &mut Window, cx: &App) {
        if self.editor.read(cx).is_carrying() {
            window.set_window_cursor_style(CursorStyle::ClosedHand);
        }
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && editor.read(cx).is_busy() {
                editor.update(cx, |field, cx| field.drag(event, window, cx));
            }
        });
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left && editor.read(cx).is_busy() {
                editor.update(cx, |field, cx| field.let_go(window, cx));
            }
        });
    }

    fn draw(&self, lines: &Lines, window: &mut Window, cx: &mut App) {
        let p = Theme::of(cx).palette;
        let (origin, selected, caret, drop, marked) = self.editor.read_with(cx, |field, _| {
            let caret = field.shows_caret(window).then(|| field.caret_box(lines));
            let drop = field.drop_at().map(|at| lines.point_of(at, false));
            (field.origin(), lines.boxes(&field.shown_selection(window)), caret, drop, field.draft.marked().cloned())
        });
        let (under, over) = p.selection();
        if over.is_none() {
            for area in &selected {
                window.paint_quad(fill(*area + origin, under));
            }
        }
        self.chips(lines, origin, window, cx);
        if self.letters {
            for (i, row) in self.seen(lines, origin, window) {
                for piece in row.pieces.iter().filter(|piece| piece.pill.is_none()) {
                    lines.paint(&piece.line, origin + lines.origin(i, piece), window, cx);
                }
            }
        }
        self.melt_edges(window, cx);
        // In a contrast theme what is selected is written again, in the ink that goes on its colour.
        if let Some(over) = over.filter(|_| !selected.is_empty()) {
            for area in &selected {
                let area = *area + origin;
                window.paint_quad(fill(area, under));
                window.with_content_mask(Some(ContentMask { bounds: area }), |window| {
                    for (i, row) in self.seen(lines, origin, window) {
                        for piece in &row.pieces {
                            if piece.pill.is_some() {
                                let chip = lines.chip(i, piece) + origin;
                                window.paint_quad(quad(chip, chip.size.height / 2.0, under, px(1.0), over, BorderStyle::default()));
                            }
                            let line = lines.ink.shape(piece.line.text.clone(), over, window);
                            lines.paint(&line, origin + lines.origin(i, piece), window, cx);
                        }
                    }
                });
            }
        }
        // Whole device pixels wherever they are, or they would be thicker in one place than in another.
        let thick = |width: Pixels| px((f32::from(width) * window.scale_factor()).round().max(1.0) / window.scale_factor());
        let (caret_width, drop_width) = (thick(CARET), thick(DROP));
        // What an IME has not settled yet is underlined.
        for area in marked.iter().flat_map(|marked| lines.boxes(marked)) {
            let line = Bounds::new(area.bottom_left() - point(px(0.0), px(3.0)), size(area.size.width, caret_width));
            window.paint_quad(fill(line + origin, lines.ink.text));
        }
        let mut bar = |at: Point<Pixels>, width: Pixels, ink: Hsla| {
            let at = window.pixel_snap_point(at + origin + point(px(0.0), CHIP_GAP));
            window.paint_quad(fill(Bounds::new(at, size(width, lines.ink.row - CHIP_GAP * 2.0)), ink));
        };
        if let Some(caret) = caret {
            bar(caret.origin, caret_width, p.text);
        }
        if let Some(at) = drop {
            bar(point((at.x - drop_width / 2.0).max(px(0.0)), at.y), drop_width, p.accent);
        }
    }

    /// A line is not cut at an edge: it fades into what is behind it.
    fn melt_edges(&self, window: &mut Window, cx: &App) {
        let (Some(behind), (left, right)) = (self.behind, self.editor.read(cx).goes_on()) else { return };
        let view = self.editor.read(cx).view;
        let side = size(FADE, view.size.height);
        let mut melt = |x: Pixels, angle: f32| {
            let fade = linear_gradient(angle, linear_color_stop(behind, 0.0), linear_color_stop(behind.alpha(0.0), 1.0));
            window.paint_quad(fill(Bounds::new(point(x, view.top()), side), fade));
        };
        if left {
            melt(view.left(), 90.0);
        }
        if right {
            melt(view.right() - FADE, 270.0);
        }
    }

    /// The rows that are not scrolled out of sight.
    fn seen<'a>(&self, lines: &'a Lines, origin: Point<Pixels>, window: &Window) -> impl Iterator<Item = (usize, &'a Row)> + use<'a> {
        let (mask, row) = (window.content_mask().bounds, lines.ink.row);
        let first = ((mask.top() - origin.y) / row).max(0.0) as usize;
        let last = ((mask.bottom() - origin.y) / row).max(0.0).ceil() as usize;
        lines.rows.iter().enumerate().take(last).skip(first)
    }

    fn chips(&self, lines: &Lines, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        // The one under the pointer, how much of that there is to see, and how far the new ones are.
        let (over, pop) = self.editor.update(cx, |field, cx| {
            let over = field.over.frame(window, cx).map(|(chip, share)| (*chip, share));
            (over, field.pop.frame(window, cx))
        });
        for (i, row) in self.seen(lines, origin, window) {
            for piece in &row.pieces {
                let field = self.editor.read(cx);
                let Some(pill) = piece.pill.and_then(|pill| field.pills().get(pill)) else { continue };
                let start = pill.range.start;
                let lit = if field.draft.open() == Some(start) { 1.0 } else { over.filter(|(chip, _)| *chip == start).map_or(0.0, |(_, share)| share) };
                let grown = if field.draft.arrived().contains(&start) { pop } else { 1.0 };
                let away = field.away().is_some_and(|(pill, _)| pill == start);
                let chip = lines.chip(i, piece) + origin;
                let chip = scaled(chip, SMALL + (1.0 - SMALL) * grown);
                let there = if away { LEFT } else { grown.clamp(0.0, 1.0) };
                paint_chip(chip, lit, there, window, cx);
                if !away {
                    let ink = lines.ink.pill;
                    let line = if there < 1.0 { lines.ink.shape(piece.line.text.clone(), ink.opacity(there), window) } else { piece.line.clone() };
                    lines.paint(&line, origin + lines.origin(i, piece), window, cx);
                }
            }
        }
    }
}

fn scaled(area: Bounds<Pixels>, share: f32) -> Bounds<Pixels> {
    Bounds::centered_at(area.center(), area.size.map(|length| length * share))
}

/// The chip of a pill. A contrast theme draws its edge, thicker the more it is lit.
pub(crate) fn paint_chip(chip: Bounds<Pixels>, lit: f32, there: f32, window: &mut Window, cx: &App) {
    let p = Theme::of(cx).palette;
    let wash = p.pill();
    let wash = if p.contrast { wash } else { wash.alpha(wash.a * (1.0 + 0.6 * lit) * there) };
    let edge = if p.contrast { px(1.0 + lit.round()) } else { px(0.0) };
    window.paint_quad(quad(chip, chip.size.height / 2.0, wash, edge, p.accent, BorderStyle::default()));
}
