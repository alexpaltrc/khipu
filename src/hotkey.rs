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

//! The global shortcut that opens the search window, and the capture that changes it.
//!
//! The search window is opened by [`crate::shell`], and the chosen expansion goes back
//! into the window it was opened over through [`crate::native_insert`].
//!
//! **One thread owns everything here.** Windows delivers a hot key to the thread that registered
//! it, and calls a low-level hook on the thread that installed it, so the registration, the mouse
//! hook and the capture hooks all live on one thread parked in `GetMessageW`, costing nothing at
//! rest. The interface talks to it through [`HotkeyWatch`]: commands go in through a channel and
//! a posted message that wakes the thread; presses and capture progress come back as [`Event`]s,
//! each with a wake, so the interface hears of it at once.
//!
//! **A shortcut is a key or a mouse button, with modifiers.** A key is registered with
//! `RegisterHotKey`, which is first come, first served: if another program owns it, that is said,
//! and the shortcut that worked before stays. Windows has no such registration for mouse buttons,
//! so those are watched by a `WH_MOUSE_LL` hook, installed only while a button is the shortcut.
//!
//! What a shortcut is, how it is kept and how it is named are in `hotkey/shortcut.rs`.
//!
//! **Capturing swallows the keys.** While the Settings box is listening, a keyboard hook takes
//! every key before anything else sees it — Alt+Space does not open anything, Win does not open
//! Start — and keeps swallowing until the last key it took has been let go, so no window is left
//! holding the release of a press it never saw.

mod shortcut;

pub use shortcut::{Button, CANDIDATES, DEFAULT, Input, Shortcut, mods_text};
use shortcut::{MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_ESCAPE, is_modifier, modifier_bit};

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use crate::hook::Hook;
use crate::typing_watch::Hold;
use crate::wake::Wake;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_NONAME;
use windows::Win32::UI::WindowsAndMessaging::{WH_KEYBOARD_LL, WH_MOUSE_LL};

/// Arbitrary; only has to be unique within this process.
const HOTKEY_ID: i32 = 0xE59A;

/// Posted to the thread to say a command is waiting in its channel.
const WM_COMMAND_READY: u32 = 0x8000 + 0x51; // WM_APP + n
/// Posted by the mouse hook: the shortcut's button was pressed. Handled in the loop rather than in
/// the hook, so the hook returns at once.
const WM_MOUSE_PRESSED: u32 = 0x8000 + 0x52;
/// Posted by the capture hooks once the capture is over and every key it took is released.
const WM_CAPTURE_DRAINED: u32 = 0x8000 + 0x53;
/// Posted by [`step_aside`]: give the shortcut up, or take it back, as [`ASIDE`] now says.
const WM_STEP_ASIDE: u32 = 0x8000 + 0x54;

/// Posted by [`renew_hooks`].
const WM_RENEW: u32 = 0x8000 + 0x55;

/// Set while Khipu Dev is open (see `coexist`): the shortcut is left free for it. Read by the
/// thread when it starts, so a step aside that comes first is not missed.
static ASIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The thread to tell, once there is one.
static THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Lets go of the shortcut while Khipu Dev is open, and takes it back when Dev closes.
pub fn step_aside(aside: bool) {
    use std::sync::atomic::Ordering;
    ASIDE.store(aside, Ordering::SeqCst);
    tell_thread(WM_STEP_ASIDE);
}

/// The hooks may be gone: see [`crate::hook`]. Nothing to do unless the shortcut is a mouse button.
pub fn renew_hooks() {
    tell_thread(WM_RENEW);
}

fn tell_thread(message: u32) {
    let thread = THREAD.load(std::sync::atomic::Ordering::SeqCst);
    if thread != 0 {
        post_to(thread, message);
    }
}

fn aside() -> bool {
    ASIDE.load(std::sync::atomic::Ordering::SeqCst)
}

