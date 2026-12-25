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

//! The icons a window wears, by its `HWND`: GPUI opens windows without one.
//!
//! **Not here:** what the icon looks like (`crate::icons`).

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTSIZE, LoadImageW, SM_CXICON, SM_CXSMICON, SendMessageW, WM_SETICON,
};
use windows::core::Owned;

/// The two icons a window wears, small in its title bar and large on the taskbar, each at the size its
/// screen asks for. Windows only borrows them, so they last as long as this does.
pub struct WindowIcons {
    /// The scale they were made for: on a screen with another, new ones are due.
    dpi: u32,
    _worn: [Option<Owned<HICON>>; 2],
}

impl WindowIcons {
    /// Lets the resource loader choose the exact supplied size, rather than shrink a 256px icon into
    /// the 16px title bar. Khipu Dev draws its own instead: the exe's resource has no «DEV» on it.
    pub fn put_on(hwnd: HWND) -> Self {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let worn = [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)].map(|(which, metric)| {
            let size = unsafe { GetSystemMetricsForDpi(metric, dpi) }.clamp(8, 256);
            let supplied = if crate::install::is_dev() { None } else { supplied_icon(size) };
            // Preserve the existing build-without-Windows-SDK behaviour: resources are optional on
            // that developer machine, but the running app still has an icon.
            let icon = supplied.or_else(|| drawn_icon(size));
            let handle = icon.as_ref().map_or(0, |icon| icon.0 as isize);
            unsafe { SendMessageW(hwnd, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(handle))) };
            icon
        });
        Self { dpi, _worn: worn }
    }

    /// Whether the window is still on a screen of the scale they were made for.
    pub fn suit(&self, hwnd: HWND) -> bool {
        self.dpi == unsafe { GetDpiForWindow(hwnd) }
    }
}

/// The exe's own icon, resource 1, at `size` pixels.
fn supplied_icon(size: i32) -> Option<Owned<HICON>> {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    // SAFETY: a resource is named by its number where a pointer would go. Without `LR_SHARED` the
    // icon is a copy made for us, and ours to destroy.
    unsafe {
        let exe = GetModuleHandleW(None).ok()?;
        let name = windows::core::PCWSTR(std::ptr::without_provenance(1));
        let icon = LoadImageW(Some(exe.into()), name, IMAGE_ICON, size, size, LR_DEFAULTSIZE).ok()?;
        Some(Owned::new(HICON(icon.0)))
    }
}

/// The same icon as `icons.rs` draws it.
fn drawn_icon(size: i32) -> Option<Owned<HICON>> {
    let mut image = crate::icons::window(size as u32);
    // Windows keeps blue first.
    image.rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    // One bit a pixel in rows of whole 16-bit words, all clear: the alpha says what shows.
    let mask = vec![0u8; (image.width.div_ceil(16) * 2 * image.height) as usize];
    // SAFETY: both buffers are as long as this size and depth ask for, and Windows copies them.
    unsafe {
        let icon = CreateIcon(None, image.width as i32, image.height as i32, 1, 32, mask.as_ptr(), image.rgba.as_ptr()).ok()?;
        Some(Owned::new(icon))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, GetIconInfo, ICONINFO, WM_GETICON, WS_OVERLAPPEDWINDOW};
    use windows::core::w;

    /// A window with an ordinary frame, never shown.
    struct Hidden(HWND);

    impl Hidden {
        fn new() -> Self {
            let made = unsafe {
                CreateWindowExW(Default::default(), w!("Static"), w!(""), WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, None, None, None, None)
            };
            Self(made.unwrap_or_else(|e| panic!("{e}")))
        }
    }

    impl Drop for Hidden {
        fn drop(&mut self) {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    #[test]
    fn a_window_wears_both_icons_at_its_own_scale() {
        let window = Hidden::new();
        let icons = WindowIcons::put_on(window.0);
        for (which, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            let worn = unsafe { SendMessageW(window.0, WM_GETICON, Some(WPARAM(which as usize)), Some(LPARAM(icons.dpi as isize))) };
            let mut info = ICONINFO::default();
            unsafe { GetIconInfo(HICON(worn.0 as _), &mut info) }.unwrap_or_else(|e| panic!("{e}"));
            // An icon's own hot spot is its middle.
            let size = unsafe { GetSystemMetricsForDpi(metric, icons.dpi) } as u32;
            assert_eq!((info.xHotspot, info.yHotspot), (size / 2, size / 2));
        }
    }
}
