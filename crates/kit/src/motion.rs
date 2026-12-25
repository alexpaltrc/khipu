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

//! How things move: named springs, a spring to keep in a view, and presence for what leaves.
//!
//! A spring goes on from where it is and as fast as it is going, so changing its mind halfway is
//! never a jump. Position and size take the lively ones; colour and opacity take a critical one, or
//! clamp what they read. A [`Spring`] asks for the next frame only while it is on its way, and with
//! Windows' animations off it is simply there.
//!
//! One element with one value can use GPUI's own `with_spring` with these same constants. Keep a
//! [`Spring`] when several things read the value, or when something has to happen at the end.

use std::time::Duration;

use gpui::{App, Instant, SpringConfig, SpringState, Styled, Window, px};

/// Critically damped, with everything closed in about four times `1 / omega` seconds.
const fn critical(omega: f32) -> SpringConfig {
    SpringConfig::new(omega * omega, 2.0 * omega, 1.0)
}

/// The highlight that glides between neighbours: a tenth of a second, and never past its mark.
pub const GLIDE: SpringConfig = critical(40.0);
/// Appearing. Leaving is always faster than arriving.
pub const ARRIVE: SpringConfig = critical(26.0);
pub const LEAVE: SpringConfig = critical(44.0);
/// A length that stretches and settles: the pill growing out of the «+».
pub const STRETCH: SpringConfig = SpringConfig::new(420.0, 30.0, 1.0);
/// A length that has to land without a tremble.
pub const SETTLE: SpringConfig = SpringConfig::new(420.0, 38.0, 1.0);
/// One colour becoming another.
pub const MELT: SpringConfig = SpringConfig::new(260.0, 32.0, 1.0);
/// One drawing becoming another: «+» into a tick.
pub const MORPH: SpringConfig = SpringConfig::new(240.0, 23.0, 1.0);
/// Let go after a press: past its size and back, once.
pub const BOUNCE: SpringConfig = SpringConfig::new(620.0, 24.0, 1.0);

/// Decelerating to a stop.
pub fn ease_out(p: f32) -> f32 {
    1.0 - (1.0 - p).powi(3)
}

/// The part of `p` between two moments, as its own 0 to 1: what a choreography is made of.
pub fn span(p: f32, from: f32, to: f32) -> f32 {
    ((p - from) / (to - from)).clamp(0.0, 1.0)
}

/// How far words and small things travel as they come.
pub(crate) const RISE: f32 = 5.0;

/// The way in of a small thing, of which `share` is there: up from just under its place.
pub fn risen<E: Styled>(el: E, share: f32) -> E {
    el.relative().top(px(RISE * (1.0 - share))).opacity(share.clamp(0.0, 1.0))
}

/// What counts as gone by in the first frame, so the first picture already shows it moving.
const FIRST: f32 = 1.0 / 120.0;
/// After a stall it goes on from where it was seen, instead of appearing at the end.
const LONGEST: f32 = 0.05;

/// The seconds to move on by, given the last frame that moved.
pub(crate) fn elapsed(last: Option<Instant>, now: Instant) -> f32 {
    last.map_or(FIRST, |last| now.duration_since(last).as_secs_f32().min(LONGEST))
}

/// A value on its way to another.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    config: SpringConfig,
    state: SpringState,
    target: f32,
    /// How near is there.
    epsilon: f32,
    last: Option<Instant>,
}

impl Spring {
    /// A share of the way, 0 to 1, at rest at `at`.
    pub const fn phase(at: f32) -> Self {
        Self { config: SETTLE, state: SpringState { position: at, velocity: 0.0 }, target: at, epsilon: 0.004, last: None }
    }

    /// A length in logical pixels, at rest at `at`.
    pub const fn length(at: f32) -> Self {
        Self { epsilon: 0.05, ..Self::phase(at) }
    }

    /// Sends it to `target`, from where it is and as fast as it is going.
    pub fn to(&mut self, target: f32, config: SpringConfig) {
        (self.target, self.config) = (target, config);
    }

    /// Puts it at `at`, still.
    pub fn jump(&mut self, at: f32) {
        self.state = SpringState { position: at, velocity: 0.0 };
        (self.target, self.last) = (at, None);
    }

