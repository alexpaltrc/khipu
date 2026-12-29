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

//! The questions of an expansion that was typed: handed to the interface, waited for, and the answer
//! put where the trigger was, if it is still there.
//!
//! **Not here:** drawing them (the launcher does).

use super::field::{self, Way, Written};
use super::keyboard::{self, Hold};
use super::{BACK, STATS, still_active, with_separator};
use crate::native_insert::Target;
use crate::wake::Wake;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::UI::Accessibility::IUIAutomation;

/// Only the form crosses threads. The worker retains the original UIA element and caret.
pub struct Questions {
    pub target: crate::native_insert::Target,
    pub spec: crate::yaml::form::FormSpec,
    pub title: String,
    pub reply: Sender<(String, isize)>,
    pub revision: usize,
    /// What is typed until they are on screen is for them.
    pub hold: Hold,
    taken: Arc<Mutex<Taken>>,
}

/// Whether anybody is asking them yet. The worker does not wait for ever for a window that never
/// comes up, and a window does not come up for a worker that stopped waiting.
#[derive(Clone, Copy, PartialEq)]
enum Taken {
    NotYet,
    Asked,
    TooLate,
}

/// The first to say what became of them settles it. Returns whether it was `what`.
fn settle(taken: &Mutex<Taken>, what: Taken) -> bool {
    let mut taken = taken.lock().unwrap_or_else(|p| p.into_inner());
    if *taken == Taken::NotYet {
        *taken = what;
    }
    *taken == what
}

impl Questions {
    /// Called as they are about to be shown: `false` when nobody is waiting for them any more.
    pub fn take(&self) -> bool {
        still_active(self.revision) && !self.target.left() && settle(&self.taken, Taken::Asked)
    }
}

/// How long the questions have to show up.
const SHOW_UP: Duration = Duration::from_secs(5);
/// How often a wait looks at whether it still makes sense.
const LOOK_AGAIN: Duration = Duration::from_millis(500);

