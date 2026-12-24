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

//! The main window as Windows sees it: its size and place on the screen it is on, Mica behind it, its
//! title bar's colours, its icons, and hiding it from the compositor.
//!
//! [`fit_window_to`] is the on-show repair that stops a size or position remembered from a different
//! machine opening off-screen or too small to use. The rules come from [`crate::display`]; only the
//! Windows plumbing is here.
//!
//! Invariant: everything takes the window's `HWND`. Nothing here knows which toolkit made the window
//! or draws in it.

use crate::display::{MIN_SIZE, WorkArea};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, GetClientRect, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible, IsZoomed,
    LoadImageW, SendMessageW, SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, HICON, ICON_BIG,
    ICON_SMALL, IMAGE_ICON, LR_DEFAULTSIZE, SET_WINDOW_POS_FLAGS, SM_CXICON, SM_CXSMICON,
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOREPOSITION, SWP_NOSIZE, SWP_NOZORDER,
    SW_HIDE, SW_RESTORE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_SETICON,
};
use windows::core::Owned;

/// The scale of the screen the window is on, in Windows' units: 96 is 100 %.
pub(super) fn dpi_of(hwnd: HWND) -> u32 {
    match unsafe { GetDpiForWindow(hwnd) } {
        0 => 96,
        dpi => dpi,
    }
}

/// The same scale, in pixels to the point.
fn scale_of(hwnd: HWND) -> f64 {
    f64::from(dpi_of(hwnd)) / 96.0
}

/// Asks Windows to draw Mica behind the window. `false` on a Windows without it.
pub(super) fn stand_on_mica(hwnd: HWND) -> bool {
    use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_MAINWINDOW, DWMWA_SYSTEMBACKDROP_TYPE};
    use windows::Win32::UI::Controls::MARGINS;
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&DWMSBT_MAINWINDOW as *const windows::Win32::Graphics::Dwm::DWM_SYSTEMBACKDROP_TYPE).cast(),
            std::mem::size_of::<windows::Win32::Graphics::Dwm::DWM_SYSTEMBACKDROP_TYPE>() as u32,
        )
        .is_ok() && DwmExtendFrameIntoClientArea(hwnd, &MARGINS {
            cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1,
        }).is_ok()
    }
}

/// Paints the title bar a fixed colour and its words another, or with `None` gives it back to
/// Windows. Windows 11 only: an older one ignores both attributes and keeps the bar it always had.
pub(super) fn set_title_bar_colours(hwnd: HWND, colours: Option<([u8; 3], [u8; 3])>) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_TEXT_COLOR,
    };
    // A COLORREF is 0x00BBGGRR.
    let colorref = |[r, g, b]: [u8; 3]| COLORREF(u32::from_le_bytes([r, g, b, 0]));
    let (caption, text) = match colours {
        Some((caption, text)) => (colorref(caption), colorref(text)),
        None => (COLORREF(DWMWA_COLOR_DEFAULT), COLORREF(DWMWA_COLOR_DEFAULT)),
    };
    for (attribute, value) in [(DWMWA_CAPTION_COLOR, caption), (DWMWA_TEXT_COLOR, text)] {
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                attribute,
                (&value as *const COLORREF).cast(),
                std::mem::size_of::<COLORREF>() as u32,
            );
        }
    }
}