/// Whether the thread holds the shortcut right now; false until there is a thread.
static HOLDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Returns once the shortcut is free for Dev, or after a second if the thread does not answer.
pub fn wait_released() {
    let until = std::time::Instant::now() + Duration::from_secs(1);
    while HOLDING.load(std::sync::atomic::Ordering::SeqCst) && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// What the thread reports.
pub enum Event {
    /// The shortcut was pressed, over this field if there was one. What is typed from then on waits
    /// in the [`Hold`], for the window that is about to open.
    Pressed(Option<crate::native_insert::Target>, Hold),
    /// While capturing: the modifiers held right now, to show as they are pressed.
    Held(u32),
    /// The capture is over, with this.
    Captured(Shortcut),
    /// The capture is over, with nothing: Esc.
    Cancelled,
}

enum Command {
    /// Claim the first of these that is free, giving up whatever is held now; if none is, keep
    /// what is held now. Replies with the one won.
    Claim(Vec<Shortcut>, Sender<Option<Shortcut>>),
    BeginCapture,
    EndCapture,
}

pub struct HotkeyWatch {
    events: Receiver<Event>,
    commands: Sender<Command>,
    thread: u32,
    /// What actually opens the window now, if anything does.
    pub current: Option<Shortcut>,
}

impl HotkeyWatch {
    /// Everything that has happened since the last time this was asked.
    pub fn take_events(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }

    /// Makes the first of `wanted` that is free the shortcut, and says which one that was. `None`
    /// means none was, and the one held before is still the shortcut.
    pub fn claim(&mut self, wanted: &[Shortcut]) -> Option<Shortcut> {
        let (reply, answer) = std::sync::mpsc::channel();
        self.send(Command::Claim(wanted.to_vec(), reply));
        // The thread answers in well under a millisecond; the wait is bounded only so that a
        // thread that somehow died cannot hang the interface.
        let won = answer.recv_timeout(Duration::from_secs(1)).ok().flatten();
        if won.is_some() {
            self.current = won;
        }
        won
    }

    pub fn begin_capture(&self) {
        self.send(Command::BeginCapture);
    }

    pub fn end_capture(&self) {
        self.send(Command::EndCapture);
    }

    fn send(&self, command: Command) {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
        if self.commands.send(command).is_ok() {
            let _ = unsafe { PostThreadMessageW(self.thread, WM_COMMAND_READY, WPARAM(0), LPARAM(0)) };
        }
    }
}

#[cfg(test)]
impl HotkeyWatch {
    /// One that asks Windows for nothing: whatever is claimed is free, except `taken`.
    pub fn idle(taken: Shortcut) -> Self {
        let (_, events) = std::sync::mpsc::channel();
        let (commands, inbox) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for command in inbox {
                if let Command::Claim(wanted, reply) = command {
                    let _ = reply.send(wanted.into_iter().find(|shortcut| *shortcut != taken));
                }
            }
        });
        Self { events, commands, thread: 0, current: Some(DEFAULT) }
    }
}

/// Stops the window underneath from reading our shortcut as a bare tap of its modifier.
///
/// Alt+Space is a chord, but the window that has the keyboard only ever sees half of it:
/// `RegisterHotKey` swallows the Space, so from that window's point of view Alt went down and, a
/// moment later, Alt came up with nothing at all in between. That is the definition of "Alt was
/// tapped", and a Windows app answers it by activating its menu bar. From then on everything
/// arrives in that window is read as a menu shortcut instead of as text — in Notepad the letter
/// "e" is the settings gear, which is exactly why picking an expansion once opened Notepad's
/// settings and inserted nothing at all. Win does the same with the Start menu.
///
/// One keystroke is enough to fix it, sent while the modifier is still held: the chord stops being
/// "Alt on its own", so the release means nothing. `VK_NONAME` is Microsoft's own reserved no-op
/// code — no keyboard can produce it, so nothing has a reason to be listening for it.
fn break_modifier_tap() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    };

    let event = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_NONAME,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: crate::typing_watch::OWN_INPUT,
            },
        },
    };

    let events = [event(KEYBD_EVENT_FLAGS(0)), event(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&events, std::mem::size_of::<INPUT>() as i32) };
}

/// The field the shortcut was pressed over. A program still opening can have the keyboard nowhere
/// for an instant: it is asked again for a moment, as long as the same window is in front.
fn pressed_over() -> Option<crate::native_insert::Target> {
    use crate::native_insert::Target;
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let window = unsafe { GetForegroundWindow() };
    let target = Target::capture();
    break_modifier_tap();
    target.or_else(|| {
        (0..6).find_map(|_| {
            std::thread::sleep(Duration::from_millis(10));
            Target::capture().filter(|target| target.window() == window)
        })
    })
}

/// A capture in progress, or finished and waiting for its keys to come up.
struct Capture {
    held: u32,
    /// Keys whose press was swallowed, so their release must be too. One bit per virtual key.
    swallowed: [u64; 4],
    /// The same for the one mouse button that ended the capture.
    swallowed_button: Option<Button>,
    done: bool,
}

