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

//! The drawing in a pill: two strokes that are the «+», the tick of what was done, the «!» of an
//! error or the tick in the box of a selection, and every step from any of them to another.
//!
//! Each stroke has its two ends in each drawing, and what is seen is a mixture of them: nothing is
//! ever swapped for something else. The strokes are painted by hand because no icon can bend.
//!
//! **Not here:** where in the pill it stands ([`super::pill`]).

use gpui::{App, Bounds, Hsla, PathBuilder, Pixels, Point, SpringConfig, Window, fill, point, px, size};
use khipu_kit::metrics::{CHECKBOX, RADIUS};
use khipu_kit::motion::{ARRIVE, BOUNCE, LEAVE, MORPH, SETTLE, Spring};
use khipu_kit::{Theme, mix};

/// The «+»: how long its bars are and how thick.
const ARM: f32 = 18.0;
const STROKE: f32 = 2.0;
/// The two strokes of each drawing, from its middle: the upright bar becomes the long one.
const TICK: Strokes = [[(-2.0, 3.6), (5.6, -4.0)], [(-5.6, 0.0), (-2.0, 3.6)]];
const BANG: Strokes = [[(0.0, 1.6), (0.0, -6.0)], [(0.0, 5.4), (0.0, 5.4)]];
/// The tick of a row's box, as the kit draws it.
const BOXED: Strokes = [[(-1.44, 3.6), (4.68, -3.42)], [(-4.68, 0.36), (-1.44, 3.6)]];
/// How hard it beats as it lands: about a sixth larger, for a moment.
const BEAT: f32 = 8.0;
/// The ring it lets go of as it lands.
const RING: (f32, f32) = (8.0, 7.0);
const OPENS: SpringConfig = SpringConfig::new(90.0, 19.0, 1.0);
/// Turning back, as a tape does.
const REWIND: SpringConfig = SpringConfig::new(130.0, 19.0, 1.0);

type Strokes = [[(f32, f32); 2]; 2];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sign {
    Plus,
    Done,
    Wrong,
    /// The box of a selection, with something in it or without.
    Box(bool),
    /// None: what the pill holds needs no mark.
    Nothing,
}

pub struct Mark {
    /// 0 is the «+», 1 any of the others.
    made: Spring,
    wrong: Spring,
    boxed: Spring,
    ticked: Spring,
    shown: Spring,
    turns: Spring,
    beat: Spring,
    ring: Spring,
    landed: bool,
}

impl Default for Mark {
    fn default() -> Self {
        let none = Spring::phase(0.0);
        Self {
            made: none,
            wrong: none,
            boxed: none,
            ticked: none,
            shown: Spring::phase(1.0),
            turns: none,
            beat: none,
            ring: Spring::phase(1.0),
            landed: false,
        }
    }
}

/// The mark in one frame.
#[derive(Clone, Copy)]
pub struct Drawn {
    made: f32,
    boxed: f32,
    wrong: f32,
    ticked: f32,
    shown: f32,
    turns: f32,
    beat: f32,
    ring: f32,
}

impl Mark {
    /// Already made, for a pill that comes with it.
    pub fn showing(sign: Sign) -> Self {
        let mut mark = Self { shown: Spring::phase(0.0), ..Self::default() };
        mark.turn_into(sign);
        mark.shown.jump(f32::from(sign != Sign::Nothing));
        mark
    }

