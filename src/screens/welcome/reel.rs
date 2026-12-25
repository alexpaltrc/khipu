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

//! The clock of a demonstration that goes round and round.
//!
//! It asks for a frame only while something moves. Between two letters, two blinks or two scenes it
//! sleeps, and while another window is in front it stands still: a welcome left open behind costs
//! nothing, and goes on from where it was.
//!
//! **Not here:** what there is to see at each moment ([`super::demo`], [`super::gesture`]).

use std::time::{Duration, Instant};

use gpui::{Context, Task, Window};

#[derive(Default)]
pub struct Reel {
    at: f32,
    /// The last time it was looked at, unless it was standing still.
    seen: Option<Instant>,
    wake: Option<Task<()>>,
}

impl Reel {
    /// How many seconds it has been going. `rest` says how long nothing will move from a moment on,
    /// and `None` while something does. Called while drawing.
    pub fn frame<V: 'static>(&mut self, rest: impl Fn(f32) -> Option<f32>, window: &Window, cx: &mut Context<V>) -> f32 {
        self.wake = None;
        if !window.is_window_active() {
            self.seen = None;
            return self.at;
        }
        let now = cx.background_executor().now();
        self.at += self.seen.map_or(0.0, |seen| now.duration_since(seen).as_secs_f32());
        self.seen = Some(now);
        match rest(self.at) {
            None => window.request_animation_frame(),
            Some(wait) => {
                self.wake = Some(cx.spawn(async move |view, cx| {
                    // A moment over, or it would be woken just before there is something new.
                    cx.background_executor().timer(Duration::from_secs_f32(wait + 0.001)).await;
                    let _ = view.update(cx, |_, cx| cx.notify());
                }));
            }
        }
        self.at
    }
}

/// Starting and stopping softly, for what is carried by a hand.
pub fn ease_in_out(p: f32) -> f32 {
    if p < 0.5 { 4.0 * p.powi(3) } else { 1.0 - (2.0 - 2.0 * p).powi(3) / 2.0 }
}
