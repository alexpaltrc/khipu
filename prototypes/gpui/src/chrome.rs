//! What GPUI leaves to the app about its window on Windows: the colour of the title bar, and
//! hearing that Windows changed its accent, its contrast theme or its animations.

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DwmSetWindowAttribute};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, MSG,
    RegisterClassW, SetWindowLongPtrW, WM_CREATE, WM_DWMCOLORIZATIONCOLORCHANGED, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE,
    WM_THEMECHANGED, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::w;

pub fn hwnd(window: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// The title bar in a colour of the theme's own, or Windows' with `None`.
pub fn colour_title(window: &Window, colours: Option<([u8; 3], [u8; 3])>) {
    const WINDOWS_OWN: u32 = 0xFFFF_FFFF;
    let Some(hwnd) = hwnd(window) else { return };
    let bgr = |[r, g, b]: [u8; 3]| u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16;
    let (back, text) = colours.map_or((WINDOWS_OWN, WINDOWS_OWN), |(back, text)| (bgr(back), bgr(text)));
    for (what, value) in [(DWMWA_CAPTION_COLOR, back), (DWMWA_TEXT_COLOR, text)] {
        // Windows 10 has no such colour and keeps its own.
        let _ = unsafe { DwmSetWindowAttribute(hwnd, what, (&raw const value).cast(), 4) };
    }
}

/// Sends on the returned channel each time Windows says a colour, the contrast theme or a setting
/// changed. A hidden window on a thread of its own hears it: broadcasts reach only real windows,
/// and the app's own may not exist. The thread sleeps in between.
pub fn watch_windows() -> async_channel::Receiver<()> {
    let (tell, heard) = async_channel::bounded(1);
    std::thread::spawn(move || unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW { lpfnWndProc: Some(hear), hInstance: module.into(), lpszClassName: w!("KhipuGpuiWatch"), ..Default::default() };
        if RegisterClassW(&class) == 0 {
            return;
        }
        let tell = Box::into_raw(Box::new(tell));
        let made = CreateWindowExW(
            WS_EX_TOOLWINDOW, w!("KhipuGpuiWatch"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(module.into()), Some(tell as *const _),
        );
        if made.is_err() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
    heard
}

unsafe extern "system" fn hear(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                let made = &*(lparam.0 as *const CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, made.lpCreateParams as isize);
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
                let tell = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const async_channel::Sender<()>;
                if let Some(tell) = tell.as_ref() {
                    // Full means one is already on its way, which will read the newest state.
                    let _ = tell.try_send(());
                }
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

/// Whether this Windows can put Mica behind a window: version 22H2 on. Without it the page is solid.
pub fn has_mica() -> bool {
    static MICA: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
            .and_then(|key| key.get_value::<String, _>("CurrentBuild"))
            .is_ok_and(|build| build.parse::<u32>().is_ok_and(|build| build >= 22621))
    });
    *MICA
}
