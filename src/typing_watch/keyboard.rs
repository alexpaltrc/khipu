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

//! The keyboard side of the watch: what each key writes, and holding the keys that follow a
//! trigger while it is being replaced.
//!
//! **A trigger is recognized on its last key**, inside the hook, before the next key reaches any
//! program. From that instant everything typed waits in a [`Hold`] and is handed over, in order,
//! once the expansion is in: someone who types on through an expansion loses nothing and nothing
//! lands in the middle of it. A hold ends by itself after [`LONGEST_HOLD`], whatever happens.
//!
//! **What is remembered** is the end of the current word (`khipu_typing::Run`), in memory, and only
//! until the caret moves. Nothing is kept while paused, in an excluded program, in a password
//! field or in Khipu's own windows ([`mute`]).
//!
//! The hook runs for every key of every program, so it does no I/O and waits for nobody.
//!
//! Not here: anything that reads or writes a document (`field`), and what to do with a trigger
//! once recognized (the worker in `typing_watch`).

use super::{LIBRARY, Library, REVISION, Stats, STATS};
use khipu_typing::{Run, compose};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, HHOOK, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP, MSG,
    SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_XBUTTONDOWN,
};

/// Marks the keys Khipu sends itself, so the watch can tell them from anyone else's.
pub const OWN_INPUT: usize = 0x4B48_4950;
/// Marks the keys someone typed during an expansion, on their way to the program at last. They
/// count as typing.
const HANDED_OVER: usize = 0x4B48_4951;

/// No expansion takes this long. Past it the keys go through, and the expansion is abandoned.
pub(super) const LONGEST_HOLD: Duration = Duration::from_millis(1500);

/// What the hook tells the worker.
pub(super) enum Event {
    /// The keyboard moved to another field or window.
    Focus,
    /// A first character after the caret moved: look at the field before the trigger is there.
    Started,
    /// A key wrote something, and there are triggers no key writes by itself.
    Wrote,
    Trigger(Typed),
}

/// A trigger, just typed.
pub(super) struct Typed {
    pub library: Arc<Library>,
    pub revision: usize,
    pub rule: usize,
    /// Everything to replace, with the space that confirmed it if there was one.
    pub text: String,
    /// What was typed before it.
    pub lead: String,
    /// The same before its last typo was erased.
    pub undone: String,
    pub separator: Option<char>,
    /// [`strokes`] when its last key went down.
    pub stroke: usize,
    pub hold: Hold,
}

/// A program that is opening moves the keyboard dozens of times: one notice at a time is enough, and
/// they must not fill the queue a trigger needs.
static FOCUS_TOLD: AtomicBool = AtomicBool::new(false);

/// The worker is about to look at where the keyboard is.
pub(super) fn focus_heard() {
    FOCUS_TOLD.store(false, Ordering::Release);
}

static EVENTS: OnceLock<SyncSender<Event>> = OnceLock::new();
static STROKES: AtomicUsize = AtomicUsize::new(0);
static MUTED: AtomicBool = AtomicBool::new(false);
/// Modifiers a person is holding down, by position in [`const@MODIFIERS`]. Windows' own state cannot
/// tell once Khipu releases them to press Ctrl + V.
static HELD: AtomicU32 = AtomicU32::new(0);

/// How many writing keys have gone down since Khipu started. Only ever compared.
pub(super) fn strokes() -> usize {
    STROKES.load(Ordering::Acquire)
}

/// Remember nothing of what is typed until told otherwise.
pub(super) fn mute(muted: bool) {
    MUTED.store(muted, Ordering::Release);
}

#[cfg(test)]
pub(super) fn muted() -> bool {
    MUTED.load(Ordering::Acquire)
}

/// Sends the hook's events to `events`. Once per process.
pub(super) fn connect(events: SyncSender<Event>) -> bool {
    EVENTS.set(events).is_ok()
}

fn tell(event: Event) -> bool {
    EVENTS.get().is_some_and(|events| events.try_send(event).is_ok())
}

// ---- What a key means -------------------------------------------------------------------------

