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

//! The graphics device: Khipu takes it for its windows, keeps it warm for a while after the last one
//! closes, and lives without it the rest of the day. And it never goes on with one that is dead.
//!
//! GPUI looks for a lost device twice a second, takes five tries at making another, and panics if it
//! cannot: that already ends in `crate::crash`, which brings Khipu back in the tray. What it only
//! logs is what this file watches: a frame that could not be drawn or presented. Each one is put to
//! the test, with a frame more; if they go on failing, or a window that was just brought up draws
//! none at all, Khipu ends and comes back too. The device is always taken again before a window is.
//!
//! Invariant: nothing GPUI logs is kept or written. [`Ear`] counts, and that is all.
//!
//! **Not here:** opening and closing the windows ([`super::Shell`]).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui::{AnyWindowHandle, App, AsyncApp, Context, GraphicalEnvironment, Task, WindowingRequest};

use super::Shell;
use crate::wake::Wake;

/// How long opening a window again stays instant.
const WARM: Duration = Duration::from_secs(10 * 60);
/// How long a frame that was asked for may take. Far longer than any device takes to come back.
const FRAME: Duration = Duration::from_secs(5);
/// A failed frame is tried again this much later, and this many times.
const AGAIN: Duration = Duration::from_secs(2);
const TRIES: u32 = 3;

pub(super) type Switch = fn(&App, WindowingRequest) -> Task<gpui::Result<()>>;

pub(super) struct Lease {
    switch: Switch,
    held: bool,
    /// It is worth nothing any more: the next window takes another.
    dead: bool,
    cooling: Option<Task<()>>,
}

impl Lease {
    pub fn new(switch: Switch) -> Self {
        Self { switch, held: false, dead: false, cooling: None }
    }

    #[cfg(test)]
    pub fn is_held(&self) -> bool {
        self.held
    }
}

impl Shell {
    /// Takes the device, if it is not held already: a window opened without it would never be seen.
    pub(super) fn take_graphics(&mut self, cx: &mut Context<Self>) -> Task<gpui::Result<()>> {
        self.graphics.cooling = None;
        if self.graphics.held {
            return Task::ready(Ok(()));
        }
        self.graphics.held = true;
        self.graphics.dead = false;
        let taken = (self.graphics.switch)(cx, WindowingRequest::Windowed(GraphicalEnvironment::detect()));
        cx.spawn(async move |shell, cx| {
            let taken = taken.await;
            if taken.is_err() {
                let _ = shell.update(cx, |shell, _| shell.graphics.held = false);
            }
            taken
        })
    }

    /// Lets go of it in a while, if no window opens until then.
    pub(super) fn cool_graphics(&mut self, cx: &mut Context<Self>) {
        if !self.graphics.held || !cx.windows().is_empty() {
            return;
        }
        let warm = if self.graphics.dead { Duration::ZERO } else { WARM };
        self.graphics.cooling = Some(cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(warm).await;
            let _ = shell.update(cx, |shell, cx| {
                if cx.windows().is_empty() {
                    (shell.graphics.switch)(cx, WindowingRequest::Headless).detach();
                    shell.graphics.held = false;
                }
            });
        }));
    }

    /// Frames are failing: whether they still do is tried with a few more.
    pub(super) fn hear_failures(&mut self, cx: &mut Context<Self>) {
        let failed = FAILED.load(Ordering::Relaxed);
        if failed == self.failures || self.doubting.as_ref().is_some_and(|doubt| !doubt.is_ready()) {
            return;
        }
        self.failures = failed;
        self.doubting = Some(cx.spawn(async move |shell, cx| {
            for _ in 0..TRIES {
                let before = FAILED.load(Ordering::Relaxed);
                cx.background_executor().timer(AGAIN).await;
                cx.update(|cx| cx.refresh_windows());
                cx.background_executor().timer(AGAIN).await;
                let now = FAILED.load(Ordering::Relaxed);
                let _ = shell.update(cx, |shell, _| shell.failures = now);
                if now == before {
                    return;
                }
            }
            let _ = shell.update(cx, |shell, cx| shell.give_up(cx));
        }));
    }

    /// `window` was just brought up: it has to draw. Asked twice, so that a computer that slept in
    /// between is not taken for a dead one.
    pub(super) fn expect_frame(&mut self, window: AnyWindowHandle, cx: &mut Context<Self>) {
        self.expecting = Some(cx.spawn(async move |shell, cx| {
            if draws(window, cx).await || draws(window, cx).await {
                return;
            }
            let _ = shell.update(cx, |shell, cx| shell.give_up(cx));
        }));
    }

    /// It does not draw. Khipu starts again; and if that has been no use, it goes on expanding
    /// without a window, and says so.
    fn give_up(&mut self, cx: &mut Context<Self>) {
        (self.outside.start_again)();
        self.graphics.dead = true;
        for window in cx.windows() {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
        self.say_no_window(cx);
    }

    /// No window at all, as on a machine whose graphics driver is broken: said, not swallowed.
    pub(super) fn say_no_window(&self, cx: &App) {
        (self.outside.say)(self.khipu.model.read(cx).t().window_failed);
    }
}

/// Whether `window` draws a frame in time. One that is closed or not in front owes nobody a frame.
async fn draws(window: AnyWindowHandle, cx: &mut AsyncApp) -> bool {
    let drawn = std::rc::Rc::new(std::cell::Cell::new(false));
    let told = drawn.clone();
    let asked = window.update(cx, |_, window, _| {
        window.refresh();
        window.on_next_frame(move |_, _| told.set(true));
    });
    if asked.is_err() {
        return true;
    }
    cx.background_executor().timer(FRAME).await;
    drawn.get() || !window.update(cx, |_, window, _| window.is_window_active()).unwrap_or(false)
}

static FAILED: AtomicU64 = AtomicU64::new(0);
static EAR: OnceLock<Ear> = OnceLock::new();

/// Hears GPUI say that a frame failed, which it says nowhere else.
struct Ear(Wake);

pub(super) fn listen(wake: Wake) {
    if log::set_logger(EAR.get_or_init(|| Ear(wake))).is_ok() {
        log::set_max_level(log::LevelFilter::Error);
    }
}

/// Where a failed frame is logged from: the renderer, and the window that asks it to draw.
fn is_a_frame(target: &str) -> bool {
    target.starts_with("gpui_renderer_d3d11") || target == "gpui_platform_windows::window"
}

impl log::Log for Ear {
    fn enabled(&self, about: &log::Metadata) -> bool {
        about.level() == log::Level::Error && is_a_frame(about.target())
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            FAILED.fetch_add(1, Ordering::Relaxed);
            self.0.wake();
        }
    }

    fn flush(&self) {}
}

#[cfg(test)]
pub(super) fn fail_a_frame() {
    FAILED.fetch_add(1, Ordering::Relaxed);
}