impl Capture {
    fn drained(&self) -> bool {
        self.swallowed == [0; 4] && self.swallowed_button.is_none()
    }
}

/// What the hooks need, which they cannot be handed: a hook procedure is a bare function. Only the
/// thread that owns the hooks ever touches it, since that is the thread Windows calls them on.
struct HookState {
    thread: u32,
    events: Sender<Event>,
    wake: Wake,
    /// The shortcut's button, when the shortcut is a mouse button.
    trigger: Option<(u32, Button)>,
    /// The shortcut's button went down and was swallowed; its release must be too.
    trigger_down: bool,
    capture: Option<Capture>,
}

thread_local! {
    static HOOK: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

fn tell_to(events: &Sender<Event>, wake: &Wake, event: Event) {
    let _ = events.send(event);
    wake.wake();
}

fn post_to(thread: u32, message: u32) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
    let _ = unsafe { PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0)) };
}

fn bit(swallowed: &mut [u64; 4], vk: u32, on: bool) -> bool {
    let (word, mask) = ((vk as usize >> 6) & 3, 1u64 << (vk & 63));
    let was = swallowed[word] & mask != 0;
    if on {
        swallowed[word] |= mask;
    } else {
        swallowed[word] &= !mask;
    }
    was
}

/// The modifiers held right now, read from the keyboard's state.
fn held_now() -> u32 {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let down = |vk: i32| unsafe { GetAsyncKeyState(vk) } < 0;
    let mut mods = 0;
    if down(0x11) {
        mods |= MOD_CONTROL;
    }
    if down(0x10) {
        mods |= MOD_SHIFT;
    }
    if down(0x12) {
        mods |= MOD_ALT;
    }
    if down(0x5B) || down(0x5C) {
        mods |= MOD_WIN;
    }
    mods
}

