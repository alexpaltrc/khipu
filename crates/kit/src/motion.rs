//! How things move: named springs, a spring to keep in a view, and presence for what leaves.
//!
//! A spring goes on from where it is and as fast as it is going, so changing its mind halfway is
//! never a jump. Position and size take the lively ones; colour and opacity take a critical one, or
//! clamp what they read. A [`Spring`] asks for the next frame only while it is on its way, and with
//! Windows' animations off it is simply there.
//!
//! One element with one value can use GPUI's own `with_spring` with these same constants. Keep a
//! [`Spring`] when several things read the value, or when something has to happen at the end.

use gpui::{App, Instant, SpringConfig, SpringState, Window};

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

/// Goes past its mark by an amount that grows with `s`, and settles.
pub fn ease_out_back(p: f32, s: f32) -> f32 {
    let q = p - 1.0;
    1.0 + (s + 1.0) * q.powi(3) + s * q * q
}

/// The part of `p` between two moments, as its own 0 to 1: what a choreography is made of.
pub fn span(p: f32, from: f32, to: f32) -> f32 {
    ((p - from) / (to - from)).clamp(0.0, 1.0)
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
        if self.config.is_settled(self.state, self.target, self.epsilon) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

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
