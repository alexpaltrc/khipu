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

//! Putting a text into the window in front the way Win+V does: on the clipboard, then Ctrl+V (or
//! Shift+Insert in the terminals that use it),
//! then the clipboard handed back exactly as it was.
//!
//! Typing it is what does not work. Measured in Notepad 11.2607, bulk Unicode keystrokes lose most
//! of a 90-character text; in Brave, typing 600 characters took over a second, dropped the line
//! breaks and left one undo step per word. One paste is one undo step, with every line intact.
//!
//! Three things are the invariants here:
//!
//! - **Everything on the clipboard comes back**, not only its text: a copied image or a copied file
//!   survives a paste, and so do the cells and drawings Excel copies. See [`skip`] for the few that
//!   Windows makes again by itself.
//! - **The pasted text stays out of the Win+V history** and out of the cloud clipboard, through the
//!   formats Windows defines for exactly that. The restored content is marked the same way, so the
//!   history does not get a second copy of something it already has.
//! - **The clipboard is restored once the paste has been read**, not after a guessed delay. The text
//!   is offered with delayed rendering, so Windows asks for it at the moment the target reads it —
//!   and that request is the signal, plus a short margin for the target to finish ([`AFTER_READ`]).
//!   A request from a process that is not the target (a clipboard tool that ignores the exclusion
//!   formats) does not count, and a fixed wait covers that case.
//!
//! And one rule: if anything else is put on the clipboard while this is in progress, it is the
//! user's, and it is not overwritten with the old content.

use crate::native_insert::Target;
use crate::typing_watch::{Chord, Room};
use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{CopyEnhMetaFileW, DeleteEnhMetaFile, HENHMETAFILE};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardOwner,
    GetOpenClipboardWindow, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetWindowThreadProcessId,
    MsgWaitForMultipleObjects, PeekMessageW, RegisterClassW, HWND_MESSAGE, MSG, PM_REMOVE,
    QS_ALLINPUT, WINDOW_EX_STYLE, WINDOW_STYLE, WM_RENDERFORMAT, WNDCLASSW,
};

const CF_UNICODETEXT: u32 = 13;
const CF_ENHMETAFILE: u32 = 14;

/// How long the target has to read the paste before the clipboard is given back anyway. Reached
/// only when it never reads it: an app with nothing to paste into, or one that ignores Ctrl+V.
/// Shorter than the longest the keys typed meanwhile are held (`keyboard::LONGEST_HOLD`).
const READ_TIMEOUT: Duration = Duration::from_millis(1000);
/// The same for a program that is not answering at all: its Ctrl+V is still in the queue, and given
/// back earlier, the clipboard it would paste is the one of whoever is writing.
const STUCK_TIMEOUT: Duration = Duration::from_secs(8);
/// After the read, how long before keys typed meanwhile may follow the text in.
const SETTLED: Duration = Duration::from_millis(40);
/// Where the document can be read, the text itself says when the paste is over. A browser that has
/// just opened takes over half a second from reading the clipboard to showing the text.
const LANDING: Duration = Duration::from_millis(1200);
const LOOK_AGAIN: Duration = Duration::from_millis(15);
/// The wait used instead when the read cannot be seen, because someone else rendered the text
/// first and the target's own read then comes from memory without asking: twice [`AFTER_READ`].
const BLIND_WAIT: Duration = Duration::from_millis(600);
/// How long the clipboard stays as it is after the target has read the text. Reading it is not the
/// end of a paste: Chromium (Brave, Chrome, Edge) reads the text, then looks at the clipboard again
/// before it inserts anything, and finding it already changed it inserts nothing at all. Measured
/// in Brave: restored within a millisecond of the read, as this used to, the launcher pasted
/// nothing in 10 tries out of 10; restored 20 ms after, 8 out of 8. 300 ms leaves a wide margin
/// for a slow machine.
const AFTER_READ: Duration = Duration::from_millis(300);
/// The same when another expansion is already typed and waits for this one. Never in a browser: one
/// that is busy can take longer than this to look again.
const NEXT_WAITS: Duration = Duration::from_millis(40);
/// Another program may have the clipboard open for a moment; opening it is retried for this long.
const OPEN_TIMEOUT: Duration = Duration::from_millis(500);

