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

//! «No expandir en»: the programs where Khipu keeps quiet, and the open ones to pick them from.
//!
//! The list lives in `settings.json`; the typing watch reads it from there
//! ([`crate::typing_watch::publish`]) and looks at nothing typed in a program on it. Exclusion is by
//! program, the executable with the keyboard, so a browser counts whole, every page in it.
//!
//! Versions before 0.0.12 also wrote `00-khipu-excluded-apps.yml` into the old engine's `config`
//! folder. That file is left where it is and no longer read.
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A program Khipu stays quiet in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExcludedApp {
    /// The executable's file name, as Windows spells it (`brave.exe`). What the filter matches.
    pub exe: String,
    /// What the program calls itself (`Brave Browser`). Only for showing.
    pub name: String,
}

/// The programs with a window on screen now, by name, one each — what «Añadir» offers.
///
/// A window counts if it is one somebody would call a program: visible, not cloaked (another
/// desktop's, or a suspended Store app's), not owned by another window, not a tool palette, and
/// titled. Khipu itself is left out, and so is the host of Store apps, which is not the app.
#[expect(dead_code, reason = "for the settings screen")]
pub fn open_apps() -> Vec<ExcludedApp> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::EnumWindows;

    unsafe extern "system" fn visit(hwnd: HWND, found: LPARAM) -> windows::core::BOOL {
        if let Some(path) = program_of(hwnd) {
            unsafe { (*(found.0 as *mut Vec<String>)).push(path) };
        }
        true.into()
    }

    let mut paths: Vec<String> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut paths as *mut Vec<String> as isize));
    }

    let own = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    let mut seen = std::collections::BTreeSet::new();
    let mut apps: Vec<ExcludedApp> = paths
        .into_iter()
        .filter_map(|path| {
            let exe = Path::new(&path).file_name()?.to_string_lossy().into_owned();
            let key = exe.to_lowercase();
            if Some(&key) == own.as_ref() || key == "applicationframehost.exe" || !seen.insert(key) {
                return None;
            }
            let name = description(&path).unwrap_or_else(|| {
                Path::new(&exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or(exe.clone())
            });
            Some(ExcludedApp { exe, name })
        })
        .collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

/// The full path of the program behind `hwnd`, if it is a window [`open_apps`] counts.
fn program_of(hwnd: windows::Win32::Foundation::HWND) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible,
        GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
    };

    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
            return None;
        }
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid()) {
            return None;
        }
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return None;
        }
        let mut cloaked = 0u32;
        let asked = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        if asked.is_ok() && cloaked != 0 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let named = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        named.ok()?;
        Some(String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

/// What the program at `path` calls itself: the description in its version information, which is
/// the name the Task Manager shows.
fn description(path: &str) -> Option<String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};

    let path = HSTRING::from(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut info = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(path.as_ptr()), None, size, info.as_mut_ptr().cast()).ok()?;

        let mut value: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let query = HSTRING::from("\\VarFileInfo\\Translation");
        if !VerQueryValueW(info.as_ptr().cast(), PCWSTR(query.as_ptr()), &mut value, &mut len).as_bool()
            || len < 4
        {
            return None;
        }
        let pair = value as *const u16;
        let (lang, codepage) = (*pair, *pair.add(1));

        let query = HSTRING::from(format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\FileDescription"));
        if !VerQueryValueW(info.as_ptr().cast(), PCWSTR(query.as_ptr()), &mut value, &mut len).as_bool()
            || len == 0
        {
            return None;
        }
        let text = std::slice::from_raw_parts(value as *const u16, len as usize);
        let text = String::from_utf16_lossy(text);
        let text = text.trim_end_matches('\0').trim();
        (!text.is_empty()).then(|| text.to_string())
    }
}