const MODIFIERS: [VIRTUAL_KEY; 8] =
    [VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Meaning {
    /// Writes something: ask the keyboard layout what.
    Text,
    Backspace,
    /// The caret moved or a shortcut was used: start over.
    Reset,
}

/// `None` for keys that only modify others.
fn meaning(vk: VIRTUAL_KEY, ctrl: bool, alt: bool, win: bool) -> Option<Meaning> {
    const MOVES: [VIRTUAL_KEY; 14] = [
        VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_DELETE, VK_ESCAPE,
        VK_TAB, VK_RETURN, VK_INSERT, VK_APPS,
    ];
    if MODIFIERS.contains(&vk) || [VK_SHIFT, VK_CONTROL, VK_MENU, VK_CAPITAL].contains(&vk) {
        return None;
    }
    // Ctrl + Alt together is AltGr, which writes characters (`@` on a Spanish keyboard).
    let shortcut = win || (ctrl != alt);
    if shortcut || MOVES.contains(&vk) || (0x70..=0x87).contains(&vk.0) {
        return Some(Meaning::Reset);
    }
    Some(if vk == VK_BACK { Meaning::Backspace } else { Meaning::Text })
}

fn down(vk: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(vk.0 as i32) }) < 0
}

/// Accent keys and the halves of an emoji write nothing until the next key.
#[derive(Default)]
struct Writer {
    accent: Option<char>,
    half: Option<u16>,
}

impl Writer {
    /// What the key writes in the window in front, with the keyboard layout that window uses.
    fn text(&mut self, info: &KBDLLHOOKSTRUCT, window: HWND) -> String {
        // Text sent as such, by the touch keyboard, dictation or another program.
        if info.vkCode == VK_PACKET.0 as u32 {
            let unit = info.scanCode as u16;
            if (0xD800..0xDC00).contains(&unit) {
                self.half = Some(unit);
                return String::new();
            }
            let units: Vec<u16> = self.half.take().into_iter().chain([unit]).collect();
            return String::from_utf16(&units).unwrap_or_default();
        }
        let mut keys = [0u8; 256];
        for vk in [VK_SHIFT, VK_CONTROL, VK_MENU] {
            keys[vk.0 as usize] = u8::from(down(vk)) << 7;
        }
        keys[VK_CAPITAL.0 as usize] = (unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1) as u8;
        // Asks without disturbing an accent waiting in the program itself.
        const LEAVE_STATE: u32 = 4;
        let mut units = [0u16; 8];
        let n = unsafe {
            let layout = GetKeyboardLayout(GetWindowThreadProcessId(window, None));
            ToUnicodeEx(info.vkCode, info.scanCode, &keys, &mut units, LEAVE_STATE, Some(layout))
        };
        let text = String::from_utf16_lossy(&units[..(n.unsigned_abs() as usize).min(units.len())]);
        let Some(first) = text.chars().next() else { return text };
        match (n < 0, self.accent.take()) {
            (true, None) => {
                self.accent = Some(first);
                String::new()
            }
            (_, Some(accent)) => compose(accent, first),
            (false, None) => text,
        }
    }
}

// ---- Holding the keys typed during an expansion -----------------------------------------------

#[derive(Clone, Copy)]
struct Key {
    vk: u16,
    scan: u16,
    extended: bool,
    up: bool,
}

/// `Some(id)` while an expansion is under way.
#[derive(Default)]
struct Gate {
    hold: Option<usize>,
    last: usize,
    waiting: Vec<Key>,
    /// Keys kept while going down that have not come up. The release waits too, even if the press
    /// is already on its way back: ahead of it, the key would stay down for good.
    down: Vec<u16>,
    /// The key that finished the trigger: its repeats are not typing.
    finisher: Option<u16>,
    /// Keys are being handed over; if they contain another trigger, the rest waits again.
    handing: bool,
    again: Option<Vec<Key>>,
}

static GATE: Mutex<Gate> = Mutex::new(Gate {
    hold: None, last: 0, waiting: Vec::new(), down: Vec::new(), finisher: None, handing: false, again: None,
});