    /// Pushes it, to come back to where it was.
    pub fn kick(&mut self, velocity: f32, config: SpringConfig) {
        self.state.velocity += velocity;
        self.config = config;
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn value(&self) -> f32 {
        self.state.position
    }

    /// How fast it goes, in its own unit a second.
    pub fn velocity(&self) -> f32 {
        self.state.velocity
    }

    pub fn at_rest(&self) -> bool {
        self.state.position == self.target && self.state.velocity == 0.0
    }

    /// Moves on to `now`. True while there is more to come.
    pub fn step(&mut self, now: Instant) -> bool {
        if self.at_rest() {
            self.last = None;
            return false;
        }
        self.state = self.config.step(self.state, self.target, elapsed(self.last, now));
        self.last = Some(now);
        // Very far down a list, the numbers themselves are further apart than that.
        let near = self.epsilon.max(self.target.abs() * f32::EPSILON * 4.0);
        if self.config.is_settled(self.state, self.target, near) {
            self.jump(self.target);
        }
        !self.at_rest()
    }

    /// Where it is in this frame. Called while drawing; asks for the next frame if there is more.
    pub fn frame(&mut self, window: &Window, cx: &App) -> f32 {
        if cx.reduce_motion() {
            self.jump(self.target);
        } else if self.step(cx.background_executor().now()) {
            window.request_animation_frame();
        }
        self.value()
    }
}

/// Something that comes and goes: a menu, a message, a dialog. While it leaves it keeps what it
/// shows, and lets go of it in the frame in which nothing of it is left to see.
pub struct Presence<T> {
    content: Option<T>,
    phase: Spring,
}

impl<T> Default for Presence<T> {
    fn default() -> Self {
        Self { content: None, phase: Spring::phase(0.0) }
    }
}

impl<T> Presence<T> {
    /// One that is there from the first frame: nothing is seen to come.
    pub fn of(content: T) -> Self {
        Self { content: Some(content), phase: Spring::phase(1.0) }
    }

    /// Brings it, or changes what it shows. Mid-way out, it turns round.
    pub fn show(&mut self, content: T) {
        self.content = Some(content);
        self.phase.to(1.0, ARRIVE);
    }

    pub fn hide(&mut self) {
        self.phase.to(0.0, LEAVE);
    }

    /// Whether it is meant to be there: false from the moment it starts to leave.
    pub fn is_shown(&self) -> bool {
        self.phase.target() == 1.0
    }

    /// What it shows, on its way out included.
    pub fn content(&self) -> Option<&T> {
        self.content.as_ref()
    }

    /// What to draw in this frame and how much of it is there, from 0 to 1. `None` once gone.
    pub fn frame(&mut self, window: &Window, cx: &App) -> Option<(&T, f32)> {
        let phase = self.phase.frame(window, cx);
        if self.phase.at_rest() && phase == 0.0 {
            self.content = None;
        }
        self.content.as_ref().map(|content| (content, phase.clamp(0.0, 1.0)))
    }
}

/// After the tenth, all come together: nobody waits for a long list.
const TURNS: usize = 10;
/// What is left of the wait between two of them when they go.
const HASTE: f32 = 0.4;

/// Several things that come one after another, and go from the last: the lines of a card, the
/// buttons of a pill. Any of them turns round wherever it is.
pub struct Cascade {
    items: Vec<Spring>,
    step: f32,
    shown: bool,
    /// What the first one waits, and since when. Not known until the first frame.
    delay: f32,
    since: Option<Instant>,
}

impl Cascade {
    /// With nothing there yet, and this long between each and the next.
    pub fn new(step: Duration) -> Self {
        Self { items: Vec::new(), step: step.as_secs_f32(), shown: false, delay: 0.0, since: None }
    }

    /// Brings them, the first once `delay` has gone by.
    pub fn show(&mut self, delay: Duration) {
        if !self.shown {
            (self.shown, self.delay, self.since) = (true, delay.as_secs_f32(), None);
        }
    }

    pub fn hide(&mut self) {
        if self.shown {
            (self.shown, self.delay, self.since) = (false, 0.0, None);
        }
    }

    pub fn is_shown(&self) -> bool {
        self.shown
    }

    /// Moves `count` of them on to `now`. True while there is more to come.
    pub fn step(&mut self, count: usize, now: Instant) -> bool {
        self.items.resize(count, Spring::phase(0.0));
        let waited = now.duration_since(*self.since.get_or_insert(now)).as_secs_f32();
        let (goal, config, step) = if self.shown { (1.0, ARRIVE, self.step) } else { (0.0, LEAVE, self.step * HASTE) };
        // Those that share the last turn are at the end of the list, and go first together.
        let last = count.saturating_sub(1).min(TURNS);
        let mut more = false;
        for (i, item) in self.items.iter_mut().enumerate() {
            let turn = i.min(TURNS);
            let turn = if self.shown { turn } else { last - turn };
            if item.target() != goal {
                if waited < self.delay + turn as f32 * step {
                    more = true;
                    item.step(now);
                    continue;
                }
                item.to(goal, config);
            }
            more |= item.step(now);
        }
        more
    }