    pub fn turn_into(&mut self, sign: Sign) {
        let unseen = self.shown.value() <= 0.0;
        if unseen {
            self.made.jump(f32::from(sign != Sign::Plus));
        }
        // What only tells one drawing from another is settled before there is anything to see of it.
        let fresh = unseen || self.made.value() == 0.0;
        let set = |spring: &mut Spring, on: bool| {
            if fresh { spring.jump(f32::from(on)) } else { spring.to(f32::from(on), SETTLE) }
        };
        match sign {
            Sign::Plus | Sign::Nothing => {}
            Sign::Done | Sign::Wrong => {
                set(&mut self.wrong, sign == Sign::Wrong);
                set(&mut self.boxed, false);
            }
            Sign::Box(on) => {
                set(&mut self.wrong, false);
                set(&mut self.boxed, true);
                set(&mut self.ticked, on);
            }
        }
        match sign {
            Sign::Nothing => self.shown.to(0.0, LEAVE),
            _ => {
                self.shown.to(1.0, ARRIVE);
                self.made.to(f32::from(sign != Sign::Plus), MORPH);
            }
        }
        if !matches!(sign, Sign::Done | Sign::Wrong) {
            self.landed = false;
        }
    }

    /// Once round, backwards.
    pub fn rewind(&mut self) {
        self.turns.to(self.turns.target() - 1.0, REWIND);
    }

    /// Where it is in this frame. It lands once it is made and the pill it is in has `arrived`.
    pub fn frame(&mut self, arrived: bool, window: &Window, cx: &App) -> Drawn {
        if arrived && !self.landed && self.boxed.target() == 0.0 && self.made.target() == 1.0 && self.made.value() > 0.97 && self.shown.value() > 0.9 {
            self.landed = true;
            if !cx.reduce_motion() {
                self.beat.kick(BEAT, BOUNCE);
                self.ring.jump(0.0);
                self.ring.to(1.0, OPENS);
            }
        }
        let now = |spring: &mut Spring| spring.frame(window, cx);
        Drawn {
            made: now(&mut self.made),
            boxed: now(&mut self.boxed).clamp(0.0, 1.0),
            wrong: now(&mut self.wrong).clamp(0.0, 1.0),
            ticked: now(&mut self.ticked).clamp(0.0, 1.0),
            shown: now(&mut self.shown).clamp(0.0, 1.0),
            turns: now(&mut self.turns),
            beat: now(&mut self.beat),
            ring: now(&mut self.ring).clamp(0.0, 1.0),
        }
    }
}

impl Drawn {
    /// Only the «+».
    pub const PLUS: Self = Self { made: 0.0, boxed: 0.0, wrong: 0.0, ticked: 0.0, shown: 1.0, turns: 0.0, beat: 0.0, ring: 1.0 };

    /// How far in from the end of the pill its middle is: that of the «+», of a sign or of a box.
    pub fn inset(self, (plus, sign, boxed): (f32, f32, f32)) -> f32 {
        let there = sign + (boxed - sign) * self.boxed;
        plus + (there - plus) * self.made.clamp(0.0, 1.0)
    }

