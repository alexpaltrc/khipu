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

//! What Khipu says after a change: the message of the window and the one said inside Ajustes, how long
//! each stays, and whether it can be taken back.
//!
//! **Not here:** how it is drawn (`crate::screens::island`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::{AppState, View};
use crate::app::words;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BannerKind {
    Info,
    Error,
}

/// How many messages have been posted: each takes the next number as its key.
pub(super) static POSTED: AtomicU64 = AtomicU64::new(0);

/// A message as the island shows it: what it says, whether it is an error and whether it can be
/// taken back, the share of its time still to go (none for an error, which waits to be closed), and
/// which message it is — a new one has a new key.
pub struct Note<'a> {
    /// Without its closing stop, which would sit oddly in front of «Deshacer».
    pub message: &'a str,
    pub kind: BannerKind,
    pub undo: bool,
    pub left: Option<f32>,
    pub key: u64,
}

pub struct Banner {
    pub kind: BannerKind,
    pub message: String,
    /// Set only on a message that announces a change, to the list as that change left it; it is
    /// always said by the island, which offers to take the change back — until anything else
    /// changes the list, when the offer would take that away too and is withdrawn.
    pub undo: Option<u64>,
    /// When it was posted: a plain message goes away by itself a few seconds after this.
    pub posted: Instant,
    /// Since when the pointer has been on it: its time does not run meanwhile.
    held: Option<Instant>,
    /// Which message this is, counted from the start: the island tells one from the next by it.
    pub seq: u64,
}

/// How long the island offers to undo: time to see what happened and change one's mind, and
/// not so long that the «+» is away when it is wanted. The pointer on it holds it.
pub const UNDO_LIFE: Duration = Duration::from_secs(8);

impl Banner {
    /// How long a message stays up by itself: one that needs nothing from anyone, long enough to
    /// read it twice and never so long it outstays the moment; one that offers an undo, for
    /// [`UNDO_LIFE`]. `None` for an error, which stays until it is closed.
    pub fn lifetime(&self) -> Option<Duration> {
        if self.kind != BannerKind::Info {
            return None;
        }
        if self.undo.is_some() {
            return Some(UNDO_LIFE);
        }
        let reading = 4.0 + 0.05 * self.message.chars().count() as f32;
        Some(Duration::from_secs_f32(reading.min(10.0)))
    }

    /// What is left of that, as of `now`.
    fn left(&self, now: Instant) -> Option<Duration> {
        Some(self.lifetime()?.saturating_sub(self.held.unwrap_or(now).saturating_duration_since(self.posted)))
    }

    /// The pointer came onto it, or went: its time stops, and goes on from where it was.
    fn hold(&mut self, over: bool, now: Instant) {
        if over {
            self.held.get_or_insert(now);
        } else if let Some(since) = self.held.take() {
            self.posted += now - since;
        }
    }
}

impl AppState {
    pub fn set_info_banner(&mut self, message: impl Into<String>) {
        self.post(BannerKind::Info, message.into());
    }

    pub fn set_error_banner(&mut self, message: impl Into<String>) {
        self.post(BannerKind::Error, message.into());
    }

    /// Where a message goes: the banner, or the dialog in front of it while Ajustes is open.
    fn post(&mut self, kind: BannerKind, message: String) {
        let seq = POSTED.fetch_add(1, Ordering::Relaxed);
        let banner = Some(Banner { kind, message, undo: None, posted: Instant::now(), held: None, seq });
        if self.settings_open {
            self.settings_note = banner;
        } else {
            self.banner = banner;
        }
    }

    /// Whether the banner's undo was offered on a list that has since changed.
    fn undo_is_stale(&self) -> bool {
        self.banner
            .as_ref()
            .and_then(|b| b.undo)
            .is_some_and(|revision| revision != self.list_revision)
    }

    pub(super) fn note_slot(&mut self, settings: bool) -> &mut Option<Banner> {
        if settings {
            &mut self.settings_note
        } else {
            &mut self.banner
        }
    }

    /// What the island is saying: the window's message, or the one said inside Ajustes.
    pub fn note(&self, settings: bool) -> Option<Note<'_>> {
        let banner = if settings { self.settings_note.as_ref()? } else { self.banner.as_ref()? };
        if !settings && self.undo_is_stale() {
            return None;
        }
        let share = |life: Duration| Some(banner.left(Instant::now())?.as_secs_f32() / life.as_secs_f32());
        let left = banner.lifetime().and_then(share);
        Some(Note {
            message: words::without_stop(&banner.message),
            kind: banner.kind,
            undo: banner.undo.is_some(),
            left,
            key: banner.seq,
        })
    }

    /// Whether the message of the window is said in the bar at its top: on any screen but the list,
    /// where the island says it, and never one that can be taken back, which is always the island's.
    pub fn note_in_bar(&self) -> bool {
        !matches!(self.view, View::List) && self.banner.as_ref().is_some_and(|banner| banner.undo.is_none())
    }

    /// Stops the time of the message being said while the pointer is on it.
    pub fn hold_note(&mut self, settings: bool, over: bool) {
        if let Some(banner) = self.note_slot(settings) {
            banner.hold(over, Instant::now());
        }
    }

    /// Lets go of what the island is saying: its cross was pressed.
    pub fn close_note(&mut self, settings: bool) {
        *self.note_slot(settings) = None;
    }

    /// Lets go of the messages whose time is over, and of an undo that no longer applies. Returns
    /// whether any went, and how long until the next does.
    pub fn expire_notes(&mut self) -> (bool, Option<Duration>) {
        let stale = self.undo_is_stale();
        let now = Instant::now();
        let mut gone = false;
        let mut next: Option<Duration> = None;
        for (slot, stale) in [(&mut self.banner, stale), (&mut self.settings_note, false)] {
            let left = slot.as_ref().and_then(|note| note.left(now));
            if stale || left.is_some_and(|left| left.is_zero()) {
                *slot = None;
                gone = true;
            } else if slot.as_ref().is_some_and(|note| note.held.is_none()) {
                next = left.into_iter().chain(next).min();
            }
        }
        (gone, next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::sample;

    #[test]
    fn a_message_goes_by_itself_but_not_from_under_the_pointer() {
        let mut state = sample("notes", &[]);
        state.set_info_banner("Listo");
        let (gone, next) = state.expire_notes();
        assert!(!gone && next.is_some_and(|left| left > Duration::from_secs(4)));
        // Looked at for longer than it had: it has all that time still.
        let posted = Instant::now() - Duration::from_secs(3);
        let Some(banner) = state.banner.as_mut() else { panic!("It was posted") };
        (banner.posted, banner.held) = (posted, Some(posted));
        assert_eq!(state.expire_notes(), (false, None), "no clock runs under the pointer");
        state.hold_note(false, false);
        assert!(matches!(state.expire_notes(), (false, Some(left)) if left > Duration::from_secs(4)));
        let Some(banner) = state.banner.as_mut() else { panic!("It is still there") };
        banner.posted -= Duration::from_secs(10);
        assert_eq!(state.expire_notes(), (true, None));
        assert!(state.banner.is_none());
        state.set_error_banner("No");
        assert_eq!(state.expire_notes(), (false, None), "an error waits to be closed");
    }
}