unsafe extern "system" fn keyboard_hook(
    code: i32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, KBDLLHOOKSTRUCT, LLKHF_UP};

    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let up = info.flags.0 & LLKHF_UP.0 != 0;
        // Keys sent by a program count the same as keys pressed by hand, on purpose: the software
        // behind a mouse or keyboard with extra buttons makes those buttons send a key, F13 or the
        // like, and that is exactly what somebody setting this shortcut is pressing. Only our own
        // no-op key is left out (see [`break_modifier_tap`]).
        let swallow = info.vkCode != u32::from(VK_NONAME.0)
            && HOOK.with_borrow_mut(|state| {
                let Some(state) = state.as_mut() else { return false };
                let HookState { thread, events, wake, capture, .. } = state;
                let Some(capture) = capture.as_mut() else { return false };
                let tell = |event| tell_to(events, wake, event);
                let post = |message| post_to(*thread, message);
                let vk = info.vkCode & 0xFF;
                if up {
                    // Only what this capture took the press of: anything else was already down
                    // before it began, and its owner is waiting for the release.
                    let was = bit(&mut capture.swallowed, vk, false);
                    if was && !capture.done {
                        capture.held &= !modifier_bit(vk);
                        let held = capture.held;
                        tell(Event::Held(held));
                    }
                    if was && capture.done && capture.drained() {
                        post(WM_CAPTURE_DRAINED);
                    }
                    return was;
                }
                if capture.done {
                    // Over, and only waiting for releases; a new press is somebody typing again.
                    return false;
                }
                bit(&mut capture.swallowed, vk, true);
                if is_modifier(vk) {
                    capture.held |= modifier_bit(vk);
                    let held = capture.held;
                    tell(Event::Held(held));
                } else if vk == VK_ESCAPE {
                    capture.done = true;
                    tell(Event::Cancelled);
                } else {
                    let shortcut = Shortcut { mods: capture.held, input: Input::Key(vk) };
                    // Something that would take away a key people type with is not taken; the
                    // box goes on listening.
                    if shortcut.is_usable() {
                        capture.done = true;
                        tell(Event::Captured(shortcut));
                    }
                }
                true
            });
        if swallow {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_hook(
    code: i32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, MSLLHOOKSTRUCT, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_XBUTTONDOWN,
        WM_XBUTTONUP, XBUTTON1,
    };

    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let x_button = if (info.mouseData >> 16) as u16 == XBUTTON1 { Button::X1 } else { Button::X2 };
        let message = wparam.0 as u32;
        let (button, up) = match message {
            WM_MBUTTONDOWN => (Some(Button::Middle), false),
            WM_MBUTTONUP => (Some(Button::Middle), true),
            WM_XBUTTONDOWN => (Some(x_button), false),
            WM_XBUTTONUP => (Some(x_button), true),
            // Left and right clicks, the wheel and movement always go through: clicking anywhere
            // else is how a capture is abandoned.
            _ => (None, false),
        };
        let swallow = match button {
            Some(button) => HOOK.with_borrow_mut(|state| {
                let Some(state) = state.as_mut() else { return false };
                let HookState { thread, events, wake, trigger, trigger_down, capture } = state;
                let tell = |event| tell_to(events, wake, event);
                let post = |message| post_to(*thread, message);
                if let Some(capture) = capture.as_mut() {
                    if up {
                        if capture.swallowed_button == Some(button) {
                            capture.swallowed_button = None;
                            if capture.done && capture.drained() {
                                post(WM_CAPTURE_DRAINED);
                            }
                            return true;
                        }
                        return false;
                    }
                    if capture.done {
                        return false;
                    }
                    capture.done = true;
                    capture.swallowed_button = Some(button);
                    let shortcut = Shortcut { mods: capture.held, input: Input::Mouse(button) };
                    tell(Event::Captured(shortcut));
                    return true;
                }
                let Some((mods, wanted)) = *trigger else { return false };
                if wanted != button {
                    return false;
                }
                if up {
                    return std::mem::take(trigger_down);
                }
                if held_now() != mods {
                    return false;
                }
                *trigger_down = true;
                post(WM_MOUSE_PRESSED);
                true
            }),
            _ => false,
        };
        if swallow {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

type Called = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

/// The hooks this thread has installed, kept to what is needed right now.
#[derive(Default)]
struct Hooks {
    keyboard: Hook,
    mouse: Hook,
}

impl Hooks {
    /// `again`: also those that are there, which Windows may have dropped (see [`crate::hook`]).
    fn sync(&mut self, again: bool) {
        let (want_keyboard, want_mouse) = HOOK.with_borrow(|state| {
            let state = state.as_ref();
            let capturing = state.is_some_and(|s| s.capture.is_some());
            (capturing, capturing || state.is_some_and(|s| s.trigger.is_some()))
        });
        for (hook, want, id, called) in [
            (&mut self.keyboard, want_keyboard, WH_KEYBOARD_LL, keyboard_hook as Called),
            (&mut self.mouse, want_mouse, WH_MOUSE_LL, mouse_hook),
        ] {
            match (hook.is_set(), want) {
                (false, true) => hook.set(id, Some(called)),
                (true, false) => hook.unset(),
                (true, true) if again => hook.set(id, Some(called)),
                _ => {}
            }
        }
    }
}

/// Makes `shortcut` the one that opens the window. False if another program has it.
fn take(shortcut: Shortcut) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT};
    match shortcut.input {
        Input::Key(vk) => unsafe {
            RegisterHotKey(None, HOTKEY_ID, HOT_KEY_MODIFIERS(shortcut.mods) | MOD_NOREPEAT, vk).is_ok()
        },
        Input::Mouse(button) => {
            HOOK.with_borrow_mut(|state| {
                if let Some(state) = state.as_mut() {
                    state.trigger = Some((shortcut.mods, button));
                }
            });
            true
        }
    }
}

fn release() {
    use windows::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey;
    let _ = unsafe { UnregisterHotKey(None, HOTKEY_ID) };
    HOOK.with_borrow_mut(|state| {
        if let Some(state) = state.as_mut() {
            state.trigger = None;
        }
    });
}

