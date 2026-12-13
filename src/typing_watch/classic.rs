//! Standard Win32 EDIT controls, including the filename combo in Save As.
//! Keep only UTF-16 offsets between observations. Never infer a shortcut
//! from the suggested filename or from moving the cursor over existing text.

use super::{MAX_ADDED, Target};
use std::hash::{BuildHasher, RandomState};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Controls::{EM_GETLIMITTEXT, EM_GETPASSWORDCHAR, EM_GETSEL, EM_SETSEL};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT, SendMessageTimeoutW, WM_GETTEXT,
    WM_GETTEXTLENGTH,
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

pub(super) fn position(target: Target) -> Option<Position> {
    if message(target, EM_GETPASSWORDCHAR, 0, 0)? != 0 {
        return None;
    }
    let len = message(target, WM_GETTEXTLENGTH, 0, 0)?;
    let pair = message(target, EM_GETSEL, 0, 0)?;
    let start = pair & 0xffff;
    let end = pair >> 16;
    // The packed selection is ambiguous past 65535. Bound temporary reads too.
    (start <= end && end <= len && len <= 32767).then_some(Position { start, end, len })
}

// Save As can select the entire filename when reactivated. Keep a fresh,
// request-local fingerprint, never the filename, while questions are open.
pub(super) struct Bookmark {
    pos: Position,
    key: RandomState,
    digest: u64,
}

impl Bookmark {
    pub(super) fn restore(self, target: Target) -> Option<()> {
        let now = position(target)?;
        if now.len != self.pos.len || self.key.hash_one(now.read(target, now.len)?) != self.digest {
            return None;
        }
        if now == self.pos {
            return Some(());
        }
        let mut name = [0; 32];
        let n = unsafe { GetClassNameW(target.window(), &mut name) };
        if now.start != 0
            || now.end != now.len
            || !name[..n as usize]
                .iter()
                .copied()
                .eq("#32770".encode_utf16())
            || position(target)? != now
        {
            return None;
        }
        message(target, EM_SETSEL, self.pos.start, self.pos.end as isize)?;
        (position(target)? == self.pos).then_some(())
    }
}

impl Position {
    pub(super) fn bookmark(self, target: Target) -> Option<Bookmark> {
        let key = RandomState::new();
        let digest = key.hash_one(self.read(target, self.len)?);
        Some(Bookmark {
            pos: self,
            key,
            digest,
        })
    }

    fn read(self, target: Target, until: usize) -> Option<Vec<u16>> {
        if position(target)? != self {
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

    fn fragment(self, target: Target, from: usize) -> Option<String> {
        String::from_utf16(self.read(target, self.end)?.get(from..)?).ok()
    }

    pub(super) fn added(self, target: Target, next: Self, batch: usize) -> Option<String> {
        if self == next {
            return Some(String::new());
        }
        let units = next.start.checked_sub(self.start)?;
        if next.start != next.end
            || units == 0
            || units > 2 * MAX_ADDED
            || self.len - self.end != next.len - next.end
        {
            return None;
        }
        let added = next.fragment(target, self.start)?;
        (added.chars().count() <= batch && !added.chars().any(char::is_control)).then_some(added)
    }

    pub(super) fn replace(
        self,
        target: Target,
        original: &str,
        value: &str,
        valid: impl Fn() -> bool,
    ) {
        let Some(start) = self.end.checked_sub(original.encode_utf16().count()) else {
            return;
        };
        let Some(limit) = message(target, EM_GETLIMITTEXT, 0, 0) else {
            return;
        };
        if self.start != self.end
            || start == self.end
            || self.len - self.end + start + value.encode_utf16().count() > limit
            || !valid()
            || self.fragment(target, start).as_deref() != Some(original)
            || message(target, EM_SETSEL, start, self.end as isize).is_none()
        {
            return;
        }
        let selected = Self { start, ..self };
        let exact = || selected.fragment(target, start).as_deref() == Some(original);
        if !target.insert_now(value, &|| valid() && exact()) && exact() {
            let _ = message(target, EM_SETSEL, self.end, self.end as isize);
        }
    }
}
