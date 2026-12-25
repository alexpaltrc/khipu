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

//! Words that arrive, and leave, one letter after another.
//!
//! The line is shaped once, whole, by GPUI's own text element, and what moves are its glyphs from
//! the places they already have: kerning, joined letters and Hindi's clusters stay right all the
//! way, and when the last one lands the text element paints the line itself. The last frame of the
//! entrance and the line at rest are the same pixels.
//!
//! Each letter is a spring over one path: 0 is below and unseen, 1 is in place, 2 is above and
//! unseen again. One that had not finished arriving when the line is told to leave turns back the way
//! it came, so nothing on its way out grows clearer first.

use std::ops::Range;
use std::time::Duration;

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, HighlightStyle, InspectorElementId, Instant, LayoutId, Pixels, SharedString, SpringState,
    StyledText, UnderlineStyle, Window, point, px, underline_y_offset,
};

use crate::motion::{ARRIVE, LEAVE, RISE, elapsed};

/// Between one letter and the next, and the most that the last may wait.
const ARRIVING: (f32, f32) = (0.013, 0.45);
const LEAVING: (f32, f32) = (0.013, 0.17);
/// How near its place a letter has to be to count as there.
const NEAR: f32 = 0.01;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Letters {
    /// From the first, once this long has gone by.
    Arrive(Duration),
    /// From the last, as what holds them closes in.
    Leave,
    /// From the first, for others that come in their place.
    MakeWay,
}

impl Letters {
    /// How long after they begin the last of `count` sets off, when they arrive.
    pub fn arriving(count: usize) -> Duration {
        Duration::from_secs_f32((count as f32 * ARRIVING.0).min(ARRIVING.1))
    }

    fn is_leaving(self) -> bool {
        matches!(self, Self::Leave | Self::MakeWay)
    }
}

struct Progress {
    text: SharedString,
    mode: Letters,
    since: Instant,
    last: Option<Instant>,
    letters: Vec<SpringState>,
}

impl Progress {
    fn new(text: SharedString, mode: Letters, now: Instant) -> Self {
        Self { text, mode, since: now, last: None, letters: Vec::new() }
    }

    /// Moves every letter whose turn has come on to `now`. True while there is more to come.
    fn step(&mut self, count: usize, now: Instant, motion: bool) -> bool {
        let leaving = self.mode.is_leaving();
        let goal = |at: f32| match (leaving, at < 1.0) {
            (false, _) => 1.0,
            (true, true) => 0.0,
            (true, false) => 2.0,
        };
        let still = |position: f32| SpringState { position, velocity: 0.0 };
        // Words that were never seen arriving are simply there when they are told to leave.
        self.letters.resize(count, still(f32::from(leaving)));
        if !motion {
            self.letters.iter_mut().for_each(|letter| *letter = still(goal(letter.position)));
            return false;
        }
        let (dt, waited) = (elapsed(self.last, now), now.duration_since(self.since).as_secs_f32());
        let ((step, most), delay, spring) = match self.mode {
            Letters::Arrive(delay) => (ARRIVING, delay.as_secs_f32(), ARRIVE),
            Letters::Leave | Letters::MakeWay => (LEAVING, 0.0, LEAVE),
        };
        let step = step.min(most / count.max(1) as f32);
        let mut moving = false;
        for (i, letter) in self.letters.iter_mut().enumerate() {
            let turn = if self.mode == Letters::Leave { count - 1 - i } else { i };
            let goal = goal(letter.position);
            if *letter == still(goal) {
                continue;
            }
            moving = true;
            if waited >= delay + turn as f32 * step {
                *letter = spring.step(*letter, goal, dt);
                if spring.is_settled(*letter, goal, NEAR) {
                    *letter = still(goal);
                }
            }
        }
        self.last = moving.then_some(now);
        moving
    }
}

/// A line of text and how far each of its letters has got.
pub(crate) struct Spelled {
    id: ElementId,
    key: SharedString,
    text: StyledText,
    mode: Letters,
    /// The parts that look otherwise, which a glyph does not know by itself.
    marks: (Vec<Range<usize>>, HighlightStyle),
}

impl Spelled {
    pub fn new(id: ElementId, key: SharedString, text: StyledText, mode: Letters, marks: (Vec<Range<usize>>, HighlightStyle)) -> Self {
        Self { id, key, text, mode, marks }
    }