fn gate() -> MutexGuard<'static, Gate> {
    GATE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Gate {
    fn close(&mut self, finisher: u16) -> usize {
        self.last += 1;
        if self.handing {
            self.again = Some(Vec::new());
        } else {
            self.finisher = Some(finisher);
        }
        self.hold = Some(self.last);
        self.last
    }

    /// Whether `key` must not reach the program now.
    fn takes(&mut self, key: Key, handed_over: bool) -> bool {
        if self.hold.is_none() {
            return false;
        }
        if handed_over {
            let Some(again) = &mut self.again else { return false };
            again.push(key);
            return true;
        }
        if self.finisher == Some(key.vk) {
            if key.up {
                self.finisher = None;
                return false;
            }
            return true;
        }
        // A key that went down before the hold comes up as usual. Not Shift and the like: let go in
        // the middle of Shift + Left, it would undo the selection.
        if key.up {
            let kept = self.down.iter().position(|vk| *vk == key.vk);
            if kept.is_none() && !MODIFIERS.iter().any(|m| m.0 == key.vk) {
                return false;
            }
            kept.map(|at| self.down.remove(at));
        } else if !self.down.contains(&key.vk) {
            self.down.push(key.vk);
        }
        self.waiting.push(key);
        true
    }

    /// The next keys to hand over, or `None` when it is over.
    fn next_batch(&mut self) -> Option<Vec<Key>> {
        if let Some(mut again) = self.again.take() {
            // Another trigger was among them. Its own hold goes on with what is left.
            again.append(&mut self.waiting);
            self.waiting = again;
            self.handing = false;
            return None;
        }
        if self.waiting.is_empty() {
            self.hold = None;
            self.down.clear();
            self.finisher = None;
            self.handing = false;
            return None;
        }
        Some(std::mem::take(&mut self.waiting))
    }
}

/// Another trigger is already typed. Only asked by an expansion whose own hold is over.
pub fn another_waits() -> bool {
    gate().hold.is_some()
}

/// Keeps what is typed from reaching any program until dropped or [`Hold::end`], when it goes to
/// whichever has the keyboard then.
pub struct Hold(usize);

impl Hold {
    /// `finisher` is the key still going down, whose repeats are not typing, or 0.
    pub fn begin(finisher: u16) -> Self {
        let id = gate().close(finisher);
        let _ = std::thread::Builder::new().name("typing-hold".into()).spawn(move || {
            std::thread::sleep(LONGEST_HOLD);
            end(id);
        });
        Self(id)
    }

    /// Still in force: past the limit the keys are already in the document, and nothing may be
    /// replaced around them.
    pub fn active(&self) -> bool {
        gate().hold == Some(self.0)
    }

    pub fn end(&self) {
        end(self.0);
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.end();
    }
}

fn end(id: usize) {
    {
        let mut gate = gate();
        if gate.hold != Some(id) || gate.handing {
            return;
        }
        gate.handing = true;
    }
    loop {
        // The lock is never kept while sending: the hook needs it for those very keys.
        let batch = gate().next_batch();
        let Some(batch) = batch else { return };
        let inputs: Vec<INPUT> = batch.iter().map(|key| {
            let mut flags = KEYBD_EVENT_FLAGS(0);
            if key.up { flags |= KEYEVENTF_KEYUP; }
            if key.extended { flags |= KEYEVENTF_EXTENDEDKEY; }
            if key.vk == VK_PACKET.0 {
                return input(VIRTUAL_KEY(0), key.scan, flags | KEYEVENTF_UNICODE, HANDED_OVER);
            }
            input(VIRTUAL_KEY(key.vk), key.scan, flags, HANDED_OVER)
        }).collect();
        send(&inputs);
    }
}

// ---- Sending keys -----------------------------------------------------------------------------

fn input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS, mark: usize) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: mark },
        },
    }
}

fn send(inputs: &[INPUT]) -> bool {
    inputs.is_empty()
        || unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) } as usize == inputs.len()
}

/// The scan code goes along because some programs (remote desktops, games, terminals) read
/// nothing else.
fn stroke(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    const EXTENDED: [VIRTUAL_KEY; 6] = [VK_RCONTROL, VK_RMENU, VK_LWIN, VK_RWIN, VK_INSERT, VK_LEFT];
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up { flags |= KEYEVENTF_KEYUP; }
    if EXTENDED.contains(&vk) { flags |= KEYEVENTF_EXTENDEDKEY; }
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    input(vk, scan, flags, OWN_INPUT)
}

/// The two ways programs paste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chord {
    CtrlV,
    ShiftInsert,
}