/// One paste at a time: two would each save the other's text as "the user's clipboard".
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

thread_local! {
    /// The text the window procedure hands over when Windows asks for it, NUL-terminated.
    static PENDING: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
    /// The same text as HTML, for the programs that would read something else into it.
    static PENDING_HTML: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// Set when the text was rendered: the process that asked, if Windows can say.
    static RENDERED: Cell<Option<Option<u32>>> = const { Cell::new(None) };
}

/// One paste: `text`, into `target`, in place of the characters `room` takes away.
pub struct Order<'a> {
    pub text: &'a str,
    pub target: Target,
    pub room: Room,
    pub chord: Chord,
    /// Asked again right before any key is sent.
    pub valid: &'a dyn Fn() -> bool,
    /// Runs once the program has the text, before the clipboard is given back.
    pub done: &'a dyn Fn(),
    /// Whether the text is in the document already; `None` where that cannot be told.
    pub landed: &'a dyn Fn() -> Option<bool>,
    /// The keys typed meanwhile may follow before the text shows: `landed` finds it all the same.
    pub typing_on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pasted {
    /// Nothing was sent, and the clipboard is as it was.
    Refused,
    /// The program took the text.
    Read,
    /// The keys were sent and nobody asked for the text: this program does not paste.
    Unread,
}

/// Pastes into the foreground window, as long as `valid` still holds and `target` still has the
/// keyboard.
///
/// Blocks for as long as the paste takes, up to [`READ_TIMEOUT`]: call it off the interface
/// thread.
pub fn paste(order: Order) -> Pasted {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|poison| poison.into_inner());
    if !(order.valid)() {
        return Pasted::Refused;
    }
    let Some(window) = (unsafe { create_window() }) else { return Pasted::Refused };
    // Asks the program: never with the clipboard open.
    let rich = order.target.takes_markdown();
    let outcome = match order.text.rsplit_once('\n') {
        // The new Outlook ends several lines with an empty one of its own and leaves the caret there.
        Some((_, last)) if rich => {
            let below = || crate::typing_watch::caret_below(last);
            // With the trigger erased beforehand, the same text from the time before could be right above.
            let (start, erased) = (Instant::now(), order.room != Room::Erase(0));
            let first = Order { done: &|| (), landed: &|| Some((!erased || start.elapsed() > AFTER_READ) && below()), typing_on: false, ..order };
            let outcome = unsafe { paste_with(window, &first, rich) };
            if outcome == Pasted::Read {
                if Target::capture() == Some(order.target) && below() {
                    crate::typing_watch::send_room(Room::Erase(1));
                }
                (order.done)();
            }
            outcome
        }
        _ => unsafe { paste_with(window, &order, rich) },
    };
    unsafe {
        let _ = DestroyWindow(window);
    }
    // The typing worker can live for days. Release the last expansion even on cancellation.
    PENDING.with(|p| drop(p.take()));
    PENDING_HTML.with(|p| drop(p.take()));
    outcome
}

