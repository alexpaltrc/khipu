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

//! What is chosen in the launcher, put in the field it was opened over and in no other.

use super::field::{self, Focused};
use super::{BACK, still_active};
use crate::native_insert::Target;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

/// A browser can give many independent fields the same HWND. Bind the pick
/// before showing the launcher and keep COM objects on their owning thread.
pub fn bind_launcher(target: Target, revision: usize) -> Option<Sender<(String, isize)>> {
    let (ready, acknowledged) = channel();
    let (reply, pick) = channel::<(String, isize)>();
    std::thread::Builder::new().name("launcher-field".into()).spawn(move || {
        unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
        }
        let _ = guarded_pick(target, revision, ready, pick);
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }).ok()?;
    // A program still opening takes up to half a second to not answer, and then the window is
    // enough. One that hangs does not hold the interface longer than this.
    acknowledged.recv_timeout(Duration::from_millis(700)).ok()?;
    Some(reply)
}

pub(super) fn guarded_pick(
    target: Target,
    revision: usize,
    ready: Sender<()>,
    pick: Receiver<(String, isize)>,
) -> Option<()> {
    let uia = field::automation()?;
    if !still_active(revision) || Target::capture() != Some(target) {
        return None;
    }
    // A program that does not say which of its fields has the keyboard still has one window.
    // A busy one can name two in a row that are not the same: ask until it settles.
    let original = (0..5).find_map(|_| {
        let first = match Focused::now(&uia, target) {
            Focused::Secret => return Some(None),
            other => other.element(),
        };
        let settled = match (&first, Focused::now(&uia, target)) {
            (Some(first), Focused::Element(now, _)) => field::same(&uia, first, &now),
            (first, Focused::Unknown) => first.is_none(),
            _ => false,
        };
        if !settled { std::thread::sleep(Duration::from_millis(20)); }
        settled.then_some(Some(first))
    })??;
    let looks = original.as_ref().and_then(field::Looks::of);
    let valid = || (0..3).any(|_| {
        still_active(revision) && Target::capture() == Some(target) && match (&original, Focused::now(&uia, target)) {
            (_, Focused::Secret) => false,
            (Some(original), Focused::Element(now, _)) => field::same(&uia, original, &now)
                || field::gone(original) && looks.is_some() && field::Looks::of(&now) == looks,
            (None, _) => true,
            // Too busy to answer: ask again.
            (Some(_), Focused::Unknown) => {
                std::thread::sleep(Duration::from_millis(10));
                false
            }
        }
    });
    if original.is_some() && !valid() {
        return None;
    }
    ready.send(()).ok()?;
    let (value, launcher) = pick.recv().ok()?;
    if !still_active(revision) || !target.wait_for_return(launcher) {
        return None;
    }
    // The window can have the keyboard again before the page inside says so. Checked once more
    // immediately before Ctrl+V.
    let until = Instant::now() + BACK;
    while !valid() {
        if Instant::now() >= until || !still_active(revision) || target.left() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    target.insert_now(&crate::native_insert::expansion_lines(&value), &valid);
    Some(())
}
