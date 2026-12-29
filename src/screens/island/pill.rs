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

//! The body of the island: one shape on springs that is the round button of the «+», the pill of a
//! message, of what is ticked or of the folders, and every step from any of them to another. There is
//! never a second one in its place: what it is to be changes, and it goes there from where it is.
//!
//! It stands on a point at the foot of what it is in, [`FOOT`] above it, and grows from its middle.
//! Its drawing ([`super::mark`]) rides its left end.
//!
//! **Not here:** what is laid over it, and when it changes ([`super::slot`]).

use std::time::Duration;

use gpui::{App, BoxShadow, Div, Hsla, Instant, Pixels, SpringConfig, Window, black, canvas, div, point, prelude::*, px, white};
use khipu_kit::motion::{ARRIVE, LEAVE, MELT, MORPH, SETTLE, STRETCH, Spring};
use khipu_kit::{Face, Theme, mix};

use super::mark::{Drawn, Mark, Sign, alike, plus_ink, thickness};

/// The round button, and how tall the pill is, with letters of the usual size.
const PLUS: f32 = 52.0;
const PILL: f32 = 44.0;
/// From the foot of the window to the foot of the pill.
pub const FOOT: f32 = 32.0;
/// How far under its place it starts: the «+» out of the window, anything else just there.
const ENTERS: f32 = 104.0;
const RISES: f32 = 14.0;
const ENTER: SpringConfig = SpringConfig::new(180.0, 19.0, 1.0);
const WAIT: Duration = Duration::from_millis(150);
/// How much of it is seen when it starts to stretch.
const STANDS: f32 = 0.55;
/// The roundest it gets: a tall one keeps the ends of a low one.
const ROUND: f32 = 26.0;
/// From its left end to the middle of its drawing: the «+», a sign and a box.
const INSET: (f32, f32, f32) = (26.0, 24.0, 22.0);
/// How far it comes up under the pointer.
const LIFT: f32 = 1.5;

/// How much taller all of it is for larger letters. Half of it is how much rounder its ends are, and
/// how much further in what is beside them starts.
pub fn taller(cx: &App) -> f32 {
    Face::BODY.around(px(0.0), cx).into()
}

/// How large the round button is.
pub fn plus(cx: &App) -> f32 {
    PLUS + taller(cx)
}

/// How tall the pill is around one line.
pub fn pill(cx: &App) -> f32 {
    PILL + taller(cx)
}

/// What a pill is to be.
#[derive(Clone, Copy)]
pub struct Goal {
    pub width: f32,
    pub height: f32,
    pub sign: Sign,
    pub calm: bool,
    /// Whether there is room for its drawing yet.
    pub marked: bool,
}

impl Goal {
    pub fn button(cx: &App) -> Self {
        Self { width: plus(cx), height: plus(cx), sign: Sign::Plus, calm: false, marked: true }
    }
}

/// What is done to the «+».
#[derive(Clone, Copy, Default)]
pub struct Touch {
    pub hover: f32,
    pub press: f32,
    /// How much of itself it has grown.
    pub grown: f32,
}

pub struct Pill {
    width: Spring,
    height: Spring,
    /// 0 the accent of the «+», 1 the surface of a pill.
    tone: Spring,
    seen: Spring,
    /// How far under its place.
    sunk: Spring,
    /// How far over the foot its place is, and to the right of the middle.
    up: Spring,
    aside: Spring,
    lift: Spring,
    /// Since when the «+» has waited to come in, once a frame says so.
    waits: Option<Option<Instant>>,
    pub mark: Mark,
}

impl Default for Pill {
    fn default() -> Self {
        Self {
            width: Spring::length(PILL),
            height: Spring::length(PILL),
            tone: Spring::phase(1.0),
            seen: Spring::phase(0.0),
            sunk: Spring::length(RISES),
            up: Spring::length(0.0),
            aside: Spring::length(0.0),
            lift: Spring::phase(0.0),
            waits: None,
            mark: Mark::default(),
        }
    }
}

