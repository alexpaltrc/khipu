//! The two ways things move besides the highlight: a value on its way to another along a curve, and
//! a list following the wheel.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{App, HitboxBehavior, IntoElement, Pixels, ScrollDelta, ScrollHandle, ScrollEvent, Styled, Window, canvas, point, px};

pub fn cubic_out(p: f32) -> f32 {
    1.0 - (1.0 - p).powi(3)
}

/// Goes past its mark by `s` and settles: how the «+» arrives and springs back.
pub fn back_out(p: f32, s: f32) -> f32 {
    let q = p - 1.0;
    1.0 + (s + 1.0) * q.powi(3) + s * q * q
}

#[derive(Clone, Copy)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    delay: f32,
    secs: f32,
    ease: fn(f32) -> f32,
}

impl Tween {
    pub fn rest(at: f32) -> Self {
        Self { from: at, to: at, start: Instant::now(), delay: 0.0, secs: 0.0, ease: cubic_out }
    }

    /// From wherever it is now, so changing its mind halfway is never a jump.
    pub fn go(&mut self, to: f32, secs: f32, ease: fn(f32) -> f32) {
        if self.to != to {
            *self = Self { from: self.now(), to, start: Instant::now(), delay: 0.0, secs, ease };
        }
    }

    pub fn after(mut self, delay: f32) -> Self {
        self.delay = delay;
        self
    }

    fn progress(&self) -> f32 {
        if self.secs == 0.0 { 1.0 } else { ((self.start.elapsed().as_secs_f32() - self.delay) / self.secs).clamp(0.0, 1.0) }
    }

    pub fn now(&self) -> f32 {
        self.from + (self.to - self.from) * (self.ease)(self.progress())
    }

    /// Where it is, asking for another frame while there is more to come.
    pub fn show(&self, window: &Window, cx: &App) -> f32 {
        if cx.reduce_motion() {
            return self.to;
        }
        if self.progress() < 1.0 {
            window.request_animation_frame();
        }
        self.now()
    }
}

/// What one line of the wheel moves the list. Windows' three lines a notch come to about one row.
const LINE: f32 = 24.0;
const OMEGA: f32 = 26.0;

#[derive(Default)]
struct Roll {
    target: Option<f32>,
    speed: f32,
    last: Option<Instant>,
}

/// Makes a list glide to where the wheel sent it instead of jumping there. More of the wheel moves
/// the destination and keeps the speed. A touchpad already sends its own small steps and inertia,
/// so those are left alone.
#[derive(Clone, Default)]
pub struct Wheel(Rc<RefCell<Roll>>);

impl Wheel {
    /// Moves the list on by one frame. Called before the list is laid out.
    pub fn step(&self, list: &ScrollHandle, window: &Window) {
        let mut roll = self.0.borrow_mut();
        let Some(target) = roll.target else { return };
        // The list may have become shorter on the way.
        let target = target.clamp(-f32::from(list.max_offset().y), 0.0);
        roll.target = Some(target);
        let now = Instant::now();
        let dt = roll.last.map_or(1.0 / 200.0, |last| now.duration_since(last).as_secs_f32().min(0.05));
        roll.last = Some(now);
        let at = list.offset();
        let x = f32::from(at.y) - target;
        let decay = (-OMEGA * dt).exp();
        let b = roll.speed + OMEGA * x;
        let left = (x + b * dt) * decay;
        roll.speed = (roll.speed - OMEGA * b * dt) * decay;
        if left.abs() < 0.3 && roll.speed.abs() < 8.0 {
            list.set_offset(point(at.x, px(target)));
            *roll = Roll::default();
        } else {
            list.set_offset(point(at.x, px(target + left)));
            window.request_animation_frame();
        }
    }

    pub fn stop(&self) {
        *self.0.borrow_mut() = Roll::default();
    }

    /// Listens for the wheel over the list it is laid across, before the list does.
    pub fn listen(&self, list: &ScrollHandle) -> impl IntoElement + use<> {
        let (roll, list) = (self.0.clone(), list.clone());
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                let view = window.current_view();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    let ScrollDelta::Lines(lines) = event.delta else { return };
                    if !phase.capture() || !hitbox.should_handle_scroll(window) || cx.reduce_motion() || lines.y == 0.0 {
                        return;
                    }
                    let most: Pixels = list.max_offset().y;
                    let mut roll = roll.borrow_mut();
                    let from = roll.target.unwrap_or_else(|| list.offset().y.into());
                    roll.target = Some((from + lines.y * LINE).clamp(-f32::from(most), 0.0));
                    cx.notify(view);
                    cx.stop_propagation();
                });
            },
        )
        .absolute()
        .inset_0()
    }
}