    /// Paints the glyphs where the text element would, each as far along as it is.
    fn paint_letters(&self, letters: &[SpringState], window: &mut Window) {
        let layout = self.text.layout();
        let (bounds, height) = (layout.bounds(), layout.line_height());
        let ink = window.text_style().color;
        let (mut letter, mut y, mut before) = (0, bounds.top(), 0);
        for line in layout.line_layouts() {
            let shaped = &line.unwrapped_layout;
            let baseline = (height - shaped.ascent - shaped.descent) / 2.0 + shaped.ascent;
            let under = underline_y_offset(height, shaped.ascent, shaped.descent) - baseline;
            let (mut start, mut last) = (px(0.0), None);
            for (run_ix, run) in shaped.runs.iter().enumerate() {
                for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                    if line.wrap_boundaries.iter().any(|b| (b.run_ix, b.glyph_ix) == (run_ix, glyph_ix)) {
                        (start, y) = (glyph.position.x, y + height);
                    }
                    // The marks of a letter travel with it.
                    if last.is_some_and(|index| index != glyph.index) {
                        letter += 1;
                    }
                    last = Some(glyph.index);
                    let at = letters.get(letter).map_or(1.0, |l| l.position);
                    let seen = 1.0 - (at - 1.0).abs().min(1.0);
                    if seen <= 0.0 {
                        continue;
                    }
                    let origin = point(bounds.left() + glyph.position.x - start, y + baseline + glyph.position.y + px(RISE * (1.0 - at)));
                    let marked = self.marks.0.iter().any(|mark| mark.contains(&(before + glyph.index)));
                    let mark = if marked { self.marks.1 } else { HighlightStyle::default() };
                    let ink = mark.color.unwrap_or(ink);
                    if let Some(line) = mark.underline {
                        // Each letter brings its own stretch, to where the next begins.
                        let next = run.glyphs.get(glyph_ix + 1).or_else(|| shaped.runs.get(run_ix + 1)?.glyphs.first());
                        let to = bounds.left() + next.map_or(shaped.width, |next| next.position.x) - start;
                        let [from, to] = [origin.x, to].map(|x| window.pixel_snap(x));
                        let color = Some(line.color.unwrap_or(ink).opacity(seen));
                        window.paint_underline(point(from, origin.y + under), to - from, &UnderlineStyle { color, ..line });
                    }
                    // A glyph that cannot be drawn is missing here as it is from the finished line.
                    let _ = if glyph.is_emoji {
                        window.paint_emoji(origin, run.font_id, glyph.id, shaped.font_size)
                    } else {
                        window.paint_glyph(origin, run.font_id, glyph.id, shaped.font_size, ink.opacity(seen))
                    };
                }
            }
            letter += usize::from(last.is_some());
            y += height;
            // And the line break.
            before += shaped.len + 1;
        }
    }

    /// How many letters there are to wait for.
    fn count(&self) -> usize {
        let lines = self.text.layout().line_layouts();
        lines
            .iter()
            .map(|line| {
                let mut last = None;
                let glyphs = line.unwrapped_layout.runs.iter().flat_map(|run| run.glyphs.iter());
                glyphs.filter(|glyph| last.replace(glyph.index) != Some(glyph.index)).count()
            })
            .sum()
    }
}

impl Element for Spelled {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        self.text.request_layout(id, inspector, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.text.prepaint(id, inspector, bounds, layout, window, cx);
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut (),
        prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(global) = id else { return };
        let (now, motion, count) = (cx.background_executor().now(), !cx.reduce_motion(), self.count());
        let (moving, letters) = window.with_element_state_mut(global, |state: &mut Option<Progress>, _| {
            let progress = state.get_or_insert_with(|| Progress::new(self.key.clone(), self.mode, now));
            if progress.text != self.key {
                *progress = Progress::new(self.key.clone(), self.mode, now);
            } else if progress.mode != self.mode {
                (progress.mode, progress.since) = (self.mode, now);
            }
            let moving = progress.step(count, now, motion);
            (moving, moving.then(|| progress.letters.clone()))
        });
        if moving {
            window.request_animation_frame();
        }
        match letters {
            Some(letters) => window.paint_layer(|window| self.paint_letters(&letters, window)),
            None if self.mode.is_leaving() => {}
            None => self.text.paint(id, inspector, bounds, layout, prepaint, window, cx),
        }
    }
}
