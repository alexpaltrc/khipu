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

//! The one thing an update from 0.0.11 or earlier still has to do at runtime: make sure the
//! expansion engine those versions shipped is not running beside this one.
//!
//! Up to 0.0.11 every copy of Khipu carried `espansod.exe` and started it. A portable folder
//! updated by replacing only `Khipu.exe` still has that executable beside the library, and a copy
//! left running by the old version would expand every trigger a second time. So, once at start,
//! any `espansod.exe` running **from this copy's own folders** is ended. One installed by the
//! person on their own, anywhere else, is not ours and is never touched.
//!
//! Nothing is deleted: the old executable and its files stay where they were, so going back to
//! the previous version still works. See [`crate::install`] for the files kept from those versions.

use crate::install::Layout;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess,
};

/// The old engine's executable. Its worker processes run the same file.
const OLD_ENGINE: &str = "espansod.exe";

/// Ends every copy of the old engine started from this copy's folders.
pub fn stop_bundled_engine(layout: &Layout) {
    let own_dirs = own_dirs(layout);
    for pid in processes_named(OLD_ENGINE) {
        let Ok(process) = (unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, pid)
        }) else {
            continue;
        };
        if image_path(process).is_some_and(|path| is_ours(&path, &own_dirs, layout.packaged)) {
            let _ = unsafe { TerminateProcess(process, 0) };
        }
        let _ = unsafe { CloseHandle(process) };
    }
}

/// The folders an old engine of this copy could have run from: beside the library in a portable
/// folder (flat or tidy), and the executable's own folder.
fn own_dirs(layout: &Layout) -> Vec<PathBuf> {
    let mut dirs = vec![layout.data.clone()];
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf())) {
        dirs.push(dir.join(crate::install::RESOURCES_DIR));
        dirs.push(dir);
    }
    dirs
}

/// Whether `exe` is the old engine shipped with this copy: in one of `own_dirs`, or, installed,
/// in any version of this same package (an update can leave the previous version's folder).
fn is_ours(exe: &Path, own_dirs: &[PathBuf], packaged: bool) -> bool {
    let Some(dir) = exe.parent() else { return false };
    if own_dirs.iter().any(|own| same_dir(dir, own)) {
        return true;
    }
    packaged && crate::install::package_family().is_some_and(|family| is_package_dir(dir, family))
}

fn same_dir(a: &Path, b: &Path) -> bool {
    a.as_os_str().to_string_lossy().trim_end_matches('\\').eq_ignore_ascii_case(
        b.as_os_str().to_string_lossy().trim_end_matches('\\'),
    )
}

/// `…\WindowsApps\AlexPalacios.Khipu_0.0.11.0_x64__8wekyb3d8bbwe` belongs to the family
/// `AlexPalacios.Khipu_8wekyb3d8bbwe`, whatever its version and architecture.
fn is_package_dir(dir: &Path, family: &str) -> bool {
    let Some((name, publisher)) = family.rsplit_once('_') else { return false };
    let Some(folder) = dir.file_name().map(|f| f.to_string_lossy().to_lowercase()) else {
        return false;
    };
    let in_store_root = dir
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|parent| parent.eq_ignore_ascii_case("WindowsApps"));
    in_store_root
        && folder.starts_with(&format!("{}_", name.to_lowercase()))
        && folder.ends_with(&format!("__{}", publisher.to_lowercase()))
}

fn processes_named(name: &str) -> Vec<u32> {
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
        if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(name) {
            found.push(entry.th32ProcessID);
        }
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    let _ = unsafe { CloseHandle(snapshot) };
    found
}

fn image_path(process: HANDLE) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .ok()?;
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_engine_from_this_copys_folders_is_ours() {
        let own = [PathBuf::from(r"C:\Users\Ana\Khipu 0.0.11\Program Files"), PathBuf::from(r"C:\Users\Ana\Khipu 0.0.11")];
        assert!(is_ours(Path::new(r"C:\Users\Ana\Khipu 0.0.11\Program Files\espansod.exe"), &own, false));
        assert!(is_ours(Path::new(r"c:\users\ana\khipu 0.0.11\espansod.exe"), &own, false));
        // An espanso installed by the person themselves.
        assert!(!is_ours(Path::new(r"C:\Program Files\Espanso\espansod.exe"), &own, false));
        assert!(!is_ours(Path::new(r"C:\Users\Ana\AppData\Local\Programs\Espanso\espansod.exe"), &own, false));
    }

    #[test]
    fn any_version_of_the_same_package_counts_and_no_other_package_does() {
        let family = "AlexPalacios.Khipu_6pha5dhx37rs8";
        let apps = r"C:\Program Files\WindowsApps";
        assert!(is_package_dir(&Path::new(apps).join("AlexPalacios.Khipu_0.0.11.0_x64__6pha5dhx37rs8"), family));
        assert!(!is_package_dir(&Path::new(apps).join("AlexPalacios.Khipu.Dev_0.0.12.28_x64__6pha5dhx37rs8"), family));
        assert!(!is_package_dir(&Path::new(apps).join("Other.App_1.0.0.0_x64__6pha5dhx37rs8"), family));
        assert!(!is_package_dir(Path::new(r"C:\Elsewhere\AlexPalacios.Khipu_0.0.11.0_x64__6pha5dhx37rs8"), family));
    }
}
