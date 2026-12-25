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

//! One Khipu at a time, and what a second one does: it asks the first to show itself, and goes.
//!
//! The place is a mutex named per Windows session, not per folder: a copy started from another
//! folder is still a second copy, and two tray icons for one program is what is being prevented.
//! Khipu Dev has a place of its own (`crate::coexist`), and owns it, so that the everyday copy
//! learns the moment it closes.
//!
//! Invariant: whoever is refused the place writes nothing and starts nothing. And whoever has it can be
//! asked from that moment, long before it is ready to answer: the event waits, already set.
//!
//! Not here: what the two copies do about each other (`crate::coexist`), and what showing itself
//! means (`crate::shell`).

use crate::wake::Wake;
use crate::{coexist, install, wide};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::PCWSTR;

/// What came of asking Windows for the place.
pub enum Claim {
    /// Ours for as long as the program runs. Nothing lets go of it: ending does.
    Ours,
    Taken,
    /// Windows would not say, most often because the other copy was opened as administrator, and
    /// its mutex refuses an ordinary one. Starting beside it is a nuisance that explains itself;
    /// not starting, with nothing on screen to say why, is worse.
    Unknown,
}

/// How long one started by a crash waits for the one that crashed to be gone.
const HANDOVER: Duration = Duration::from_secs(10);

pub fn claim(after_crash: bool) -> Claim {
    let dev = install::is_dev();
    let name = if dev { coexist::DEV_INSTANCE } else { coexist::INSTANCE };
    claim_as(name, signal_name(), dev, if after_crash { HANDOVER } else { Duration::ZERO })
}

fn claim_as(name: &str, signal: &str, owned: bool, patience: Duration) -> Claim {
    let name = wide(name);
    let until = Instant::now() + patience;
    loop {
        // Nothing comes between the two calls: the thread's last error is still this one's.
        let Ok(place) = (unsafe { CreateMutexW(None, owned, PCWSTR(name.as_ptr())) }) else { return Claim::Unknown };
        if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            // Kept open for as long as the program runs, for [`listen`] to find what was asked.
            let _ = signal_as(signal);
            return Claim::Ours;
        }
        let _ = unsafe { CloseHandle(place) };
        if Instant::now() >= until {
            return Claim::Taken;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn signal_name() -> &'static str {
    if install::is_dev() { "Local\\Khipu-Dev-ShowYourself-9f3d2b7a" } else { "Local\\Khipu-ShowYourself-9f3d2b7a" }
}

/// Asks the copy that has the place to show its window. `false` when it does not know how, as none
/// before 0.0.13 did.
pub fn ask_to_show() -> bool {
    ask(signal_name())
}

fn ask(name: &str) -> bool {
    let name = wide(name);
    let Ok(signal) = (unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(name.as_ptr())) }) else { return false };
    unsafe {
        // Whoever double-clicked did it here, so the right to come to the front is ours to give.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let asked = SetEvent(signal).is_ok();
        let _ = CloseHandle(signal);
        asked
    }
}

/// Whether another copy has asked this one to show itself.
#[derive(Default)]
pub struct Asked(Arc<AtomicBool>);

impl Asked {
    pub fn take(&self) -> bool {
        self.0.swap(false, Ordering::AcqRel)
    }
}

/// Listens from here on, in a thread that costs nothing until somebody asks.
pub fn listen(wake: Wake) -> Asked {
    listen_as(signal_name(), wake)
}

/// The event by which it is asked, made or found. It stays set until somebody waits for it.
fn signal_as(name: &str) -> windows::core::Result<HANDLE> {
    let name = wide(name);
    unsafe { CreateEventW(None, false, false, PCWSTR(name.as_ptr())) }
}

fn listen_as(name: &str, wake: Wake) -> Asked {
    let asked = Asked::default();
    let Ok(signal) = signal_as(name) else { return asked };
    let (signal, told) = (signal.0 as usize, asked.0.clone());
    let _ = std::thread::Builder::new().name("show-yourself".into()).spawn(move || {
        while unsafe { WaitForSingleObject(HANDLE(signal as _), INFINITE) } == WAIT_OBJECT_0 {
            told.store(true, Ordering::Release);
            wake.wake();
        }
    });
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_copy_is_refused_and_one_after_a_crash_waits() {
        const PLACE: &str = "Local\\Khipu-Test-Instance-claim";
        let name = wide(PLACE);
        let first = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) }.unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(claim_as(PLACE, "Local\\Khipu-Test-Instance-signal", false, Duration::ZERO), Claim::Taken));
        let first = first.0 as usize;
        std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(Duration::from_millis(150));
                // What the end of a process does.
                let _ = unsafe { CloseHandle(HANDLE(first as _)) };
            });
            assert!(matches!(claim_as(PLACE, "Local\\Khipu-Test-Instance-signal", false, Duration::from_secs(10)), Claim::Ours));
        });
    }

    #[test]
    fn a_copy_still_starting_hears_who_came_meanwhile() {
        const SIGNAL: &str = "Local\\Khipu-Test-StillStarting";
        assert!(matches!(claim_as("Local\\Khipu-Test-Instance-starting", SIGNAL, false, Duration::ZERO), Claim::Ours));
        assert!(ask(SIGNAL), "it has the place, so it can be asked");
        let (send, woken) = std::sync::mpsc::channel();
        let asked = listen_as(SIGNAL, Wake::new(move || { let _ = send.send(()); }));
        assert!(woken.recv_timeout(Duration::from_secs(10)).is_ok() && asked.take());
    }

    #[test]
    fn the_first_copy_hears_the_second() {
        const SIGNAL: &str = "Local\\Khipu-Test-ShowYourself";
        assert!(!ask(SIGNAL), "nobody is there");
        let (send, woken) = std::sync::mpsc::channel();
        let asked = listen_as(SIGNAL, Wake::new(move || { let _ = send.send(()); }));
        assert!(!asked.take());
        assert!(ask(SIGNAL));
        assert!(woken.recv_timeout(Duration::from_secs(10)).is_ok());
        assert!(asked.take() && !asked.take());
    }
}
