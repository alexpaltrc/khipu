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

//! Khipu and Khipu Dev open at once: while Dev is open, the everyday copy steps aside — it types
//! nothing and leaves the launcher's shortcut free — and it comes back on its own when Dev closes.
//!
//! Each copy holds its own instance mutex ([`INSTANCE`] and [`DEV_INSTANCE`]). Everything else is
//! named objects in the session, so no copy needs to know where the other is installed:
//!
//! - The everyday copy creates [`STEPS_ASIDE`], which says it knows how to step aside. 0.0.11 did
//!   not, so Dev still refuses to open beside it: two engines would expand every trigger twice.
//! - Dev owns its mutex for its whole life and, once it holds it, sets [`DEV_STARTED`].
//! - The everyday copy waits on that event in one thread. When Dev's mutex exists it steps aside,
//!   sets [`ASIDE`] so Dev knows the shortcut is free, and waits on Dev's mutex: Windows hands it
//!   over the moment Dev's process ends, however it ends. Then it lets go of it and comes back.
//!
//! Nothing here reads or sends anything typed; the two copies never share data. What does **not**
//! go here: what stepping aside means for typing (`crate::typing_watch::set_yielded`) and for the
//! shortcut (`crate::hotkey::step_aside`).

use crate::wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, OpenMutexW, ReleaseMutex, ResetEvent,
    SYNCHRONIZATION_SYNCHRONIZE, SetEvent, WaitForSingleObject,
};

/// The everyday copy's instance mutex: the Store's and the portable one's, as every version had it.
pub const INSTANCE: &str = "Local\\Khipu-SingleInstance-9f3d2b7a";
/// Khipu Dev's own, owned by it for as long as it runs.
pub const DEV_INSTANCE: &str = "Local\\Khipu-Dev-SingleInstance-9f3d2b7a";

/// Every name the two copies meet at. Only the tests use others, so they never meet a real copy.
struct Names {
    instance: &'static str,
    dev_instance: &'static str,
    steps_aside: &'static str,
    dev_started: &'static str,
    aside: &'static str,
}

const NAMES: Names = Names {
    instance: INSTANCE,
    dev_instance: DEV_INSTANCE,
    steps_aside: "Local\\Khipu-StepsAsideForDev",
    dev_started: "Local\\Khipu-DevStarted",
    aside: "Local\\Khipu-AsideForDev",
};

/// How long Dev waits for the everyday copy to let go of the shortcut. It takes milliseconds; this
/// only bounds a copy that is stuck.
const ASIDE_WAIT_MS: u32 = 2000;

fn exists(name: &str) -> bool {
    let name = wide(name);
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(name.as_ptr())) } {
        Ok(handle) => {
            let _ = unsafe { CloseHandle(handle) };
            true
        }
        Err(_) => false,
    }
}

/// Dev, once it owns its mutex. False when an everyday copy is open that cannot step aside.
pub fn dev_arrives() -> bool {
    arrive(&NAMES)
}

fn arrive(names: &Names) -> bool {
    if exists(names.instance) && !exists(names.steps_aside) {
        return false;
    }
    let started = wide(names.dev_started);
    let aside = wide(names.aside);
    unsafe {
        if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(started.as_ptr())) {
            let _ = SetEvent(event);
            let _ = CloseHandle(event);
        }
        if exists(names.steps_aside)
            && let Ok(event) = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(aside.as_ptr()))
        {
            WaitForSingleObject(event, ASIDE_WAIT_MS);
            let _ = CloseHandle(event);
        }
    }
    true
}

/// The everyday copy, once it holds its own mutex: from now on, steps aside whenever Dev is open.
/// If any of it cannot be set up the copy simply never steps aside, which is how 0.0.11 behaved.
pub fn watch_for_dev() {
    watch(&NAMES, |aside| {
        crate::typing_watch::set_yielded(aside);
        crate::hotkey::step_aside(aside);
        if aside {
            crate::hotkey::wait_released();
        }
    });
}