    /// How much there is of each of `count` in this frame, from 0 to 1. Called while drawing; asks for
    /// the next frame if there is more.
    pub fn frame(&mut self, count: usize, window: &Window, cx: &App) -> Vec<f32> {
        if cx.reduce_motion() {
            self.items.resize(count, Spring::phase(0.0));
            self.items.iter_mut().for_each(|item| item.jump(f32::from(self.shown)));
        } else if self.step(count, cx.background_executor().now()) {
            window.request_animation_frame();
        }
        self.items.iter().map(|item| item.value().clamp(0.0, 1.0)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMED: [SpringConfig; 8] = [GLIDE, ARRIVE, LEAVE, STRETCH, SETTLE, MELT, MORPH, BOUNCE];

    fn run(spring: &mut Spring, now: &mut Instant, frames: usize) -> usize {
        (0..frames).take_while(|_| {
            *now += Duration::from_millis(5);
            spring.step(*now)
        }).count()
    }

    /// Every spring arrives exactly, within a second, and then has nothing more to ask for.
    #[test]
    fn springs_arrive_and_rest() {
        for config in NAMED {
            for mut spring in [Spring::phase(0.0), Spring::length(0.0)] {
                let mut now = Instant::now();
                spring.to(1.0, config);
                assert!(run(&mut spring, &mut now, 1000) < 200, "{config:?} takes over a second");
                assert_eq!(spring.value(), 1.0);
                assert!(spring.at_rest() && !spring.step(now));
            }
        }
    }

    /// Turned round halfway, it goes on from there: no step is longer than its speed allows.
    /// The end of a list of thousands, where two numbers that follow each other are a while apart.
    #[test]
    fn a_very_long_way_ends() {
        let (mut spring, mut now) = (Spring::length(0.0), Instant::now());
        spring.to(284_731.3, ARRIVE);
        run(&mut spring, &mut now, 3000);
        assert!(spring.at_rest());
    }

    #[test]
    fn a_change_of_mind_is_not_a_jump() {
        for config in NAMED {
            let (mut spring, mut now) = (Spring::phase(0.0), Instant::now());
            spring.to(1.0, config);
            run(&mut spring, &mut now, 8);
            let (at, speed) = (spring.value(), spring.state.velocity);
            assert!(at > 0.05 && speed > 0.0, "{config:?} has barely left");
            spring.to(0.0, config);
            now += Duration::from_millis(1);
            spring.step(now);
            assert!((spring.value() - at).abs() < 0.02, "{config:?} jumped");
        }
    }

    /// They come in order and go in the other, sooner; told to go before they have come, those that
    /// were still waiting never appear.
    #[test]
    fn a_cascade_comes_in_order_and_goes_from_the_last() {
        let mut now = Instant::now();
        let mut play = |cascade: &mut Cascade, frames: usize| {
            let ran = (0..frames).take_while(|_| {
                now += Duration::from_millis(8);
                cascade.step(4, now)
            });
            (ran.count(), cascade.items.iter().map(Spring::value).collect::<Vec<_>>())
        };
        let mut cascade = Cascade::new(Duration::from_millis(35));
        assert_eq!(play(&mut cascade, 9), (0, vec![0.0; 4]));
        cascade.show(Duration::from_millis(50));
        assert_eq!(play(&mut cascade, 5).1, [0.0; 4]);
        let (_, halfway) = play(&mut cascade, 12);
        assert!(halfway.is_sorted_by(|a, b| a > b), "{halfway:?}");
        let (arriving, there) = play(&mut cascade, 200);
        assert_eq!((there, play(&mut cascade, 1).0), (vec![1.0; 4], 0));
        cascade.hide();
        let (_, halfway) = play(&mut cascade, 5);
        assert!(halfway.is_sorted_by(|a, b| a > b), "{halfway:?}");
        let (leaving, gone) = play(&mut cascade, 200);
        assert_eq!(gone, [0.0; 4]);
        assert!(leaving + 5 < arriving + 17);
        // Turned round before the last ones had their turn.
        cascade.show(Duration::ZERO);
        play(&mut cascade, 6);
        cascade.hide();
        for _ in 0..30 {
            assert_eq!(play(&mut cascade, 1).1[3], 0.0);
        }
    }

    #[test]
    fn leaving_is_faster_than_arriving() {
        let time = |config| {
            let (mut spring, mut now) = (Spring::phase(0.0), Instant::now());
            spring.to(1.0, config);
            run(&mut spring, &mut now, 1000)
        };
        assert!(time(LEAVE) < time(ARRIVE));
    }
}
