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

//! What GPUI does not tell the IME: that the field it was composing for has lost the keyboard.
//!
//! Windows' own boxes end the composition there. GPUI only does when nothing can be written any more,
//! so on the way from one field to another the IME would go on, and write in the second everything it
//! had already left in the first.

/// Has the IME forget what it was composing. The field keeps the letters it had; asked to finish
/// instead, the IME would write them where the keyboard is by now.
#[cfg(all(windows, not(any(test, feature = "studio"))))]
pub(super) fn forget(window: &gpui::Window, cx: &gpui::App) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::Ime::{CPS_CANCEL, ImmGetContext, ImmNotifyIME, ImmReleaseContext, NI_COMPOSITIONSTR};

    let Ok(RawWindowHandle::Win32(handle)) = HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) else { return };
    let window = handle.hwnd.get();
    // The IME answers at once, through the window, which can only hear it when nobody is using the app.
    cx.spawn(async move |_| {
        let window = HWND(window as *mut _);
        // SAFETY: a window that is gone by now has no context, and the one it has is given back.
        unsafe {
            let context = ImmGetContext(window);
            if !context.is_invalid() {
                // Where there is nothing being composed any more, it does nothing.
                let _ = ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
                let _ = ImmReleaseContext(window, context);
            }
        }
    })
    .detach();
}

#[cfg(any(not(windows), test, feature = "studio"))]
pub(super) fn forget(_: &gpui::Window, _: &gpui::App) {}