fn watch(names: &'static Names, step_aside: impl Fn(bool) + Send + 'static) {
    let (started, aside, marker) = (wide(names.dev_started), wide(names.aside), wide(names.steps_aside));
    let (Ok(started), Ok(aside)) = (unsafe { CreateEventW(None, false, false, PCWSTR(started.as_ptr())) },
        unsafe { CreateEventW(None, true, false, PCWSTR(aside.as_ptr())) }) else { return };
    // Announced last, once everything Dev will look for exists. Held for the life of the process.
    if unsafe { CreateMutexW(None, false, PCWSTR(marker.as_ptr())) }.is_err() {
        return;
    }
    let (started, aside) = (started.0 as usize, aside.0 as usize);
    let _ = std::thread::Builder::new().name("dev-watch".into()).spawn(move || {
        let (started, aside) = (HANDLE(started as _), HANDLE(aside as _));
        let dev = wide(names.dev_instance);
        loop {
            if let Ok(mutex) = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(dev.as_ptr())) } {
                step_aside(true);
                unsafe {
                    let _ = SetEvent(aside);
                    let won = WaitForSingleObject(mutex, INFINITE);
                    let _ = ResetEvent(aside);
                    // Ours now that Dev is gone: let go at once, or the next Dev would find it
                    // taken and think it was already open.
                    if won == WAIT_OBJECT_0 || won == WAIT_ABANDONED {
                        let _ = ReleaseMutex(mutex);
                    }
                    let _ = CloseHandle(mutex);
                }
                step_aside(false);
                continue;
            }
            if unsafe { WaitForSingleObject(started, INFINITE) } != WAIT_OBJECT_0 {
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    /// A Dev that owns its mutex on a thread of its own, and ends without letting go, the way a
    /// process that exits does.
    fn dev(names: &'static Names) -> (mpsc::Sender<()>, std::thread::JoinHandle<bool>) {
        let (quit, wait) = mpsc::channel();
        let (ready, owned) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let name = wide(names.dev_instance);
            let mutex = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) }.unwrap();
            let arrived = arrive(names);
            ready.send(()).unwrap();
            let _ = wait.recv();
            // What a process's exit does: its handle closes, and the mutex is left abandoned.
            unsafe { CloseHandle(mutex) }.unwrap();
            arrived
        });
        owned.recv().unwrap();
        (quit, thread)
    }

    fn settle(log: &Arc<Mutex<Vec<bool>>>, len: usize) -> Vec<bool> {
        for _ in 0..200 {
            if log.lock().unwrap().len() >= len { break }
            std::thread::sleep(Duration::from_millis(5));
        }
        log.lock().unwrap().clone()
    }

    /// Dev opening steps the everyday copy aside before Dev goes on; Dev closing, however it
    /// closes, brings it back; and the same happens the next time, with Dev able to open again.
    #[test]
    fn the_everyday_copy_steps_aside_while_dev_is_open_and_comes_back() {
        static TEST: Names = Names {
            instance: "Local\\Khipu-Test-Instance-coexist",
            dev_instance: "Local\\Khipu-Test-Dev-coexist",
            steps_aside: "Local\\Khipu-Test-StepsAside-coexist",
            dev_started: "Local\\Khipu-Test-DevStarted-coexist",
            aside: "Local\\Khipu-Test-Aside-coexist",
        };
        let name = wide(TEST.instance);
        let _everyday = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }.unwrap();
        let log = Arc::new(Mutex::new(Vec::new()));
        let seen = log.clone();
        watch(&TEST, move |aside| seen.lock().unwrap().push(aside));
        for round in 1..=2 {
            let (quit, thread) = dev(&TEST);
            // Already aside when Dev's start-up returns: it waited for that.
            assert_eq!(*log.lock().unwrap().last().unwrap(), true, "round {round}");
            drop(quit);
            assert!(thread.join().unwrap());
            assert_eq!(settle(&log, round * 2).last(), Some(&false), "round {round}");
        }
        assert_eq!(*log.lock().unwrap(), [true, false, true, false]);
    }

    /// An everyday copy that cannot step aside (0.0.11) keeps Dev from opening.
    #[test]
    fn dev_stays_closed_beside_a_copy_that_cannot_step_aside() {
        static OLD: Names = Names {
            instance: "Local\\Khipu-Test-Instance-old",
            dev_instance: "Local\\Khipu-Test-Dev-old",
            steps_aside: "Local\\Khipu-Test-StepsAside-old",
            dev_started: "Local\\Khipu-Test-DevStarted-old",
            aside: "Local\\Khipu-Test-Aside-old",
        };
        assert!(arrive(&OLD), "nothing open: Dev opens");
        let name = wide(OLD.instance);
        let _old = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }.unwrap();
        assert!(!arrive(&OLD));
    }
}