unsafe fn paste_with(window: HWND, order: &Order, rich: bool) -> Pasted {
    unsafe {
        // Windows wants CRLF on the clipboard; a bare LF arrives as nothing at all in some editors.
        let normalized = order.text.replace("\r\n", "\n").replace('\n', "\r\n");
        PENDING.with(|p| *p.borrow_mut() = normalized.encode_utf16().chain(Some(0)).collect());
        if rich {
            PENDING_HTML.with(|p| *p.borrow_mut() = as_html(order.text).into_bytes());
        }
        RENDERED.with(|r| r.set(None));

        if !open(window) {
            return Pasted::Refused;
        }
        let Some(saved) = snapshot() else {
            let _ = CloseClipboard();
            return Pasted::Refused;
        };
        if Target::capture() != Some(order.target) {
            let _ = CloseClipboard();
            return Pasted::Refused;
        }
        // No data: Windows sends `WM_RENDERFORMAT` when somebody actually reads it. Its answer cannot
        // say whether that worked — success here *is* a null handle, which the binding reports as an
        // error — so the clipboard is asked instead.
        let format = if rich { html_format() } else { CF_UNICODETEXT };
        let offered = EmptyClipboard().is_ok() && {
            let _ = SetClipboardData(format, None);
            IsClipboardFormatAvailable(format).is_ok()
        };
        if offered {
            mark_private();
        }
        let _ = CloseClipboard();
        if !offered {
            restore(window, &saved);
            return Pasted::Refused;
        }

        // UI Automation can call into the editor. Never hold the clipboard open across it.
        if !(order.valid)()
            || GetClipboardOwner().ok() != Some(window)
            || Target::capture() != Some(order.target)
            || !crate::typing_watch::send_paste(order.room, order.chord)
        {
            restore(window, &saved);
            return Pasted::Refused;
        }

        let hurry = !order.target.web();
        let start = Instant::now();
        let mut deadline = start + READ_TIMEOUT;
        let mut taken: Option<Instant> = None;
        let mut told = false;
        let (mut stuck, mut awake) = (false, false);
        loop {
            pump();
            match RENDERED.with(Cell::get) {
                // Read by the target, or by a reader Windows cannot name. The paste is under way, not
                // done: see [`AFTER_READ`].
                Some(reader) if taken.is_none()
                    && reader.is_none_or(|pid| pid == order.target.pid() || pid == order.target.edit_pid()) =>
                {
                    taken = Some(Instant::now());
                    deadline = Instant::now() + AFTER_READ;
                }
                // Read by somebody else first. The target's own read will now come from memory without
                // a word to us, so the only thing left is to give it time.
                Some(Some(_)) if taken.is_none() => deadline = deadline.min(start + BLIND_WAIT),
                _ => {}
            }
            // Only now: before the read, the program may be waiting for this very thread, and could
            // not answer.
            let landed = RENDERED.with(Cell::get).and_then(|_| (order.landed)());
            let now = Instant::now();
            if landed == Some(true) {
                break;
            }
            if !told && taken.is_some_and(|at| now >= at + if landed.is_some() && !order.typing_on { AFTER_READ } else { SETTLED }) {
                told = true;
                (order.done)();
            }
            if now >= if landed.is_some() { deadline.max(start + LANDING) } else { deadline } {
                if RENDERED.with(Cell::get).is_some() || awake || now >= start + STUCK_TIMEOUT {
                    break;
                }
                // It answers also on its way to reading, so then it gets a little longer.
                let frozen = !order.target.answers();
                awake = !frozen;
                stuck |= frozen;
                deadline = Instant::now() + if frozen { LOOK_AGAIN } else if stuck { AFTER_READ } else { Duration::ZERO };
                continue;
            }
            if hurry && told && landed.is_none() && taken.is_some_and(|at| now >= at + NEXT_WAITS) && crate::typing_watch::another_waits() {
                break;
            }
            let next = match taken {
                _ if landed.is_some() => now + LOOK_AGAIN,
                Some(at) if !told => deadline.min(at + SETTLED),
                Some(_) => deadline.min(now + LOOK_AGAIN),
                _ => deadline,
            };
            let left = next.saturating_duration_since(now).as_millis() as u32;
            MsgWaitForMultipleObjects(None, false, left.max(1), QS_ALLINPUT);
        }
        let read = RENDERED.with(Cell::get).is_some();
        if read && !told {
            (order.done)();
        }

        restore(window, &saved);
        if read { Pasted::Read } else { Pasted::Unread }
    }
}

fn html_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("HTML Format")) }
}

/// `text` as Windows wants HTML on the clipboard: every line a block of its own, and nothing about
/// how it looks. It says to come from Word: from anybody else, the new Outlook keeps the words and
/// nothing of the HTML, with all the lines in one.
fn as_html(text: &str) -> String {
    let escaped = |line: &str| {
        let safe = line.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace("  ", " &nbsp;");
        safe.strip_prefix(' ').map(|rest| format!("&nbsp;{rest}")).unwrap_or(safe)
    };
    let text = text.replace("\r\n", "\n");
    let body: String = match text.contains('\n') {
        false => format!("<span>{}</span>", escaped(&text)),
        true => text.split('\n').map(|line| match line {
            "" => "<div><br></div>".to_owned(),
            line => format!("<div>{}</div>", escaped(line)),
        }).collect(),
    };
    const OPEN: &str = "<html><head><meta name=ProgId content=Word.Document></head><body><!--StartFragment-->";
    const CLOSE: &str = "<!--EndFragment--></body></html>";
    let head = |html: usize, from: usize, to: usize, end: usize| format!(
        "Version:0.9\r\nStartHTML:{html:010}\r\nEndHTML:{end:010}\r\nStartFragment:{from:010}\r\nEndFragment:{to:010}\r\n"
    );
    let html = head(0, 0, 0, 0).len();
    let from = html + OPEN.len();
    let to = from + body.len();
    head(html, from, to, to + CLOSE.len()) + OPEN + &body + CLOSE
}

