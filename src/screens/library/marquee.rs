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

//! The box dragged over empty space to choose several. It is anchored in the list, not in the window,
//! so it can go on past what is in sight: whatever it touches is ticked, drawn or not. The boxes to
//! tick come when it is let go of, so that no row moves under it.

use std::collections::BTreeSet;

use gpui::{App, Bounds, Context, Pixels, Point, Window, div, prelude::*, px};
use khipu_kit::Theme;
use khipu_kit::motion::{LEAVE, Spring};

use super::Library;

/// How far it takes to be a box and not a click.
const START: Pixels = px(4.0);

pub struct Marquee {
    drawn: Option<Drawn>,
    /// It goes out where it was let go of.
    left: Spring,
}

struct Drawn {
    from: Point<Pixels>,
    to: Point<Pixels>,
    /// Where the pointer is in the window.
    pointer: Option<Point<Pixels>>,
    /// What was ticked before it and stays so.
    kept: BTreeSet<String>,
    begun: bool,
    held: bool,
}

impl Default for Marquee {
    fn default() -> Self {
        Self { drawn: None, left: Spring::phase(0.0) }
    }
}

impl Marquee {
    /// Whether one is being drawn.
    pub fn is_open(&self) -> bool {
        self.drawn.as_ref().is_some_and(|drawn| drawn.held && drawn.begun)
    }

    /// Where the pointer that draws it is.
    pub fn pointer(&self) -> Option<Point<Pixels>> {
        self.drawn.as_ref().filter(|drawn| drawn.held && drawn.begun)?.pointer
    }
}

impl Library {
    /// `at` is from the top of the list, scrolled as it is. With `keep`, what was ticked stays so.
    pub(super) fn start_marquee(&mut self, at: Point<Pixels>, keep: bool, cx: &Context<Self>) {
        let kept = if keep { self.khipu.model.read(cx).selected.clone() } else { BTreeSet::new() };
        self.marquee.drawn = Some(Drawn { from: at, to: at, pointer: None, kept, begun: false, held: true });
    }

    pub(super) fn stretch_marquee(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let origin = self.area.get().origin;
        let Some(drawn) = self.marquee.drawn.as_mut().filter(|drawn| drawn.held) else {
            return;
        };
        (drawn.to, drawn.pointer) = (pointer - origin, Some(pointer));
        let far = drawn.to - drawn.from;
        drawn.begun |= far.x.abs() >= START || far.y.abs() >= START;
        if !drawn.begun {
            return;
        }
        self.marquee.left.jump(1.0);
        let mut selected = drawn.kept.clone();
        let (part, count) = (Bounds::from_corners(drawn.from.min(&drawn.to), drawn.from.max(&drawn.to)), self.shown.len());
        selected.extend(self.plan.touched(part, count).map(|place| self.shown.entry(place).trigger.clone()));
        if self.khipu.model.read(cx).selected != selected {
            self.khipu.change(cx, |model| model.set_selection(selected));
        }
        cx.notify();
    }

    /// Let go of: whatever it ticked stays ticked, unless it is taken back.
    pub(super) fn drop_marquee(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(drawn) = self.marquee.drawn.as_mut().filter(|drawn| drawn.held) else {
            return;
        };
        drawn.held = false;
        if !drawn.begun {
            self.marquee.drawn = None;
            return;
        }
        self.marquee.left.to(0.0, LEAVE);
        let kept = std::mem::take(&mut drawn.kept);
        self.khipu.change(cx, |model| {
            if back {
                model.set_selection(kept);
            } else if !model.selected.is_empty() {
                model.start_picking();
            }
        });
        cx.notify();
    }

    pub(super) fn box_drawn(&mut self, window: &Window, cx: &App) -> Option<impl IntoElement + use<>> {
        let left = self.marquee.left.frame(window, cx).clamp(0.0, 1.0);
        let drawn = self.marquee.drawn.as_ref().filter(|drawn| drawn.begun)?;
        if !drawn.held && left == 0.0 {
            self.marquee.drawn = None;
            return None;
        }
        let p = Theme::of(cx).palette;
        let (from, to) = (drawn.from.min(&drawn.to), drawn.from.max(&drawn.to));
        let fill = if p.contrast { 0.0 } else { 0.18 };
        let edge = if p.contrast { left.ceil() } else { left };
        Some(
            div()
                .absolute()
                .left(from.x)
                .top(from.y)
                .w(to.x - from.x)
                .h(to.y - from.y)
                .bg(p.accent.opacity(fill * left))
                .border_1()
                .border_color(p.accent.opacity(edge)),
        )
    }
}
