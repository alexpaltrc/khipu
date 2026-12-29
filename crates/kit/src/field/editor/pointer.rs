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

//! The pointer over a field: pressing, selecting by dragging, the wheel, and a pill carried from one
//! place to another, with the way it takes once let go.
//!
//! **Not here:** what the keys do and what changes the text ([`super`]).

use std::ops::Range;

use gpui::{App, Bounds, Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, ScrollHandle, SharedString, Window, point, px};

use super::{Editor, FieldEvent};
use super::super::draft::Selection;
use crate::motion::{SETTLE, Spring, elapsed};

/// How much is taken at a time while a selection is dragged.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Unit {
    Letter,
    Word,
    Paragraph,
}

/// What the pointer is in the middle of.
#[derive(Clone, PartialEq)]
pub(super) enum Hand {
    Empty,
    /// Selecting, from what the first click took.
    Selecting { unit: Unit, first: Range<usize> },
    /// Pressing the pill that starts there. Far enough from `from` it is carried.
    Pressing { pill: usize, from: Point<Pixels> },
    /// Carrying it, held by the point `grip` of its chip, to wherever `to` is.
    Carrying { pill: usize, grip: Point<Pixels>, to: Option<usize> },
}

/// A pill let go, on its way from the pointer to its place.
pub(super) struct Landing {
    pill: usize,
    from: Point<Pixels>,
    way: Spring,
}

/// How far a pill is pulled before it comes away.
const PULL: f32 = 4.0;
/// How much faster the text runs the further past the edge the pointer is, and how fast at most, in
/// pixels a second.
const RUN: f32 = 12.0;
const RUN_MOST: f32 = 1600.0;

impl Editor {
    /// The place in the text under a point of the window.
    pub(super) fn under(&mut self, p: Point<Pixels>, window: &Window, cx: &App) -> (usize, bool) {
        let (at, up) = self.lines(window, cx).nearest(p - self.origin());
        (self.draft.letter(at), up)
    }

    fn chip_under(&mut self, p: Point<Pixels>, window: &Window, cx: &App) -> Option<usize> {
        let seen = self.view.contains(&p);
        let chip = seen.then(|| self.lines(window, cx).chip_at(p - self.origin())).flatten()?;
        Some(self.pills().get(chip)?.range.start)
    }