impl Pill {
    pub fn is_seen(&self) -> bool {
        self.seen.value() > 0.0
    }

    /// Whether it has as good as become what it is to be.
    pub fn has_arrived(&self) -> bool {
        self.seen.value() > 0.9 && (self.width.value() - self.width.target()).abs() < 0.1 * self.width.target()
    }

    /// Where its place is: `up` over the foot, and `aside` of the middle.
    pub fn stand(&mut self, up: f32, aside: f32) {
        if self.is_seen() {
            self.up.to(up, SETTLE);
            self.aside.to(aside, SETTLE);
        } else {
            self.up.jump(up);
            self.aside.jump(aside);
        }
    }

    pub fn raise(&mut self, on: bool) {
        self.lift.to(f32::from(on), ARRIVE);
    }

    /// Goes on towards `goal`, or towards not being there. What was not there comes from under its
    /// place: the «+» from out of the window, whole, and anything else as a small round one that
    /// stretches once it is seen, and folds before it goes.
    pub fn frame(&mut self, goal: Option<Goal>, touch: Touch, window: &Window, cx: &App) -> Option<Body> {
        let (more, low) = (taller(cx), pill(cx));
        if let Some(goal) = goal {
            let plus = goal.sign == Sign::Plus;
            if !self.is_seen() {
                let size = if plus { self::plus(cx) } else { low };
                self.width.jump(size);
                self.height.jump(size);
                self.tone.jump(f32::from(!plus));
                self.sunk.jump(if plus { ENTERS } else { RISES });
                self.seen.jump(f32::from(plus));
                self.waits = plus.then_some(None);
                self.mark = Mark::showing(goal.sign);
            }
            self.seen.to(1.0, ARRIVE);
            self.mark.turn_into(if goal.marked { goal.sign } else { Sign::Nothing });
            self.tone.to(f32::from(!plus), MELT);
            let stands = self.seen.value() >= STANDS || cx.reduce_motion();
            self.width.to(if stands { goal.width } else { low }, if goal.calm { SETTLE } else { STRETCH });
            self.height.to(if stands { goal.height } else { low }, SETTLE);
            if !plus {
                self.waits = None;
            }
            let now = cx.background_executor().now();
            match self.waits.as_mut().map(|since| now.duration_since(*since.get_or_insert(now))) {
                Some(waited) if waited < WAIT && !cx.reduce_motion() => window.request_animation_frame(),
                _ => {
                    self.waits = None;
                    self.sunk.to(0.0, if plus { ENTER } else { MORPH });
                }
            }
        } else if self.is_seen() {
            self.width.to(low, STRETCH);
            self.height.to(low, SETTLE);
            if self.width.value() < low * 1.6 || cx.reduce_motion() {
                self.seen.to(0.0, LEAVE);
                self.sunk.to(RISES, LEAVE);
            }
        }

        let seen = self.seen.frame(window, cx).clamp(0.0, 1.0);
        let width = self.width.frame(window, cx).max(low * 0.8);
        // A pill that stretches fast is a little thinner for it.
        let thinner = (self.width.velocity().abs() * 0.004).min(3.0);
        let (height, tone) = (self.height.frame(window, cx) - thinner, self.tone.frame(window, cx).clamp(0.0, 1.0));
        let lift = self.lift.frame(window, cx).clamp(0.0, 1.0);
        let grown = 1.0 + touch.grown * (1.0 - tone);
        let whole = |length: f32| if tone == 0.0 && grown == 1.0 { crisp(length, window) } else { length * grown };
        let body = Body {
            width: whole(width),
            height: whole(height),
            more,
            up: self.up.frame(window, cx) - self.sunk.frame(window, cx) + LIFT * lift - height * (grown - 1.0) / 2.0,
            aside: self.aside.frame(window, cx),
            seen,
            tone,
            lift,
            touch,
            mark: self.mark.frame(self.has_arrived(), window, cx),
        };
        (seen > 0.0).then_some(body)
    }
}