/// Shrinks and nudges the window so it sits entirely inside `area`.
///
/// Only ever makes the window smaller or moves it back on-screen; a window that already fits is
/// left exactly where the user put it.
pub(super) fn fit_window_to(hwnd: HWND, area: WorkArea) {
    let scale = scale_of(hwnd);
    let points = |pixels: i32| (f64::from(pixels) / scale) as f32;
    let pixels = |points: f32| (f64::from(points) * scale).round() as i32;
    // Measured and set in the same units. This used to read the *outer* size and then set the
    // *inner* one, so every correction quietly shaved off the title bar as well.
    let Some(inner) = client_size(hwnd).map(|size| size.map(points)) else {
        return;
    };
    // A minimized window reports a client area of nothing at all. Read as a size, that is a window
    // too small to use, and the floor below "repaired" it to the minimum — which eframe then saved
    // as the size the person chose. Nothing to measure means nothing to correct.
    if unsafe { IsIconic(hwnd) }.as_bool() || inner[0] < 1.0 || inner[1] < 1.0 {
        return;
    }

    // A ceiling *and* a floor. Too big is a nuisance you can drag back; too small is not — below a
    // certain size the window has no edges left to grab and no buttons left to press, which is
    // exactly the state it came back in from the tray. On a screen too small for even the minimum,
    // the screen wins, because a window larger than its monitor is still recoverable.
    let ceiling = area.fits(inner);
    let wanted = [
        ceiling[0].max(MIN_SIZE[0].min(area.width)),
        ceiling[1].max(MIN_SIZE[1].min(area.height)),
    ];
    if (wanted[0] - inner[0]).abs() > 1.0 || (wanted[1] - inner[1]).abs() > 1.0 {
        resize(hwnd, wanted.map(pixels));
    }

    let mut frame = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut frame) }.is_err() {
        return;
    }
    let [left, top] = [frame.left, frame.top].map(points);
    let x = left.clamp(area.left, (area.left + area.width - wanted[0]).max(area.left));
    let y = top.clamp(area.top, (area.top + area.height - wanted[1]).max(area.top));
    if (x - left).abs() > 1.0 || (y - top).abs() > 1.0 {
        // A maximized window stands where Windows puts it until it stops being one.
        unmaximize(hwnd);
        place(hwnd, [pixels(x), pixels(y)], [0, 0], SWP_NOSIZE);
    }
}

/// Width and height inside the frame, in pixels.
fn client_size(hwnd: HWND) -> Option<[i32; 2]> {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) }.ok()?;
    Some([client.right, client.bottom])
}

/// Makes the inside of the frame `size` pixels, without moving the window.
fn resize(hwnd: HWND, size: [i32; 2]) {
    let mut frame = RECT { left: 0, top: 0, right: size[0], bottom: size[1] };
    // Should this fail, the size stands as it is: a window short by its own frame is still usable.
    let _ = unsafe {
        let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
        let extended = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
        AdjustWindowRectExForDpi(&mut frame, style, false, extended, dpi_of(hwnd))
    };
    let outer = [frame.right - frame.left, frame.bottom - frame.top];
    place(hwnd, [0, 0], outer, SWP_NOMOVE | SWP_NOREPOSITION);
    if client_size(hwnd) != Some(size) {
        unmaximize(hwnd);
    }
}

