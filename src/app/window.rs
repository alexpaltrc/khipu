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


//! The main window as Windows sees it: its handle, its size and place on the screen it is on, Mica
//! behind it, its title bar's colours, and hiding it from the compositor.
//!
//! [`fit_window_to`] is the on-show repair that stops a size or position remembered from a different
//! machine opening off-screen or too small to use. The rules come from [`crate::display`]; only the
//! winit plumbing is here.

use eframe::egui;

/// Asks Windows to draw Mica behind the window. `false` on a Windows without it.
pub(super) fn stand_on_mica(window: &winit::window::Window) -> bool {
    use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_MAINWINDOW, DWMWA_SYSTEMBACKDROP_TYPE};
    use windows::Win32::UI::Controls::MARGINS;
    let Some(hwnd) = hwnd_of(window) else {
        return false;
    };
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

/// Paints the title bar a fixed colour, or with `None` gives it back to Windows. Windows 11 only:
/// an older one ignores both attributes and keeps the bar it always had.
pub(super) fn set_title_bar_colours(window: &winit::window::Window, colours: Option<(egui::Color32, egui::Color32)>) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_TEXT_COLOR,
    };
    let Some(hwnd) = hwnd_of(window) else {
        return;
    };
    // A COLORREF is 0x00BBGGRR.
    let colorref = |c: egui::Color32| COLORREF(u32::from_le_bytes([c.r(), c.g(), c.b(), 0]));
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
pub(super) fn fit_window_to(window: &winit::window::Window, area: crate::display::WorkArea) {
    let scale = window.scale_factor();
    // Measured and set in the same units. This used to read the *outer* size and then set the
    // *inner* one, so every correction quietly shaved off the title bar as well.
    let inner = window.inner_size().to_logical::<f32>(scale);
    // A minimized window reports a client area of nothing at all. Read as a size, that is a window
    // too small to use, and the floor below "repaired" it to the minimum — which eframe then saved
    // as the size the person chose. Nothing to measure means nothing to correct.
    if window.is_minimized() == Some(true) || inner.width < 1.0 || inner.height < 1.0 {
        return;
    }

    // A ceiling *and* a floor. Too big is a nuisance you can drag back; too small is not — below a
    // certain size the window has no edges left to grab and no buttons left to press, which is
    // exactly the state it came back in from the tray. On a screen too small for even the minimum,
    // the screen wins, because a window larger than its monitor is still recoverable.
    let ceiling = area.fits([inner.width.max(1.0), inner.height.max(1.0)]);
    let wanted = [
        ceiling[0].max(crate::display::MIN_SIZE[0].min(area.width)),
        ceiling[1].max(crate::display::MIN_SIZE[1].min(area.height)),
    ];
    if (wanted[0] - inner.width).abs() > 1.0 || (wanted[1] - inner.height).abs() > 1.0 {
        let _ = window.request_inner_size(winit::dpi::LogicalSize::new(wanted[0], wanted[1]));
    }

    let Ok(pos) = window.outer_position() else {
        return;
    };
    let pos = pos.to_logical::<f32>(scale);
    let x = pos.x.clamp(area.left, (area.left + area.width - wanted[0]).max(area.left));
    let y = pos.y.clamp(area.top, (area.top + area.height - wanted[1]).max(area.top));
    if (x - pos.x).abs() > 1.0 || (y - pos.y).abs() > 1.0 {
        window.set_outer_position(winit::dpi::LogicalPosition::new(x, y));
    }
}

/// The native handle behind the winit window, for the few things winit cannot do itself.
pub(crate) fn hwnd_of(window: &winit::window::Window) -> Option<windows::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(windows::Win32::Foundation::HWND(
            handle.hwnd.get() as *mut std::ffi::c_void,
        )),
        _ => None,
    }
}

/// Whether the compositor draws the window at all, independently of whether Windows counts it as
/// shown. A cloaked window that is shown puts nothing on screen, which is the one way to let
/// eframe show a window that has to stay hidden.
pub(super) fn set_cloaked(window: &winit::window::Window, cloaked: bool) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    let Some(hwnd) = hwnd_of(window) else {
        return;
    };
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
pub(super) fn title_bar_is_dark(window: &winit::window::Window) -> Option<bool> {
    use windows::Win32::Foundation::HWND;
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
    let hwnd = hwnd_of(window)?;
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
pub(super) fn work_area_for(window: &winit::window::Window) -> Option<crate::display::WorkArea> {
    let scale = window.scale_factor() as f32;
    hwnd_of(window)
        .and_then(|hwnd| crate::display::work_area_of_window(hwnd, scale))
        .or_else(|| crate::display::work_area(scale))
}

/// winit exposes separate small/title and large/taskbar icons on Windows. Let the resource loader
/// choose the exact supplied size, rather than shrink a 256px icon into the 16px title bar. Khipu
/// Dev draws its own instead: the exe's resource has no «DEV» on it.
pub(super) fn apply_icons(window: &winit::window::Window) -> u32 {
    use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
    use windows::Win32::UI::WindowsAndMessaging::{SM_CXICON, SM_CXSMICON};
    use winit::platform::windows::{IconExtWindows, WindowExtWindows};
    let dpi = (window.scale_factor() * 96.0).round() as u32;
    let load = |metric| {
        let size = unsafe { GetSystemMetricsForDpi(metric, dpi) }.clamp(8, 256) as u32;
        let drawn = || {
            // Preserve the existing build-without-Windows-SDK behaviour: resources are
            // optional on that developer machine, but the running app still has an icon.
            let data = crate::icons::window(size);
            winit::window::Icon::from_rgba(data.rgba, data.width, data.height)
        };
        if crate::install::is_dev() {
            drawn().ok()
        } else {
            winit::window::Icon::from_resource(1, Some(winit::dpi::PhysicalSize::new(size, size)))
                .or_else(|_| drawn())
                .ok()
        }
    };
    window.set_window_icon(load(SM_CXSMICON));
    window.set_taskbar_icon(load(SM_CXICON));
    dpi
}