    /// Paints it with its middle at `at`, on a ground that is the accent at `tone` 0 and the surface at
    /// 1. `plus` is the ink of the «+».
    pub fn paint(self, at: Point<Pixels>, tone: f32, plus: Hsla, window: &mut Window, cx: &App) {
        let p = Theme::of(cx).palette;
        let made = self.made.clamp(0.0, 1.0);
        let grown = self.shown * (1.0 + self.beat);
        // The ink changes where the ground crosses from the weight of the accent to that of the surface,
        // so it is never dim on a ground of its own weight. The box comes and goes with it.
        let share = ((tone - 0.4) / 0.4).clamp(0.0, 1.0);
        let share = if p.contrast { tone } else { share * share * (3.0 - 2.0 * share) };
        if self.boxed > 0.0 && tone > 0.0 {
            let whole = Bounds::centered_at(at, size(CHECKBOX * self.shown, CHECKBOX * self.shown));
            // The accent of the circle gathers into the box.
            let full = self.ticked.max(1.0 - tone);
            let there = if p.contrast { (self.boxed * tone).round() } else { self.boxed * share };
            let (ground, edge) = (p.melt(p.paper, p.accent_fill, full), p.melt(p.line_strong, p.accent_fill, full));
            window.paint_quad(fill(whole, ground.opacity(there)).corner_radii(RADIUS).border_widths(px(1.0)).border_color(edge.opacity(there)));
        }

        let sign = p.melt(p.success, p.danger, self.wrong);
        let ink = p.melt(p.melt(plus, sign, share), plus, self.boxed);
        // With nothing ticked, the tick is gathered in the corner it starts from.
        let left = 1.0 - (1.0 - self.ticked) * self.boxed * made;
        if self.ring < 1.0 {
            ring(at, RING.0 + RING.1 * self.ring, ink.opacity(0.45 * (1.0 - self.ring)), window);
        }
        if left <= 0.0 || grown <= 0.0 {
            return;
        }

        let scale = window.scale_factor();
        let device = |length: f32| (length * scale).round();
        let bar = thickness(scale);
        let half = (alike(device(ARM), bar) - bar) / scale / 2.0;
        let plus: Strokes = [[(0.0, half), (0.0, -half)], [(-half, 0.0), (half, 0.0)]];
        let corner = BOXED[1][0];
        let width = |p: f32, to: f32| bar / scale + (to - bar / scale) * p;
        let thick = width(made, 1.8 + 0.4 * self.wrong);
        let (sin, cos) = (self.turns * std::f32::consts::TAU).sin_cos();
        for (i, stroke) in plus.into_iter().enumerate() {
            let end = |j: usize| {
                let gathered = lerp(corner, BOXED[i][j], self.ticked);
                let sign = lerp(lerp(TICK[i][j], BANG[i][j], self.wrong), gathered, self.boxed);
                let (x, y) = lerp(stroke[j], sign, self.made.clamp(-0.15, 1.15));
                at + point(px((x * cos - y * sin) * grown), px((x * sin + y * cos) * grown))
            };
            // The point of the «!» is a little rounder than the end of a stroke.
            let radius = thick / 2.0 * grown * if i == 1 { 1.0 + 0.35 * self.wrong * made } else { 1.0 };
            capsule(end(0), end(1), radius, ink.opacity(left * self.shown), window);
        }
    }
}

/// How thick a bar of the «+» is, in device pixels.
pub fn thickness(scale: f32) -> f32 {
    (STROKE * scale).round()
}

/// `length`, or one more, so that `within` can stand in its very middle: both odd or both even.
pub fn alike(length: f32, within: f32) -> f32 {
    if (length - within) % 2.0 == 0.0 { length } else { length + 1.0 }
}

fn lerp(a: (f32, f32), b: (f32, f32), share: f32) -> (f32, f32) {
    (a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share)
}

/// A stroke with round ends.
fn capsule(from: Point<Pixels>, to: Point<Pixels>, radius: f32, ink: Hsla, window: &mut Window) {
    let along = to - from;
    let (x, y) = (f32::from(along.x), f32::from(along.y));
    let length = x.hypot(y);
    let (x, y) = if length > 0.01 { (x / length, y / length) } else { (1.0, 0.0) };
    let side = point(px(-y * radius), px(x * radius));
    let round = point(px(radius), px(radius));
    let mut path = PathBuilder::fill();
    path.move_to(from + side);
    path.arc_to(round, px(0.0), false, true, from - side);
    path.line_to(to - side);
    path.arc_to(round, px(0.0), false, true, to + side);
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}

fn ring(at: Point<Pixels>, radius: f32, ink: Hsla, window: &mut Window) {
    let (across, round) = (point(px(radius), px(0.0)), point(px(radius), px(radius)));
    let mut path = PathBuilder::stroke(px(1.5));
    path.move_to(at + across);
    path.arc_to(round, px(0.0), false, true, at - across);
    path.arc_to(round, px(0.0), false, true, at + across);
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}

/// The colour of the «+» while it is pressed: it sinks into its button.
pub fn plus_ink(press: f32, cx: &App) -> Hsla {
    let p = Theme::of(cx).palette;
    if p.contrast { p.on_accent } else { mix(p.on_accent, p.accent_fill, 0.25 * press.clamp(0.0, 1.0)) }
}