/// Sends keys as if nobody were holding Shift, Ctrl, Alt or Win, and gives those back to whoever
/// still is. A trigger ending in `:` or `@` is finished with one of them down.
fn send_bare(inputs: &[INPUT]) -> bool {
    let pressed: Vec<_> = MODIFIERS.into_iter().enumerate().filter(|(_, vk)| down(*vk)).collect();
    let mut all: Vec<INPUT> = pressed.iter().map(|(_, vk)| stroke(*vk, true)).collect();
    all.extend_from_slice(inputs);
    // In one call, so nothing lands in between.
    let sent = send(&all);
    for (at, vk) in pressed {
        let held = || HELD.load(Ordering::Acquire) & (1 << at) != 0;
        if held() {
            send(&[stroke(vk, false)]);
            // Let go at that very moment: it must not stay down.
            if !held() {
                send(&[stroke(vk, true)]);
            }
        }
    }
    sent
}

/// How the characters before the caret make room for the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// Backspace, this many times: every program that takes text knows it.
    Erase(usize),
    /// Selected with Shift + Left, so that the text takes their place and one Undo gives them
    /// back.
    Select(usize),
}

impl Room {
    fn keys(self) -> Vec<INPUT> {
        let (key, times) = match self {
            Self::Erase(times) => (VK_BACK, times),
            Self::Select(times) => (VK_LEFT, times),
        };
        let mut keys: Vec<INPUT> = (0..times).flat_map(|_| [stroke(key, false), stroke(key, true)]).collect();
        if let Self::Select(1..) = self {
            keys.insert(0, stroke(VK_LSHIFT, false));
            keys.push(stroke(VK_LSHIFT, true));
        }
        keys
    }
}

/// Makes room, and nothing else yet.
pub fn send_room(room: Room) -> bool {
    send_bare(&room.keys())
}

/// The caret to the end of what is selected.
pub fn send_right() -> bool {
    send_bare(&[stroke(VK_RIGHT, false), stroke(VK_RIGHT, true)])
}

/// Makes room and pastes, in one go.
pub fn send_paste(room: Room, chord: Chord) -> bool {
    let (with, key) = match chord {
        Chord::CtrlV => (VK_CONTROL, VK_V),
        Chord::ShiftInsert => (VK_SHIFT, VK_INSERT),
    };
    let mut inputs = room.keys();
    inputs.extend([stroke(with, false), stroke(key, false), stroke(key, true), stroke(with, true)]);
    send_bare(&inputs)
}

/// Makes room and types `text`, for programs that do not paste.
pub fn send_text(room: Room, text: &str, valid: &dyn Fn() -> bool) -> bool {
    // Sent all at once, some programs lose the end of a long text.
    const AT_ONCE: usize = 16;
    let mut inputs = room.keys();
    for c in text.chars() {
        if c == '\n' {
            inputs.extend([stroke(VK_RETURN, false), stroke(VK_RETURN, true)]);
            continue;
        }
        for unit in c.encode_utf16(&mut [0; 2]) {
            for up in [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP] {
                inputs.push(input(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE | up, OWN_INPUT));
            }
        }
    }
    for (n, some) in inputs.chunks(2 * AT_ONCE).enumerate() {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(2));
        }
        if !valid() || !send_bare(some) {
            return false;
        }
    }
    true
}

// ---- The hook ---------------------------------------------------------------------------------

/// What the hook remembers between keys. Only its thread touches it.
#[derive(Default)]
struct Watch {
    run: Run,
    writer: Writer,
    window: isize,
    revision: usize,
    mouse: Option<HHOOK>,
}

thread_local! {
    static WATCH: RefCell<Watch> = RefCell::default();
}

impl Watch {
    fn forget(&mut self) {
        self.run.reset();
        self.writer = Writer::default();
        self.watch_mouse(false);
    }

