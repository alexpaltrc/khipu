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

//! Hearing about appearance and display changes from Windows instead of asking repeatedly.
//!
//! Windows announces a light/dark switch, an accent-colour change and its animation-effects switch
//! by broadcasting messages to every **top-level** window. Receiving them needs a window and a
//! message loop, and most of the time Khipu has no window open — so this creates its own: a top-level
//! window that is zero-sized, never shown, and marked as a tool window so it stays out of the
//! taskbar and out of Alt-Tab. It sits on its own thread blocked inside `GetMessageW`, which costs
//! nothing at all until a message arrives.
//!
//! The obvious choice — a *message-only* window, parented to `HWND_MESSAGE` — is the wrong one
//! here, and silently so: those windows are excluded from broadcasts by design, so the listener
//! would run forever and simply never hear anything.
//!
//! When one does, the handler sets a flag and wakes the interface. The interface then re-reads the
//! registry **once**, in response to something that really happened, instead of every two seconds
//! on the chance that it might have.
//!
//! The same window hears that the computer woke up or the session was unlocked, and has the hooks set
//! again (`hook.rs`).
//!
//! If any of this fails — a class that will not register, a window that will not create — the
//! caller gets `None` and falls back to the timer it used before. An appearance that updates a
//! couple of seconds late is a far better outcome than one that never updates at all.

use crate::wake::Wake;
use crate::wide;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
    TranslateMessage, MSG, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

/// Sent when a system-wide setting changes. The one we care about identifies itself by name in
/// `lParam`; every other settings change is ignored so a mouse-speed tweak doesn't cost a registry
/// read.
const WM_SETTINGCHANGE: u32 = 0x001A;
/// Sent when the visual style changes.
const WM_THEMECHANGED: u32 = 0x031A;
/// Sent by the desktop window manager when the user picks a different accent colour.
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;
const WM_DISPLAYCHANGE: u32 = 0x007E;
const WM_POWERBROADCAST: u32 = 0x0218;
const PBT_APMRESUMEAUTOMATIC: usize = 0x12;
/// Only sent to a window that asked, with `WTSRegisterSessionNotification`.
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WTS_CONSOLE_CONNECT: usize = 1;
const WTS_REMOTE_CONNECT: usize = 3;
const WTS_SESSION_UNLOCK: usize = 8;

/// The name Windows uses for "the light/dark and accent colour set changed".
const IMMERSIVE_COLOR_SET: &str = "ImmersiveColorSet";

struct Shared {
    changed: Arc<AtomicBool>,
    wake: Wake,
}

/// The window procedure is a bare function pointer with nowhere to hang state, so what it needs
/// lives here. Written once, before the window that could call it exists.
static SHARED: OnceLock<Shared> = OnceLock::new();

/// A live subscription to Windows' appearance notifications.
pub struct ThemeWatch {
    changed: Arc<AtomicBool>,
}

impl ThemeWatch {
    /// Starts listening. Returns `None` if the hidden window could not be created, in which case
    /// the caller should keep polling.
    ///
    /// `wake` is called whenever something arrives, so a change is picked up immediately, also
    /// with no window open.
    pub fn start(wake: Wake) -> Option<Self> {
        let changed = Arc::new(AtomicBool::new(false));

        // If this is somehow called twice, the second caller shares the first one's flag rather
        // than quietly listening to nothing.
        if SHARED
            .set(Shared {
                changed: Arc::clone(&changed),
                wake,
            })
            .is_err()
        {
            return SHARED.get().map(|s| Self {
                changed: Arc::clone(&s.changed),
            });
        }

        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<bool>();

        // The window must be created on the thread that pumps its messages, so both happen here.
        // The thread is deliberately never joined: it lives as long as the process, and blocks in
        // `GetMessageW` the entire time.
        std::thread::Builder::new()
            .name("theme-watch".to_string())
            .spawn(move || {
                let created = unsafe { create_listener_window() };
                let _ = ready_tx.send(created.is_some());
                if created.is_none() {
                    return;
                }
                unsafe { pump_messages() };
            })
            .ok()?;

        // Wait for the window to exist before promising the caller it can stop polling.
        match ready_rx.recv_timeout(std::time::Duration::from_secs(2)) {
            Ok(true) => Some(Self { changed }),
            _ => None,
        }
    }

