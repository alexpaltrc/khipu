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

//! A low-level hook that may have been dropped, set again.
//!
//! Windows silently drops one whose thread was once too slow to answer (a computer waking up, a
//! processor at its limit), and says nothing. There is no asking whether it is still there, so it is
//! set again when that costs nothing: as the person moves between windows, once a minute at most
//! ([`Hook::is_old`]), and when the computer wakes up or the session is unlocked. Never by a timer.
//!
//! **Not here:** what each hook does (`typing_watch/keyboard.rs`, `hotkey.rs`), nor hearing that the
//! computer woke up (`sysevents.rs`).

use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::{HHOOK, HOOKPROC, SetWindowsHookExW, UnhookWindowsHookEx, WINDOWS_HOOK_ID};

const OLD: Duration = Duration::from_secs(60);

/// A hook of the thread that owns this, or none.
pub struct Hook<H = HHOOK>(Option<(H, Instant)>);

impl<H> Default for Hook<H> {
    fn default() -> Self {
        Self::none()
    }
}

impl<H> Hook<H> {
    pub const fn none() -> Self {
        Self(None)
    }

    pub fn is_set(&self) -> bool {
        self.0.is_some()
    }

    pub fn is_old(&self, now: Instant) -> bool {
        self.0.as_ref().is_some_and(|(_, since)| now.saturating_duration_since(*since) >= OLD)
    }

    /// The new one goes in before the old one goes out, so nothing passes unseen in between; and
    /// nothing is seen twice, as Windows calls them on this thread, which is busy here. If it cannot
    /// be set, the old one stays.
    fn replace(&mut self, now: Instant, set: impl FnOnce() -> Option<H>, unset: impl FnOnce(H)) {
        if let Some(new) = set()
            && let Some((old, _)) = self.0.replace((new, now))
        {
            unset(old);
        }
    }
}

impl Hook {
    /// Sets it, or sets it again.
    pub fn set(&mut self, id: WINDOWS_HOOK_ID, called: HOOKPROC) {
        let module = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None) }.ok();
        self.replace(Instant::now(), || unsafe { SetWindowsHookExW(id, called, module.map(Into::into), 0) }.ok(), unhook);
    }

    pub fn unset(&mut self) {
        if let Some((hook, _)) = self.0.take() {
            unhook(hook);
        }
    }
}

fn unhook(hook: HHOOK) {
    let _ = unsafe { UnhookWindowsHookEx(hook) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_hook_is_old_after_a_minute_and_new_again_once_set() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut hook = Hook::none();
        assert!(!hook.is_old(after(500)), "one that nobody wants is never set");
        hook.replace(start, || Some(1), |_| {});
        assert!(!hook.is_old(after(59)));
        assert!(hook.is_old(after(60)));
        hook.replace(after(60), || Some(2), |_| {});
        assert!(!hook.is_old(after(119)));
        assert!(hook.is_old(after(120)));
    }

    #[test]
    fn the_new_one_is_in_before_the_old_one_is_out() {
        let steps = RefCell::new(Vec::new());
        let mut hook = Hook::none();
        for id in [1, 2] {
            hook.replace(Instant::now(), || { steps.borrow_mut().push(("in", id)); Some(id) }, |old| steps.borrow_mut().push(("out", old)));
        }
        assert_eq!(steps.into_inner(), [("in", 1), ("in", 2), ("out", 1)]);
    }

    #[test]
    fn one_that_cannot_be_set_leaves_the_old_one_and_is_tried_again() {
        let start = Instant::now();
        let mut hook = Hook::none();
        hook.replace(start, || Some(1), |_| {});
        let later = start + OLD;
        hook.replace(later, || None, |_| panic!("the old one went out"));
        assert!(hook.is_set() && hook.is_old(later));
    }
}