    /// A click in the middle of a trigger moves the caret away from it. The mouse is only listened
    /// to while a trigger is half typed: at any other time Khipu has no part in its movements.
    fn watch_mouse(&mut self, on: bool) {
        if on && self.mouse.is_none() {
            let module = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None) }.ok();
            self.mouse = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), module.map(Into::into), 0) }.ok();
        } else if !on && let Some(hook) = self.mouse.take() {
            let _ = unsafe { UnhookWindowsHookEx(hook) };
        }
    }

    /// A key on its way to a program.
    fn key(&mut self, info: &KBDLLHOOKSTRUCT) {
        let window = unsafe { GetForegroundWindow() };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        let revision = REVISION.active();
        if self.window != window.0 as isize || revision != Some(self.revision) {
            self.forget();
            self.window = window.0 as isize;
        }
        let Some(revision) = revision else { return };
        self.revision = revision;
        if MUTED.load(Ordering::Acquire) || pid == 0 || pid == std::process::id() {
            self.forget();
            return;
        }
        let vk = VIRTUAL_KEY(info.vkCode as u16);
        let text = match meaning(vk, down(VK_CONTROL), down(VK_MENU), down(VK_LWIN) || down(VK_RWIN)) {
            None => return,
            Some(Meaning::Reset) => return self.forget(),
            Some(Meaning::Backspace) => {
                // With an accent waiting, Backspace takes only that.
                if self.writer.accent.take().is_none() {
                    self.run.backspace();
                }
                String::new()
            }
            Some(Meaning::Text) => {
                STROKES.fetch_add(1, Ordering::AcqRel);
                self.writer.text(info, window)
            }
        };
        let library = LIBRARY.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let Some(library) = library else { return };
        if self.run.is_empty() && !text.is_empty() {
            tell(Event::Started);
        }
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            let Some(hit) = self.run.push(c, &library.triggers) else { continue };
            if chars.peek().is_some() {
                continue;
            }
            self.forget();
            Stats::bump(&STATS.matched);
            let separator = (hit.separator_bytes > 0).then_some(c);
            let mut text = hit.original;
            text.extend(separator);
            tell(Event::Trigger(Typed {
                library, revision, rule: hit.rule, text, lead: hit.lead, undone: hit.undone, separator, stroke: strokes(),
                hold: Hold::begin(info.vkCode as u16),
            }));
            return;
        }
        if meaning(vk, false, false, false) == Some(Meaning::Text) && !library.composed.is_empty() {
            tell(Event::Wrote);
        }
        self.watch_mouse(self.run.awaiting(&library.triggers));
    }
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let injected = info.flags.contains(LLKHF_INJECTED);
        // Khipu's own keys are not someone typing. Keys other programs send are: the touch and
        // on-screen keyboards, remote-support sessions, AutoHotkey.
        if !(injected && info.dwExtraInfo == OWN_INPUT) {
            let key = Key {
                vk: info.vkCode as u16,
                scan: info.scanCode as u16,
                extended: info.flags.contains(LLKHF_EXTENDED),
                up: info.flags.contains(LLKHF_UP),
            };
            let handed_over = injected && info.dwExtraInfo == HANDED_OVER;
            let waits = gate().takes(key, handed_over);
            if let Some(at) = MODIFIERS.iter().position(|vk| vk.0 == key.vk) {
                if key.up {
                    HELD.fetch_and(!(1 << at), Ordering::AcqRel);
                } else if !waits {
                    HELD.fetch_or(1 << at, Ordering::AcqRel);
                }
            }
            if waits {
                return LRESULT(1);
            }
            if !key.up {
                // Never re-entered: sending keys from here would be, so nothing here does.
                WATCH.with(|w| if let Ok(mut w) = w.try_borrow_mut() { w.key(info) });
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && matches!(wparam.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN) {
        WATCH.with(|w| if let Ok(mut w) = w.try_borrow_mut() { w.forget() });
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

// The notice says nothing about the document.
unsafe extern "system" fn focus_changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    if !FOCUS_TOLD.swap(true, Ordering::AcqRel) && !tell(Event::Focus) {
        focus_heard();
    }
    keep_hook();
}

thread_local! {
    static HOOK: RefCell<Option<(HHOOK, Instant)>> = const { RefCell::new(None) };
}

/// Windows silently drops a hook whose thread was once too slow to answer (a computer waking up,
/// a processor at its limit), and says nothing. Setting it again now and then, as the person
/// moves between windows, brings it back.
fn keep_hook() -> bool {
    const RENEW: Duration = Duration::from_secs(60);
    HOOK.with_borrow_mut(|hook| {
        if hook.is_some_and(|(_, since)| since.elapsed() < RENEW) {
            return true;
        }
        let module = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None) }.ok();
        // The new one first: no key goes unseen in between.
        let Ok(new) = (unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module.map(Into::into), 0) })
            else { return hook.is_some() };
        if let Some((old, _)) = hook.replace((new, Instant::now())) {
            let _ = unsafe { UnhookWindowsHookEx(old) };
        }
        true
    })
}

