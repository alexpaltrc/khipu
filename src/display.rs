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

//! What suits a screen: how large a window may be on it, where it may stand, and how large the
//! letters are.
//!
//! The same folder is carried from a desktop monitor to a laptop and back, and monitors come and go.
//! The window must not open larger than the screen it lands on, nor where no screen is any more, and
//! a short screen gets slightly smaller letters.
//!
//! Sizes are GPUI's pixels, which Windows' own scaling turns into the screen's: a laptop at 150 %
//! reports fewer of them than it has, which is the number that says how much room there is.
//!
//! **Not here:** which screen a window opens on, and remembering where it was (`crate::shell`).

use gpui::{Bounds, Pixels, Size, point, px, size};

/// The size the main window opens at the first time. Wide enough for the editor to keep its preview
/// beside the form; on a smaller screen, [`fit`] has the last word.
pub const DEFAULT_SIZE: Size<Pixels> = size(px(1240.0), px(840.0));
/// The smallest it may be. The height is the editor's: at 480 its text box is down to two lines
/// above Guardar, and at 540 it has room for about five.
pub const MIN_SIZE: Size<Pixels> = size(px(620.0), px(540.0));

/// How much to scale the letters, given the height of the screen without its taskbar. Whoever asked
/// Windows for larger text gets it on top of this.
///
/// The sizes themselves are Windows 11's own, so on any ordinary screen this is exactly 1. Only a
/// short laptop panel pulls it in, and only slightly: a tenth smaller buys back a row or two without
/// making anything hard to read.
pub fn text_scale(work_height: Pixels) -> f32 {
    const SMALL: Pixels = px(700.0);
    const ROOMY: Pixels = px(900.0);
    0.9 + 0.1 * ((work_height - SMALL) / (ROOMY - SMALL)).clamp(0.0, 1.0)
}

/// Where `window` goes on a screen whose free part is `area`: exactly where it is if it fits, and
/// otherwise as little smaller and as little further in as it takes.
///
/// A ceiling and a floor. Too large is a nuisance that can be dragged back; too small has no edges
/// left to grab. On a screen too small for even the smallest, the screen wins.
pub fn fit(window: Bounds<Pixels>, area: Bounds<Pixels>) -> Bounds<Pixels> {
    let size = window.size.min(&area.size.map(|side| side * 0.94)).max(&MIN_SIZE.min(&area.size));
    let last = area.bottom_right() - point(size.width, size.height);
    Bounds { origin: window.origin.min(&last).max(&area.origin), size }
}

/// Puts a window in front of whatever the person is looking at, and gives it the keyboard.
///
/// `SetForegroundWindow` on its own is not enough and never was. Windows only grants the foreground
/// to a process that owns the last input event, and a click on a tray icon is input to the shell,
/// not to us — so the call is silently ignored and the window comes back *behind* everything, which
/// is exactly what happens on a busy desktop with a dozen windows open. Briefly attaching to the
/// input queue of whatever is currently in front makes Windows treat the request as coming from the
/// foreground application, which is the long-standing way to do this honestly.
pub fn bring_to_front(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::SetActiveWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, SetForegroundWindow,
        ShowWindow, SW_RESTORE, SW_SHOW,
    };

    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }

        let foreground = GetForegroundWindow();
        let ours = GetCurrentThreadId();
        let theirs = GetWindowThreadProcessId(foreground, None);
        let borrowed = theirs != 0 && theirs != ours;
        if borrowed {
            let _ = AttachThreadInput(theirs, ours, true);
        }
        let _ = SetForegroundWindow(hwnd);
        let _ = BringWindowToTop(hwnd);
        let _ = SetActiveWindow(hwnd);
        if borrowed {
            let _ = AttachThreadInput(theirs, ours, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds { origin: point(px(x), px(y)), size: size(px(width), px(height)) }
    }

    /// A second screen to the left of the first, so that nothing may count from zero.
    fn area() -> Bounds<Pixels> {
        at(-1000.0, 0.0, 1000.0, 700.0)
    }

    #[test]
    fn a_window_from_a_larger_screen_comes_back_inside_this_one() {
        assert_eq!(fit(at(-1400.0, 900.0, 1400.0, 1100.0), area()), at(-1000.0, 42.0, 940.0, 658.0));
    }

    #[test]
    fn a_window_too_small_to_use_grows_to_the_minimum() {
        assert_eq!(fit(at(-900.0, 80.0, 200.0, 150.0), area()).size, MIN_SIZE);
        // Unless the screen itself is smaller.
        let tiny = at(0.0, 0.0, 600.0, 500.0);
        assert_eq!(fit(at(0.0, 0.0, 200.0, 150.0), tiny), tiny);
    }

    #[test]
    fn a_window_that_fits_is_left_where_it_is() {
        let window = at(-950.0, 50.0, 700.0, 560.0);
        assert_eq!(fit(window, area()), window);
    }

    #[test]
    fn letters_shrink_only_on_a_short_screen() {
        assert_eq!(text_scale(px(1040.0)), 1.0);
        assert_eq!(text_scale(px(500.0)), 0.9);
    }
}