    /// Whether an appearance change arrived since the last time this was asked. Clears the flag.
    ///
    /// This is a single atomic swap — the whole point of the exercise is that the common answer,
    /// "nothing happened", costs nothing to obtain.
    pub fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }
}

unsafe fn create_listener_window() -> Option<HWND> {
    unsafe {
        let hinstance = GetModuleHandleW(None).ok()?;
        let class_name = wide("Khipu Appearance Watch");

        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        // A zero atom means the class could not be registered.
        if RegisterClassW(&class) == 0 {
            return None;
        }

        let window = CreateWindowExW(
            // A tool window never appears in the taskbar or in Alt-Tab, which is what keeps this
            // invisible to the user despite being a real top-level window.
            WS_EX_TOOLWINDOW,
            PCWSTR(class_name.as_ptr()),
            PCWSTR::null(),
            // Created without WS_VISIBLE and never shown, so it is never drawn anywhere.
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .ok()?;
        // Without it, the hooks are still renewed as the person moves between windows.
        let _ = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
        Some(window)
    }
}

/// The computer woke up, or the person is back in this session.
fn is_return(message: u32, wparam: usize) -> bool {
    match message {
        WM_POWERBROADCAST => wparam == PBT_APMRESUMEAUTOMATIC,
        WM_WTSSESSION_CHANGE => matches!(wparam, WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT | WTS_SESSION_UNLOCK),
        _ => false,
    }
}

unsafe fn pump_messages() {
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Reads the NUL-terminated wide string `lParam` points at, and says whether it names the colour
/// set. A null or unreadable pointer simply means "not the message we want".
unsafe fn is_immersive_color_set(lparam: LPARAM) -> bool {
    unsafe {
        let ptr = lparam.0 as *const u16;
        if ptr.is_null() {
            return false;
        }
        // Bounded so a malformed broadcast can't walk off into unmapped memory.
        let mut len = 0usize;
        while len < 64 && *ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        String::from_utf16_lossy(slice) == IMMERSIVE_COLOR_SET
    }
}

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let appearance_changed = match message {
            WM_DWMCOLORIZATIONCOLORCHANGED | WM_THEMECHANGED | WM_DISPLAYCHANGE => true,
            // Work-area and contrast changes can alter the tray's size/colours without changing the
            // app palette. SPI_SETLOGICALDPIOVERRIDE is used by Windows' display-scale setting.
            // SPI_SETCLIENTAREAANIMATION is the «Efectos de animación» switch.
            WM_SETTINGCHANGE => is_immersive_color_set(lparam)
                || matches!(wparam.0, 0x002F | 0x0043 | 0x009F | 0x1043),
            _ => false,
        };

        if appearance_changed
            && let Some(shared) = SHARED.get()
        {
            shared.changed.store(true, Ordering::Relaxed);
            // Wakes the interface even when it is hidden in the tray, so the palette is already
            // correct the moment the window is shown again.
            shared.wake.wake();
        }

        if is_return(message, wparam.0) {
            crate::typing_watch::renew_hook();
            crate::hotkey::renew_hooks();
        }

        DefWindowProcW(hwnd, message, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_waking_up_and_coming_back_renew_the_hooks() {
        assert!(is_return(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC));
        assert!(is_return(WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK));
        // Going to sleep, locking, and the battery.
        assert!(!is_return(WM_POWERBROADCAST, 0x4) && !is_return(WM_WTSSESSION_CHANGE, 0x7) && !is_return(WM_POWERBROADCAST, 0xA));
        assert!(!is_return(WM_SETTINGCHANGE, WTS_SESSION_UNLOCK));
    }
}
