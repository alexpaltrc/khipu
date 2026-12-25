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

//! How the caret blinks: at the pace set in Windows, and for as long as Windows blinks one that
//! nobody touches. After that it stays lit, and a field left alone asks for nothing.

use std::time::Duration;

/// How long each blink lasts and how many there are. `None` where it does not blink.
pub(super) fn blinks() -> Option<(Duration, u32)> {
    let (pace, patience) = asked();
    let turns = (patience / pace.max(1)).max(2);
    // An even number of them ends as it began, lit.
    (pace > 0 && pace != u32::MAX).then_some((Duration::from_millis(pace.into()), turns.next_multiple_of(2)))
}

#[cfg(all(windows, not(any(test, feature = "studio"))))]
fn asked() -> (u32, u32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetCaretBlinkTime, SPI_GETCARETTIMEOUT, SystemParametersInfoW};
    let mut patience = USUAL.1;
    // SAFETY: both only read a setting; the second writes one `u32`, in `patience`, which outlives it.
    unsafe {
        // Where it cannot be read, what Windows has out of the box.
        let _ = SystemParametersInfoW(SPI_GETCARETTIMEOUT, 0, Some((&raw mut patience).cast()), Default::default());
        (GetCaretBlinkTime(), patience)
    }
}

#[cfg(any(not(windows), test, feature = "studio"))]
fn asked() -> (u32, u32) {
    USUAL
}

/// Windows' own, out of the box: a blink of 530 ms, for five seconds.
const USUAL: (u32, u32) = (530, 5000);