/// The answer, however long the person takes over it once the questions are up. Closing them drops
/// the sender, and a pause or a change to the library ends the wait too.
fn answer(receive: &Receiver<(String, isize)>, taken: &Mutex<Taken>, active: &dyn Fn() -> bool, show_up: Duration) -> Option<(String, isize)> {
    use std::sync::mpsc::RecvTimeoutError;
    let until = Instant::now() + show_up;
    loop {
        match receive.recv_timeout(LOOK_AGAIN.min(show_up)) {
            Ok(answered) => return Some(answered),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) if !active() => return None,
            Err(RecvTimeoutError::Timeout) if Instant::now() >= until && settle(taken, Taken::TooLate) => return None,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// While it lives, what is typed is not for the field that was asked about.
struct Muted;

impl Muted {
    fn begin() -> Self {
        keyboard::mute(true);
        Self
    }
}

impl Drop for Muted {
    fn drop(&mut self) {
        keyboard::mute(false);
    }
}

pub(super) struct Prompts {
    pub(super) wake: Wake,
    pub(super) send: Sender<Questions>,
}

impl Prompts {
    /// Hands the questions to the interface and waits. No answers ever go to the ordinary paste path.
    fn ask(&self, target: Target, spec: crate::yaml::form::FormSpec, title: String, revision: usize, hold: Hold) -> Option<(String, isize)> {
        let _muted = Muted::begin();
        let (reply, receive) = channel();
        let taken = Arc::new(Mutex::new(Taken::NotYet));
        self.send.send(Questions { target, spec, title, reply, revision, hold, taken: taken.clone() }).ok()?;
        self.wake.wake();
        answer(&receive, &taken, &|| still_active(revision), SHOW_UP)
    }

    /// Asks, and waits for the window to have the keyboard again once there is an answer.
    pub(super) fn resolve(&self, entry: &crate::yaml::model::SimpleMatch, revision: usize, place: field::Place, uia: &IUIAutomation, hold: Hold) -> Option<(String, field::Place)> {
        let spec = crate::native_insert::form(entry)?;
        let target = place.target;
        let active = || still_active(revision);
        if !active() {
            return None;
        }
        // A page that builds its field again with every letter may have done so since.
        #[allow(clippy::result_large_err)] // See `Place::again`.
        let place = if place.current(uia) { place } else {
            (0..10).try_fold(place, |place, _| match place.again(uia, &active) {
                Ok(found) => Err(Some(found)),
                Err(_) if !active() || target.left() => Err(None),
                Err(same) => { std::thread::sleep(Duration::from_millis(10)); Ok(same) }
            }).err()??
        };
        let bookmark = match &place.way {
            Way::Classic(position, _) => Some(position.bookmark(target)?),
            _ => None,
        };
        let title = entry.label.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| entry.trigger.clone());
        let (value, launcher) = self.ask(target, spec, title, revision, hold)?;
        if !still_active(revision) || !target.wait_for_return(launcher) {
            return None;
        }
        if let Some(bookmark) = bookmark {
            bookmark.restore(target)?;
        }
        Some((value, place))
    }
}

pub(super) fn ask(uia: &IUIAutomation, prompts: &Prompts, entry: &crate::yaml::model::SimpleMatch, revision: usize, place: field::Place, separator: Option<char>, hold: Hold) {
    let Some((value, place)) = prompts.resolve(entry, revision, place, uia, hold) else { return };
    STATS.wrote(put_answer(uia, &with_separator(&value, separator), place, revision));
}

/// Finds the trigger again where it was, and only then puts the answer there.
pub(super) fn put_answer(uia: &IUIAutomation, value: &str, mut place: field::Place, revision: usize) -> Written {
    'once_more: for left in (0..3).rev() {
        // As with any other expansion, what is typed meanwhile goes after it.
        let hold = Hold::begin(0);
        let valid = || still_active(revision) && hold.active();
        // A page still loading can be too busy to say where the keyboard is, or to select the trigger.
        let until = Instant::now() + BACK;
        place = loop {
            match place.again(uia, &valid) {
                Ok(found) => break found,
                Err(same) if still_active(revision) && !same.target.left() => {
                    place = same;
                    // The keys held so far go through; if there were any, the trigger is not the last thing.
                    if (Instant::now() >= until || !hold.active()) && left > 0 { continue 'once_more; }
                    if Instant::now() >= until { return Written::Moved; }
                }
                Err(_) => return Written::Moved,
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let written = place.write(uia, value, &valid, &|| hold.end());
        // Nothing was touched: once more.
        if written != Written::Moved || left == 0 {
            return written;
        }
    }
    Written::Moved
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keyboard was left deaf for good when the interface had gone, and the worker with it when
    /// the interface never answered.
    #[test]
    fn nobody_to_ask_leaves_the_keyboard_listening() {
        let (send, receive) = channel();
        drop(receive);
        let prompts = Prompts { wake: Wake::default(), send };
        assert!(prompts.ask(Target::nowhere(), Default::default(), String::new(), 0, Hold::begin(0)).is_none());
        assert!(!keyboard::muted());
    }

    #[test]
    fn a_wait_ends_when_nobody_asks_and_lasts_while_somebody_answers() {
        let short = Duration::from_millis(20);
        let (reply, receive) = channel();
        let taken = Mutex::new(Taken::NotYet);
        assert!(answer(&receive, &taken, &|| true, short).is_none(), "the questions never came up");
        assert!(!settle(&taken, Taken::Asked), "so they do not come up later");

        let taken = Mutex::new(Taken::NotYet);
        assert!(settle(&taken, Taken::Asked));
        std::thread::scope(|scope| {
            let slow = reply.clone();
            scope.spawn(move || {
                std::thread::sleep(short * 5);
                let _ = slow.send(("Ana".into(), 7));
            });
            assert_eq!(answer(&receive, &taken, &|| true, short), Some(("Ana".into(), 7)));
        });
        assert!(answer(&receive, &taken, &|| false, short).is_none(), "paused meanwhile");
        drop(reply);
        assert!(answer(&receive, &taken, &|| true, short).is_none(), "closed without answering");
    }
}