fn place(hwnd: HWND, [x, y]: [i32; 2], [width, height]: [i32; 2], keep: SET_WINDOW_POS_FLAGS) {
    use windows::Win32::Graphics::Gdi::InvalidateRgn;
    unsafe {
        let _ = SetWindowPos(hwnd, None, x, y, width, height, keep | SWP_ASYNCWINDOWPOS | SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = InvalidateRgn(hwnd, None, false);
    }
}

/// Back to the ordinary size, and still hidden if it was, since restoring also shows.
fn unmaximize(hwnd: HWND) {
    unsafe {
        if !IsZoomed(hwnd).as_bool() {
            return;
        }
        let shown = IsWindowVisible(hwnd).as_bool();
        let _ = ShowWindow(hwnd, SW_RESTORE);
        if !shown {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

/// Whether the compositor draws the window at all, independently of whether Windows counts it as
/// shown. A cloaked window that is shown puts nothing on screen, which is the one way to let
/// eframe show a window that has to stay hidden.
pub(super) fn set_cloaked(hwnd: HWND, cloaked: bool) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    // A Win32 BOOL, which is an i32.
    let value = i32::from(cloaked);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            (&value as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// Whether the title bar is wearing dark right now, read from the very attribute winit writes when
/// it themes the window (`WCA_USEDARKMODECOLORS`), through the getter twinned with winit's setter,
/// so the answer cannot drift from what winit last did. Half a microsecond, measured. `None` when
/// this Windows does not say, and then nothing can be concluded from it.
pub(super) fn title_bar_is_dark(hwnd: HWND) -> Option<bool> {
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    #[repr(C)]
    struct Attribute {
        attrib: u32,
        data: *mut std::ffi::c_void,
        size: usize,
    }
    type Getter = unsafe extern "system" fn(HWND, *mut Attribute) -> windows::core::BOOL;
    const WCA_USEDARKMODECOLORS: u32 = 26;
    // Undocumented, like the setter winit relies on, so it is looked up rather than linked.
    static GETTER: std::sync::OnceLock<Option<Getter>> = std::sync::OnceLock::new();
    let getter = (*GETTER.get_or_init(|| unsafe {
        let user32 = GetModuleHandleW(windows::core::w!("user32.dll")).ok()?;
        let found = GetProcAddress(user32, windows::core::s!("GetWindowCompositionAttribute"))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Getter>(found))
    }))?;
    let mut dark = -1i32;
    let mut attribute = Attribute {
        attrib: WCA_USEDARKMODECOLORS,
        data: (&mut dark as *mut i32).cast(),
        size: std::mem::size_of::<i32>(),
    };
    if !unsafe { getter(hwnd, &mut attribute) }.as_bool() {
        return None;
    }
    match dark {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// The work area the window should be measured against: the monitor it is on, falling back to the
/// primary one only when that cannot be determined.
pub(super) fn work_area_for(hwnd: HWND) -> Option<WorkArea> {
    let scale = scale_of(hwnd) as f32;
    crate::display::work_area_of_window(hwnd, scale).or_else(|| crate::display::work_area(scale))
}

/// The two icons a window wears, small in its title bar and large on the taskbar, each at the size its
/// screen asks for. Windows only borrows them, so they last as long as this does.
pub(super) struct WindowIcons {
    /// The scale they were made for: on a screen with another, new ones are due.
    pub(super) dpi: u32,
    _worn: [Option<Owned<HICON>>; 2],
}

impl WindowIcons {
    /// Lets the resource loader choose the exact supplied size, rather than shrink a 256px icon into
    /// the 16px title bar. Khipu Dev draws its own instead: the exe's resource has no «DEV» on it.
    pub(super) fn put_on(hwnd: HWND) -> Self {
        let dpi = dpi_of(hwnd);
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
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetIconInfo, ICONINFO, WM_GETICON, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::w;

    /// A window with an ordinary frame, never shown.
    struct Hidden(HWND);

    impl Hidden {
        fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
            let made = unsafe {
                CreateWindowExW(Default::default(), w!("Static"), w!(""), WS_OVERLAPPEDWINDOW, x, y, width, height, None, None, None, None)
            };
            Self(made.unwrap_or_else(|e| panic!("{e}")))
        }

        /// Its place and the size inside its frame, in points.
        fn stands(&self) -> [f32; 4] {
            let mut frame = RECT::default();
            unsafe { GetWindowRect(self.0, &mut frame) }.unwrap_or_else(|e| panic!("{e}"));
            let [width, height] = client_size(self.0).unwrap_or_default();
            [frame.left, frame.top, width, height].map(|px| (f64::from(px) / scale_of(self.0)) as f32)
        }
    }

    impl Drop for Hidden {
        fn drop(&mut self) {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    const AREA: WorkArea = WorkArea { left: 0.0, top: 0.0, width: 1000.0, height: 700.0 };

    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1.0)
    }

    #[test]
    fn a_window_from_a_larger_screen_comes_back_inside_this_one() {
        let window = Hidden::new(-400, 900, 1400, 1100);
        fit_window_to(window.0, AREA);
        // 94 % of the area, against its left edge, and as low as its height allows.
        assert!(near(window.stands(), [0.0, 42.0, 940.0, 658.0]), "{:?}", window.stands());
        assert!(!unsafe { IsWindowVisible(window.0) }.as_bool());
    }

    #[test]
    fn a_window_too_small_to_use_grows_to_the_minimum() {
        let window = Hidden::new(100, 80, 200, 150);
        fit_window_to(window.0, AREA);
        let [_, _, width, height] = window.stands();
        assert!((width - MIN_SIZE[0]).abs() <= 1.0 && (height - MIN_SIZE[1]).abs() <= 1.0, "{width} {height}");
    }

    #[test]
    fn a_window_that_fits_is_left_where_it_is() {
        let window = Hidden::new(100, 50, 100, 100);
        let scale = scale_of(window.0);
        resize(window.0, [700.0, 560.0].map(|points: f64| (points * scale) as i32));
        let before = window.stands();
        fit_window_to(window.0, AREA);
        assert_eq!(window.stands(), before);
    }

    #[test]
    fn a_window_wears_both_icons_at_its_own_scale() {
        let window = Hidden::new(0, 0, 300, 200);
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