/// The text on the clipboard now, for the editor's **Pegar**. Empty when what was copied is not
/// text, or when the clipboard stays busy past [`OPEN_TIMEOUT`]. Only read: nothing on the
/// clipboard is changed.
#[cfg_attr(not(test), expect(dead_code, reason = "for the library screen"))]
pub fn clipboard_text() -> String {
    unsafe {
        let deadline = Instant::now() + OPEN_TIMEOUT;
        while OpenClipboard(None).is_err() {
            if Instant::now() >= deadline {
                return String::new();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut text = String::new();
        if let Ok(handle) = GetClipboardData(CF_UNICODETEXT) {
            let memory = HGLOBAL(handle.0);
            let data = GlobalLock(memory) as *const u16;
            if !data.is_null() {
                let units = std::slice::from_raw_parts(data, GlobalSize(memory) / 2);
                let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
                text = String::from_utf16_lossy(&units[..end]);
                let _ = GlobalUnlock(memory);
            }
        }
        let _ = CloseClipboard();
        text
    }
}

/// Opens the clipboard as `window`, waiting out whoever has it open right now. The reader that has
/// just been handed the text is one of them: its `CloseClipboard` is what this waits for.
unsafe fn open(window: HWND) -> bool {
    unsafe {
        let deadline = Instant::now() + OPEN_TIMEOUT;
        loop {
            if OpenClipboard(Some(window)).is_ok() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// One thing the user had on the clipboard, to be put back.
enum Kept {
    Memory(u32, Vec<u8>),
    /// A drawing, as Excel and Word copy them next to everything else.
    Drawing(HENHMETAFILE),
}

impl Drop for Kept {
    fn drop(&mut self) {
        if let Self::Drawing(drawing) = self {
            let _ = unsafe { DeleteEnhMetaFile(Some(*drawing)) };
        }
    }
}

/// Formats nobody else can copy or needs: Windows makes the bitmap, the old metafile and the
/// palette again from the DIB and the drawing that are kept, and the rest only means something to
/// the window that put it there.
fn skip(format: u32) -> bool {
    matches!(format, 2 | 3 | 9 | 0x80..=0x8E | 0x200..=0x3FF)
}

/// Copies everything on the open clipboard. Delayed formats are rendered by their owner as they
/// are asked for, which is the same thing a paste of them would do; one its owner cannot render
/// would not paste either. `None` if there is something and none of it can be kept: then the
/// clipboard is not touched.
unsafe fn snapshot() -> Option<Vec<Kept>> {
    unsafe {
        let mut saved = Vec::new();
        let mut format = 0;
        let mut any = false;
        loop {
            format = EnumClipboardFormats(format);
            if format == 0 {
                return (!any || !saved.is_empty()).then_some(saved);
            }
            any = true;
            if skip(format) {
                continue;
            }
            let Ok(handle) = GetClipboardData(format) else { continue };
            if format == CF_ENHMETAFILE {
                let copy = CopyEnhMetaFileW(HENHMETAFILE(handle.0), PCWSTR::null());
                if !copy.is_invalid() {
                    saved.push(Kept::Drawing(copy));
                }
                continue;
            }
            let memory = HGLOBAL(handle.0);
            let size = GlobalSize(memory);
            let data = GlobalLock(memory);
            if data.is_null() {
                continue;
            }
            saved.push(Kept::Memory(format, std::slice::from_raw_parts(data as *const u8, size).to_vec()));
            let _ = GlobalUnlock(memory);
        }
    }
}

/// Puts `bytes` on the open clipboard under `format`. The clipboard owns the memory once this
/// succeeds; until then it is ours to free.
unsafe fn put(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else { return false };
        let data = GlobalLock(memory);
        if data.is_null() {
            let _ = GlobalFree(Some(memory));
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), data as *mut u8, bytes.len());
        let _ = GlobalUnlock(memory);
        if SetClipboardData(format, Some(HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
            return false;
        }
        true
    }
}

/// Asks Windows to keep what is on the open clipboard out of the Win+V history, out of the cloud
/// clipboard, and away from clipboard monitors. Documented under "Clipboard Formats".
unsafe fn mark_private() {
    unsafe {
        let zero = 0u32.to_ne_bytes();
        for (name, bytes) in [
            (w!("ExcludeClipboardContentFromMonitorProcessing"), &zero[..]),
            (w!("CanIncludeInClipboardHistory"), &zero[..]),
            (w!("CanUploadToCloudClipboard"), &zero[..]),
        ] {
            let format = RegisterClipboardFormatW(name);
            if format != 0 {
                put(format, bytes);
            }
        }
    }
}

/// Gives the clipboard back — unless it is no longer ours, in which case whatever is on it now was
/// put there by somebody after the paste began, and is newer than what was saved.
unsafe fn restore(window: HWND, saved: &[Kept]) {
    unsafe {
        if GetClipboardOwner().ok() != Some(window) {
            return;
        }
        if !open(window) {
            return;
        }
        if GetClipboardOwner().ok() == Some(window) && EmptyClipboard().is_ok() {
            for kept in saved {
                match kept {
                    Kept::Memory(format, bytes) => {
                        put(*format, bytes);
                    }
                    // The clipboard keeps the handle it is given; ours goes with `saved`.
                    Kept::Drawing(drawing) => {
                        let copy = CopyEnhMetaFileW(*drawing, PCWSTR::null());
                        if !copy.is_invalid() && SetClipboardData(CF_ENHMETAFILE, Some(HANDLE(copy.0))).is_err() {
                            let _ = DeleteEnhMetaFile(Some(copy));
                        }
                    }
                }
            }
            if !saved.is_empty() {
                mark_private();
            }
        }
        let _ = CloseClipboard();
    }
}

/// Delivers whatever is waiting, including the `WM_RENDERFORMAT` that a reader is blocked on.
unsafe fn pump() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

/// A message-only window: it owns the clipboard while the paste is on it, and receives the request
/// for the text. Created on the thread that pumps it.
unsafe fn create_window() -> Option<HWND> {
    unsafe {
        let hinstance = GetModuleHandleW(None).ok()?;
        let class_name = w!("Khipu Paste");
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        // Registered by the first paste; every later one finds it already there, which is fine.
        RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance.into()),
            None,
        )
        .ok()
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let format = wparam.0 as u32;
        if message == WM_RENDERFORMAT && (format == CF_UNICODETEXT || format == html_format()) {
            let bytes = if format == CF_UNICODETEXT {
                PENDING.with(|p| p.borrow().iter().flat_map(|unit| unit.to_ne_bytes()).collect::<Vec<u8>>())
            } else {
                PENDING_HTML.with(|p| p.borrow().iter().copied().chain([0]).collect())
            };
            // The clipboard is already open by the reader: `SetClipboardData` without opening it is
            // exactly what this message expects.
            put(format, &bytes);
            let reader = GetOpenClipboardWindow().ok().map(|window| {
                let mut pid = 0;
                GetWindowThreadProcessId(window, Some(&mut pid));
                pid
            });
            RENDERED.with(|r| r.set(Some(reader)));
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, message, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_says_where_it_starts_and_ends_and_keeps_every_line() {
        let html = as_html("ñ:\n\n- <uno> & dos\n  tres");
        let at = |name: &str| html.split(name).nth(1).unwrap()[..10].parse::<usize>().unwrap();
        assert_eq!(&html[at("StartFragment:")..at("EndFragment:")],
            "<div>ñ:</div><div><br></div><div>- &lt;uno&gt; &amp; dos</div><div>&nbsp;&nbsp;tres</div>");
        assert!(html[at("StartHTML:")..].starts_with("<html>"));
        assert_eq!(html.len(), at("EndHTML:"));
        assert!(as_html("a *b*").contains("<span>a *b*</span>"));
    }
}