/// Starts the thread and claims `preferred`, or the first of [`CANDIDATES`] that is free if it is
/// not. The thread stays even when nothing could be claimed, so a shortcut can still be chosen in
/// Settings.
pub fn start(wake: &Wake, preferred: Option<Shortcut>) -> HotkeyWatch {
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, PeekMessageW, MSG, PM_NOREMOVE, WM_HOTKEY, WM_USER};

    let (events_tx, events) = std::sync::mpsc::channel();
    let (commands, inbox) = std::sync::mpsc::channel::<Command>();
    let (ready_tx, ready) = std::sync::mpsc::channel();
    let wake = wake.clone();
    let wanted: Vec<Shortcut> = match preferred {
        Some(shortcut) if shortcut != DEFAULT => std::iter::once(shortcut).chain(CANDIDATES).collect(),
        _ => CANDIDATES.to_vec(),
    };

    // Registered on the thread that pumps for it: Windows delivers WM_HOTKEY to the queue of the
    // thread that made the call, and calls a low-level hook on the thread that installed it.
    std::thread::spawn(move || {
        let mut msg = MSG::default();
        // A thread has no message queue until it asks for one, and `PostThreadMessageW` to a
        // thread without one is lost.
        unsafe {
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        }
        let thread = unsafe { GetCurrentThreadId() };
        HOOK.with_borrow_mut(|state| {
            *state = Some(HookState {
                thread,
                events: events_tx,
                wake,
                trigger: None,
                trigger_down: false,
                capture: None,
            })
        });
        let mut hooks = Hooks::default();
        THREAD.store(thread, std::sync::atomic::Ordering::SeqCst);
        // Stepped aside already: the preferred one is the shortcut, taken once Dev closes.
        let won = if aside() { wanted.first().copied() } else { wanted.into_iter().find(|shortcut| take(*shortcut)) };
        hooks.sync(false);
        let _ = ready_tx.send((thread, won));
        let mut current = won;
        let mut held = !aside();
        HOLDING.store(held, std::sync::atomic::Ordering::SeqCst);

        let tell = |event: Event| HOOK.with_borrow(|state| state.as_ref().map(|s| tell_to(&s.events, &s.wake, event)));
        let capturing = || HOOK.with_borrow(|state| state.as_ref().is_some_and(|s| s.capture.is_some()));

        // `GetMessageW` blocks until something arrives, so this thread costs nothing at rest.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            match msg.message {
                WM_HOTKEY if msg.wParam.0 as i32 == HOTKEY_ID && !capturing() => {
                    // The rest on this thread too: it has to reach the window underneath while that
                    // window still has the keyboard — a moment later it will be ours.
                    let hold = Hold::begin((msg.lParam.0 >> 16) as u16);
                    tell(Event::Pressed(pressed_over(), hold));
                }
                WM_MOUSE_PRESSED => {
                    let hold = Hold::begin(0);
                    tell(Event::Pressed(pressed_over(), hold));
                }
                WM_STEP_ASIDE => {
                    match (aside(), held) {
                        (true, true) => release(),
                        (false, false) => {
                            if let Some(shortcut) = current {
                                take(shortcut);
                            }
                        }
                        _ => {}
                    }
                    held = !aside();
                    HOLDING.store(held, std::sync::atomic::Ordering::SeqCst);
                    hooks.sync(false);
                }
                WM_RENEW => hooks.sync(true),
                WM_CAPTURE_DRAINED => {
                    HOOK.with_borrow_mut(|state| {
                        if let Some(state) = state.as_mut()
                            && state.capture.as_ref().is_some_and(|c| c.done && c.drained())
                        {
                            state.capture = None;
                        }
                    });
                    hooks.sync(false);
                }
                WM_COMMAND_READY => {
                    for command in inbox.try_iter() {
                        match command {
                            Command::Claim(list, reply) if !held => {
                                // Nothing to register while Dev has the keyboard: the first one
                                // asked for is the shortcut, taken when Dev closes.
                                current = list.first().copied().or(current);
                                let _ = reply.send(list.first().copied());
                            }
                            Command::Claim(list, reply) => {
                                release();
                                let won = list.into_iter().find(|shortcut| take(*shortcut));
                                match won {
                                    Some(shortcut) => current = Some(shortcut),
                                    // Nothing new could be had: back to the one held before, which
                                    // was free a moment ago.
                                    None => {
                                        if let Some(previous) = current {
                                            take(previous);
                                        }
                                    }
                                }
                                let _ = reply.send(won);
                            }
                            Command::BeginCapture => HOOK.with_borrow_mut(|state| {
                                if let Some(state) = state.as_mut()
                                    && state.capture.is_none()
                                {
                                    state.capture = Some(Capture {
                                        held: 0,
                                        swallowed: [0; 4],
                                        swallowed_button: None,
                                        done: false,
                                    });
                                }
                            }),
                            Command::EndCapture => HOOK.with_borrow_mut(|state| {
                                if let Some(state) = state.as_mut()
                                    && let Some(capture) = state.capture.as_mut()
                                {
                                    capture.done = true;
                                    if capture.drained() {
                                        state.capture = None;
                                    }
                                }
                            }),
                        }
                    }
                    hooks.sync(false);
                }
                _ => {}
            }
        }
    });

    let (thread, current) = ready.recv().unwrap_or((0, None));
    HotkeyWatch { events, commands, thread, current }
}
