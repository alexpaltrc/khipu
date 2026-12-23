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

//! Standard Win32 EDIT controls, including the filename combo in Save As.
//! Offsets are UTF-16 units. Nothing is read beyond what is needed around the caret.

use super::Target;
use std::hash::{BuildHasher, RandomState};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Controls::{
    EM_GETLIMITTEXT, EM_GETLINE, EM_GETPASSWORDCHAR, EM_GETSEL, EM_LINEFROMCHAR, EM_LINEINDEX,
    EM_SETSEL,
};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{
    SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT, SendMessageTimeoutW, WM_GETTEXT, WM_GETTEXTLENGTH,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Position {
    start: usize,
    end: usize,
    len: usize,
}

// System messages below WM_USER are marshalled by Windows across processes.
fn message(target: Target, msg: u32, w: usize, l: isize) -> Option<usize> {
    let edit = target.classic_edit()?;
    if Target::capture() != Some(target) || !unsafe { IsWindowEnabled(edit) }.as_bool() {
        return None;
    }
    let mut result = 0;
    let sent = unsafe {
        SendMessageTimeoutW(
            edit,
            msg,
            WPARAM(w),
            LPARAM(l),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            80,
            Some(&mut result),
        )
    };
    (sent.0 != 0).then_some(result)
}

// Keep the existing bound for temporary prefixes and dialog bookmarks.
const PREFIX_LIMIT: usize = 32_767;

pub(super) fn position(target: Target) -> Option<Position> {
    if message(target, EM_GETPASSWORDCHAR, 0, 0)? != 0 {
        return None;
    }
    let len = message(target, WM_GETTEXTLENGTH, 0, 0)?;
    // The packed result overflows at 65535. The two output parameters
    // contain full offsets even when EM_GETSEL itself returns -1.
    let (mut start, mut end) = (u32::MAX, u32::MAX);
    message(
        target,
        EM_GETSEL,
        (&mut start as *mut u32) as usize,
        (&mut end as *mut u32) as isize,
    )?;
    let (start, end) = (start as usize, end as usize);
    (start <= end && end <= len && len <= i32::MAX as usize).then_some(Position { start, end, len })
}

// Save As can select the entire filename when reactivated. Keep a fresh,
// request-local fingerprint, never the filename, while questions are open.
pub(super) struct Bookmark {
    pos: Position,
    key: RandomState,
    digest: Option<u64>,
}

impl Bookmark {
    pub(super) fn restore(self, target: Target) -> Option<()> {
        let now = position(target)?;
        let Some(digest) = self.digest else {
            // Do not infer a new selection in a large document. Replacement
            // independently verifies the trigger and the exact selection.
            return (now == self.pos).then_some(());
        };
        if now.len != self.pos.len || self.key.hash_one(now.read(target, now.len)?) != digest {
            return None;
        }
        if now == self.pos {
            return Some(());
        }
        if now.start != 0 || now.end != now.len || !target.is_dialog() || position(target)? != now {
            return None;
        }
        message(target, EM_SETSEL, self.pos.start, self.pos.end as isize)?;
        (position(target)? == self.pos).then_some(())
    }
}

impl Position {
    pub(super) fn bookmark(self, target: Target) -> Option<Bookmark> {
        let key = RandomState::new();
        let digest = if self.len <= PREFIX_LIMIT {
            Some(key.hash_one(self.read(target, self.len)?))
        } else {
            None
        };
        Some(Bookmark {
            pos: self,
            key,
            digest,
        })
    }

    fn read(self, target: Target, until: usize) -> Option<Vec<u16>> {
        if until > PREFIX_LIMIT || position(target)? != self {
            return None;
        }
        // EDIT lacks a ranged read. Only request the necessary prefix.
        let mut buffer = vec![0u16; until + 1];
        let n = message(
            target,
            WM_GETTEXT,
            buffer.len(),
            buffer.as_mut_ptr() as isize,
        )?;
        if n != until || position(target)? != self {
            return None;
        }
        buffer.truncate(n);
        Some(buffer)
    }

    /// Up to `units` UTF-16 units before the caret or the selection. Cut inside an emoji, that
    /// half is left out.
    pub(super) fn before(self, target: Target, units: usize) -> Option<String> {
        let from = self.start.saturating_sub(units);
        let text = self.fragment(target, from, self.start)?;
        let whole = text.iter().position(|unit| !(0xDC00..0xE000).contains(unit)).unwrap_or(text.len());
        String::from_utf16(&text[whole..]).ok()
    }

    fn fragment(self, target: Target, from: usize, until: usize) -> Option<Vec<u16>> {
        if until <= PREFIX_LIMIT {
            return Some(self.read(target, until)?.get(from..)?.to_vec());
        }
        // EDIT exposes lines, including visual wraps. Refuse gaps such as
        // paragraph breaks, incomplete reads and oversized individual lines.
        if position(target)? != self || until.checked_sub(from)? > PREFIX_LIMIT {
            return None;
        }
        let mut at = from;
        let mut text = Vec::new();
        while at < until {
            let line = message(target, EM_LINEFROMCHAR, at, 0)?;
            let start = message(target, EM_LINEINDEX, line, 0)?;
            let skip = at.checked_sub(start)?;
            let size = (until - start).min(PREFIX_LIMIT);
            if skip >= size {
                return None;
            }
            let mut buf = vec![0u16; size + 1];
            buf[0] = size as u16;
            let n = message(target, EM_GETLINE, line, buf.as_mut_ptr() as isize)?;
            if n > size {
                return None;
            }
            if n <= skip {
                // The break between two lines: what is before it is not the word being typed.
                text.clear();
                at = message(target, EM_LINEINDEX, line + 1, 0).filter(|next| *next > at)?;
                continue;
            }
            text.extend_from_slice(&buf[skip..n]);
            at = start + n;
        }
        (position(target)? == self).then_some(text)
    }

    /// Replaces `original`, right before the caret, together with whatever completion the control
    /// offered after it (selected, as Save As does).
    pub(super) fn replace(
        self,
        target: Target,
        original: &str,
        value: &str,
        valid: impl Fn() -> bool,
    ) -> bool {
        let units: Vec<u16> = original.encode_utf16().collect();
        let Some(start) = self.start.checked_sub(units.len()) else {
            return false;
        };
        let Some(limit) = message(target, EM_GETLIMITTEXT, 0, 0) else {
            return false;
        };
        let there = |at: Self| at.fragment(target, start, self.start).is_some_and(|text| text == units);
        if units.is_empty()
            || self.len - self.end + start + value.encode_utf16().count() > limit
            || !valid()
            || !there(self)
            || message(target, EM_SETSEL, start, self.end as isize).is_none()
        {
            return false;
        }
        let selected = Self { start, ..self };
        let inserted = target.insert_now(value, &|| valid() && there(selected));
        if !inserted && there(selected) {
            let _ = message(target, EM_SETSEL, self.start, self.end as isize);
        }
        inserted
    }
}