    pub(in crate::field) fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (at, up) = self.under(event.position, window, cx);
        let pill = self.chip_under(event.position, window, cx);
        self.pointer = event.position;
        self.landing = None;
        self.focus(window, cx);
        window.prevent_default();
        let unit = match event.click_count {
            0 | 1 => Unit::Letter,
            2 => Unit::Word,
            _ => Unit::Paragraph,
        };
        self.hand = match pill {
            Some(pill) if unit == Unit::Letter && !event.modifiers.shift => Hand::Pressing { pill, from: event.position },
            _ if unit == Unit::Letter && event.modifiers.shift => {
                let anchor = self.draft.selection().anchor;
                Hand::Selecting { unit, first: anchor..anchor }
            }
            // The pointer in a chip is nearest to one of its sides, and there the word may be another.
            Some(pill) if unit == Unit::Word => Hand::Selecting { unit, first: self.draft.word(pill) },
            _ => Hand::Selecting { unit, first: self.unit_at(unit, at) },
        };
        match self.hand.clone() {
            Hand::Selecting { first, .. } if unit != Unit::Letter => self.select_to(Selection { anchor: first.start, caret: first.end }, false, window, cx),
            Hand::Selecting { first, .. } => self.select_to(Selection { anchor: first.start, caret: at }, up, window, cx),
            _ => self.select_to(Selection::at(at), up, window, cx),
        }
    }

    fn unit_at(&self, unit: Unit, at: usize) -> Range<usize> {
        match unit {
            Unit::Letter => at..at,
            Unit::Word => self.draft.word(at),
            Unit::Paragraph => self.draft.paragraph(at),
        }
    }

    /// The right button keeps what is selected if it is pressed on it, and else puts the caret there,
    /// or takes the pill.
    pub(in crate::field) fn press_right(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ((at, up), pill) = (self.under(event.position, window, cx), self.chip_under(event.position, window, cx));
        self.focus(window, cx);
        window.prevent_default();
        let selected = self.selection();
        let kept = !selected.is_empty() && self.lines(window, cx).boxes(&selected).iter().any(|area| (*area + self.origin()).contains(&event.position));
        match pill.and_then(|start| self.pills().iter().find(|pill| pill.range.start == start)) {
            _ if kept => {}
            Some(pill) => self.select(pill.range.clone(), window, cx),
            None => self.select_to(Selection::at(at), up, window, cx),
        }
    }

    pub(in crate::field) fn let_go_right(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        self.menu = self.has_menu;
        cx.emit(FieldEvent::Menu { at: event.position });
    }

    /// The pointer goes over the text without doing anything to it.
    pub(in crate::field) fn pass_over(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let chip = self.chip_under(event.position, window, cx).filter(|_| self.hand == Hand::Empty);
        if chip != self.over.content().copied().filter(|_| self.over.is_shown()) {
            match chip {
                Some(chip) => self.over.show(chip),
                None => self.over.hide(),
            }
            cx.notify();
        }
    }

    pub(in crate::field) fn is_carrying(&self) -> bool {
        matches!(self.hand, Hand::Carrying { .. })
    }

    pub(in crate::field) fn is_busy(&self) -> bool {
        self.hand != Hand::Empty
    }

    /// The pointer moves with the button held, inside the field or out of it.
    pub(in crate::field) fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Let go where the window could not hear it.
        if !event.dragging() {
            self.put_back(cx);
            return;
        }
        self.pointer = event.position;
        if let Hand::Pressing { pill, from } = self.hand
            && (event.position - from).magnitude() > f64::from(PULL)
            && let Some(chip) = self.pill_bounds(pill, window, cx)
        {
            self.over.hide();
            self.hand = Hand::Carrying { pill, grip: from - chip.origin, to: None };
        }
        self.reach(window, cx);
        cx.notify();
    }

    /// Takes the selection, or the pill, to where the pointer is, or to the edge nearest to it.
    fn reach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (view, p) = (self.view, self.pointer);
        let edge = point(p.x.clamp(view.left(), view.right()), if self.several { p.y.clamp(view.top(), view.bottom() - px(1.0)) } else { view.center().y });
        let (at, up) = self.under(edge, window, cx);
        match self.hand.clone() {
            Hand::Selecting { unit, first } => {
                let here = self.unit_at(unit, at);
                let selection = if at < first.start {
                    Selection { anchor: first.end, caret: here.start }
                } else {
                    Selection { anchor: first.start, caret: here.end.max(first.end) }
                };
                if (selection, up) != (self.draft.selection(), self.up) {
                    self.select_to(selection, up && unit == Unit::Letter, window, cx);
                    // The pointer decides what is seen.
                    self.reveal = false;
                }
            }
            Hand::Carrying { pill, grip, .. } => {
                let own = self.pills().iter().find(|own| own.range.start == pill).map(|own| own.range.clone());
                let to = own.filter(|own| !(own.start..=own.end).contains(&at)).map(|_| at);
                self.hand = Hand::Carrying { pill, grip, to };
            }
            _ => {}
        }
    }

    /// While the pointer is held past an edge the text runs under it, faster the further it is. Where
    /// the whole field is in sight, it is the page that runs.
    pub(super) fn run_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.page.clone().filter(|_| self.reel.most() == px(0.0));
        let seen = page.as_ref().map_or(self.view, ScrollHandle::bounds);
        let past = |p: Pixels, from: Pixels, to: Pixels| if p < from { p - from } else { (p - to).max(px(0.0)) };
        let off = if !matches!(self.hand, Hand::Selecting { .. } | Hand::Carrying { .. }) {
            Point::default()
        } else if self.several {
            point(px(0.0), past(self.pointer.y, seen.top(), seen.bottom()))
        } else {
            point(past(self.pointer.x, self.view.left(), self.view.right()), px(0.0))
        };
        if off == Point::default() {
            self.ran = None;
            return;
        }
        let now = cx.background_executor().now();
        let time = elapsed(self.ran.replace(now), now);
        let run = off.map(|off| px(off.signum() * (f32::from(off.abs()) * RUN).min(RUN_MOST) * time));
        let moved = if let Some(page) = page {
            let (from, most) = (page.offset(), page.max_offset().y);
            page.set_offset(point(from.x, (from.y - run.y).clamp(-most, px(0.0))));
            page.offset() != from
        } else {
            self.scroll_to(self.scroll() + run)
        };
        if moved {
            self.reach(window, cx);
            window.request_animation_frame();
        }
    }

    pub(in crate::field) fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.hand, Hand::Empty) {
            Hand::Pressing { pill, .. } => self.press_pill(pill, window, cx),
            Hand::Carrying { pill, grip, to } => {
                let from = self.pointer - grip;
                let carried = self.pills().iter().find(|carried| carried.range.start == pill).map(|carried| carried.range.clone());
                let mut place = pill;
                if let (Some(to), Some(carried)) = (to, carried) {
                    let length = carried.len();
                    let changed = self.draft.carry(carried, to);
                    self.changed(changed, window, cx);
                    place = self.draft.selection().caret - length;
                }
                self.land(place, from);
            }
            _ => {}
        }
        cx.notify();
    }

    /// Back to where it was, whatever was being carried.
    pub(in crate::field) fn put_back(&mut self, cx: &mut Context<Self>) {
        if let Hand::Carrying { pill, grip, .. } = std::mem::replace(&mut self.hand, Hand::Empty) {
            self.land(pill, self.pointer - grip);
        }
        cx.notify();
    }

    fn land(&mut self, pill: usize, from: Point<Pixels>) {
        let mut way = Spring::phase(0.0);
        way.to(1.0, SETTLE);
        self.landing = Some(Landing { pill, from, way });
    }

    /// Goes at once where the wheel says. The way there, and where it stops, are the bar's.
    pub(in crate::field) fn scroll_by(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.lines(window, cx).ink.row;
        if self.scroll_to(self.scroll() - event.delta.pixel_delta(row, self.view.size)) {
            // What is only a line has no bar to stop it from going on to the page.
            if !self.several {
                cx.stop_propagation();
            }
            cx.notify();
        }
    }

    /// Where the pill being carried would go.
    pub(in crate::field) fn drop_at(&self) -> Option<usize> {
        if let Hand::Carrying { to, .. } = self.hand { to } else { None }
    }

    /// The pill that is out of its place, and whether it is in the hand still.
    pub(in crate::field) fn away(&self) -> Option<(usize, bool)> {
        match (&self.hand, &self.landing) {
            (Hand::Carrying { pill, .. }, _) => Some((*pill, true)),
            (_, Some(landing)) => Some((landing.pill, false)),
            _ => None,
        }
    }

    /// The pill that is out of its place: the words on it, where its chip is in this frame, from the
    /// top left of the field's room, and how far it is lifted.
    pub(in crate::field) fn flying(&mut self, window: &mut Window, cx: &mut App) -> Option<(SharedString, Bounds<Pixels>, f32)> {
        let (start, _) = self.away()?;
        let index = self.pills().iter().position(|pill| pill.range.start == start);
        let (lines, origin, corner) = (self.lines(window, cx), self.origin(), self.view.origin);
        let home = index.and_then(|index| lines.words_on(index));
        let Some((words, home)) = home else {
            (self.hand, self.landing) = (Hand::Empty, None);
            return None;
        };
        let at = |at: Point<Pixels>| Bounds::new(at - corner, home.size);
        if let Hand::Carrying { grip, .. } = self.hand {
            return Some((words, at(self.pointer - grip), 1.0));
        }
        let landing = self.landing.as_mut()?;
        let way = landing.way.frame(window, cx);
        if landing.way.at_rest() {
            self.landing = None;
            return None;
        }
        let (from, home) = (landing.from, home.origin + origin);
        Some((words, at(from + (home - from) * way), 1.0 - way.clamp(0.0, 1.0)))
    }
}