/// `length` in whole device pixels, with the bars of the «+» in its very middle.
fn crisp(length: f32, window: &Window) -> f32 {
    let scale = window.scale_factor();
    alike((length * scale).round(), thickness(scale)) / scale
}

/// The pill in one frame.
#[derive(Clone, Copy)]
pub struct Body {
    pub width: f32,
    pub height: f32,
    /// [`taller`].
    more: f32,
    up: f32,
    pub aside: f32,
    seen: f32,
    tone: f32,
    lift: f32,
    touch: Touch,
    mark: Drawn,
}

impl Body {
    /// The «+» again, coming out of the right end of this one: `out` is how much of it is.
    pub fn bud(&self, out: f32, touch: Touch, window: &Window) -> Self {
        let pill = PILL + self.more;
        let size = pill * (0.4 + 0.6 * out);
        let size = if out == 1.0 && touch.grown == 0.0 { crisp(size, window) } else { size * (1.0 + touch.grown) };
        Self {
            width: size,
            height: size,
            more: self.more,
            up: (pill - size) / 2.0,
            aside: self.aside + self.width / 2.0 - pill / 2.0 + (pill + 8.0) * out,
            seen: ((size - 18.0) / 14.0).clamp(0.0, 1.0),
            tone: 0.0,
            lift: 0.0,
            touch,
            mark: Drawn::PLUS,
        }
    }

    fn radius(&self) -> Pixels {
        px((self.height.min(self.width) / 2.0).min(ROUND + self.more / 2.0))
    }

    /// The shape and its drawing, to be laid on the point the island stands on. What is put in it is
    /// over both, and not cut.
    pub fn shape(self, cx: &App) -> Div {
        let p = Theme::of(cx).palette;
        let Touch { hover, press, .. } = self.touch;
        let round = if p.contrast { p.accent_fill } else { mix(p.accent_fill, p.window, 0.1 * hover.clamp(0.0, 1.0) + 0.1 * press.clamp(0.0, 1.0)) };
        let surface = if p.contrast { p.window } else { p.control };
        let edge = match () {
            () if p.contrast => p.text,
            () => (if p.light { black().opacity(15.0 / 255.0) } else { white().opacity(18.0 / 255.0) }).opacity(self.tone),
        };
        let mark = canvas(|_, _, _| {}, move |at, _, window, cx| {
            let width = f32::from(at.size.width);
            let y = (f32::from(at.size.height) / 2.0).min(INSET.0 - (INSET.0 - INSET.2) * self.tone + self.more / 2.0);
            let from = point(window.pixel_snap(at.left()), window.pixel_snap(at.top()));
            let middle = from + point(px((width / 2.0).min(self.mark.inset(INSET) + self.more / 2.0)), px(y));
            self.mark.paint(middle, self.tone, plus_ink(press, cx), window, cx);
        });
        div()
            .absolute()
            .left(px(self.aside - self.width / 2.0))
            .bottom(px(FOOT + self.up))
            .w(px(self.width))
            .h(px(self.height))
            .opacity(self.seen)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(self.radius())
                    .bg(p.melt(round, surface, self.tone))
                    .border_1()
                    .border_color(edge)
                    .shadow(self.shadow(&p)),
            )
            .child(mark.absolute().inset_0())
    }

    fn shadow(&self, p: &khipu_kit::Palette) -> Vec<BoxShadow> {
        if p.contrast {
            return Vec::new();
        }
        let cast = |y: f32, blur: f32, light: f32, dark: f32| {
            let ink: Hsla = black().opacity(p.by_depth(light, dark) / 255.0);
            BoxShadow::new(px(0.0), px(y), ink).blur_radius(px(blur))
        };
        let mut shadow = vec![cast(6.0, 18.0, 34.0, 90.0), cast(1.0, 3.0, 26.0, 70.0)];
        if self.lift > 0.0 {
            shadow.push(cast(10.0, 28.0, 26.0 * self.lift, 60.0 * self.lift));
        }
        shadow
    }
}