/// Watches the keyboard from this thread until it is told to quit. Asleep while nobody types.
pub(super) fn run() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
    // Every key in Windows waits for this thread, so it goes first when the processor is busy.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    if !keep_hook() {
        return;
    }
    let notices = [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_FOCUS].map(|event| unsafe {
        SetWinEventHook(event, event, None, Some(focus_changed), 0, 0, WINEVENT_OUTOFCONTEXT)
    });
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {}
    for notice in notices.into_iter().filter(|n| !n.is_invalid()) {
        let _ = unsafe { UnhookWinEvent(notice) };
    }
    if let Some((hook, _)) = HOOK.take() {
        let _ = unsafe { UnhookWindowsHookEx(hook) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(vk: u16, up: bool) -> Key {
        Key { vk, scan: 0, extended: false, up }
    }

    fn codes(keys: &[Key]) -> Vec<(u16, bool)> {
        keys.iter().map(|k| (k.vk, k.up)).collect()
    }

    #[test]
    fn keys_that_write_are_read_and_moves_start_over() {
        let a = VIRTUAL_KEY(0x41);
        assert_eq!(meaning(a, false, false, false), Some(Meaning::Text));
        // AltGr writes characters; Ctrl or Alt alone, or Win, are shortcuts.
        assert_eq!(meaning(VIRTUAL_KEY(0x32), true, true, false), Some(Meaning::Text));
        for (ctrl, alt, win) in [(true, false, false), (false, true, false), (false, false, true)] {
            assert_eq!(meaning(a, ctrl, alt, win), Some(Meaning::Reset));
        }
        assert_eq!(meaning(VK_BACK, false, false, false), Some(Meaning::Backspace));
        // Ctrl + Backspace erases a whole word.
        assert_eq!(meaning(VK_BACK, true, false, false), Some(Meaning::Reset));
        for vk in [VK_LEFT, VK_RETURN, VK_TAB, VK_DELETE, VIRTUAL_KEY(0x74)] {
            assert_eq!(meaning(vk, false, false, false), Some(Meaning::Reset));
        }
        for vk in [VK_LSHIFT, VK_CAPITAL] {
            assert_eq!(meaning(vk, false, false, false), None);
        }
    }

    #[test]
    fn keys_typed_during_an_expansion_wait_their_turn() {
        let mut gate = Gate::default();
        assert!(!gate.takes(key(1, false), false));
        gate.close(b'E' as u16);
        // Held a little long, the last key of the trigger repeats; then it comes up.
        assert!(gate.takes(key(b'E' as u16, false), false));
        assert!(!gate.takes(key(b'E' as u16, true), false));
        // A letter that was down from before comes up; Shift waits, not to cut a selection short.
        assert!(!gate.takes(key(7, true), false));
        assert!(gate.takes(key(VK_LSHIFT.0, true), false));
        for k in [key(1, false), key(1, true), key(b'E' as u16, false)] {
            assert!(gate.takes(k, false));
        }
        gate.handing = true;
        assert_eq!(codes(&gate.next_batch().unwrap()), [(VK_LSHIFT.0, true), (1, false), (1, true), (b'E' as u16, false)]);
        // On their way they pass; a new one still waits.
        assert!(!gate.takes(key(1, false), true));
        assert!(gate.takes(key(2, false), false));
        assert_eq!(codes(&gate.next_batch().unwrap()), [(2, false)]);
        // Let go while its press is on the way back: the release does not overtake it.
        assert!(gate.takes(key(2, true), false));
        assert_eq!(codes(&gate.next_batch().unwrap()), [(2, true)]);
        assert!(gate.next_batch().is_none() && gate.hold.is_none());
        assert!(!gate.takes(key(3, false), false));
    }

    #[test]
    fn a_second_trigger_among_the_waiting_keys_keeps_the_rest_in_order() {
        let mut gate = Gate::default();
        gate.close(9);
        for vk in 1..=4 {
            gate.takes(key(vk, false), false);
        }
        gate.handing = true;
        assert_eq!(gate.next_batch().unwrap().len(), 4);
        assert!(!gate.takes(key(1, false), true) && !gate.takes(key(2, false), true));
        let second = gate.close(2);
        assert!(gate.takes(key(3, false), true) && gate.takes(key(4, false), true));
        assert!(gate.takes(key(5, false), false));
        assert!(gate.next_batch().is_none());
        assert_eq!(gate.hold, Some(second));
        assert_eq!(codes(&gate.waiting), [(3, false), (4, false), (5, false)]);
        assert_eq!(gate.next_batch().unwrap().len(), 3);
    }
}
