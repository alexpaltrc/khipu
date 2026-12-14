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

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Start-up, in the order the pieces have to come up. The order is most of what this file says.
//!
//! The saved language is read first, because the two dialogs that can appear before there is any
//! window — "already running" and the panic dialog — have to speak it. Then the panic hook, so
//! that anything failing after this point is visible: the `windows_subsystem` attribute above
//! builds this without a console, so a panic without the hook is a program that simply vanishes
//! off the screen.
//!
//! Then the single-instance mutex, then the window. Note the mutex is named per *session*, not per
//! folder: a second copy started from a different folder is still a second copy, and two tray
//! icons for one program is the thing being prevented.
//!
//! Warnings gathered along the way are not shown as they happen. Nothing here is worth refusing to
//! start over, so they are carried in `StartupContext` and put on screen together once there is
//! somewhere to put them.


/// This build is an isolated UI studio: no global autostart writes and no shared instance mutex.
pub const EXPERIMENTAL: bool = cfg!(feature = "preview");

mod app;
mod autostart;
mod coexist;
use khipu_datefmt as datefmt;
mod display;
mod exclusions;
mod fonts;
mod folders;
mod hotkey;
use khipu_i18n as i18n;
mod icons;
mod install;
mod legacy;
mod pacing;
mod native_insert;
mod paste;
mod settings;
mod support;
mod sysevents;
mod textdrop;
mod theme;
mod transfer;
mod tray;
mod typing_watch;
mod ui;
mod yaml;

use app::{KhipuApp, StartupContext};
use eframe::egui;
use settings::SettingsStore;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;

pub(crate) fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// What came of asking Windows for the only-one-copy mutex.
///
/// Three outcomes, and there used to be two: "another copy is running" and "the mutex could not be
/// created" both arrived as the same `None`, and the caller left on either. The second one is a
/// door with no sign on it -- double-clicking the program produced no window, no tray icon, no
/// message, nothing whatsoever -- and the failure behind it is not exotic on an office machine:
/// run one copy as administrator and its mutex carries a high integrity label, so the next
/// ordinary launch is denied access to it rather than told that it already exists.
enum InstanceGuard {
    /// We hold it. The handle stays alive for as long as the program runs.
    Held(windows::Win32::Foundation::HANDLE),
    /// Another copy holds it. The user has been shown where that copy is; this one should go.
    AlreadyRunning,
    /// Windows would not hand it over at all, so whether another copy is running is unknowable.
    /// The usual cause is a copy opened as administrator, which is what the warning says.
    Unavailable,
}

/// Prevents two copies running at once (e.g. the autostart entry firing while the user also
/// double-clicks the exe), which would otherwise create two tray icons. We deliberately don't try
/// to "wake up" the other instance's window — just tell the user where it already is.
fn acquire_single_instance_guard(t: &'static i18n::Strings) -> InstanceGuard {
    let dev = !EXPERIMENTAL && install::is_dev();
    let name = wide(if EXPERIMENTAL {
        "Local\\Khipu-Studio-SingleInstance-20260909"
    } else if dev {
        coexist::DEV_INSTANCE
    } else {
        coexist::INSTANCE
    });
    // Reading the thread's last error straight afterwards is sound: on the success path nothing
    // in between touches it. `CreateMutexW` builds its error lazily, with
    // `.ok_or_else(Error::from_thread)`, so ERROR_ALREADY_EXISTS is still there to be read.
    // Dev owns its mutex from the start, so the everyday copy learns the moment it closes
    // (see `coexist`).
    let handle = match unsafe { CreateMutexW(None, dev, PCWSTR(name.as_ptr())) } {
        Ok(handle) => handle,
        Err(_) => return InstanceGuard::Unavailable,
    };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        rfd::MessageDialog::new()
            .set_title(install::app_name())
            .set_description(t.already_running)
            .set_level(rfd::MessageLevel::Info)
            .show();
        return InstanceGuard::AlreadyRunning;
    }
    if dev && !coexist::dev_arrives() {
        // An everyday copy from before 0.0.12 is open, and it cannot step aside.
        rfd::MessageDialog::new()
            .set_title(install::app_name())
            .set_description(t.already_running)
            .set_level(rfd::MessageLevel::Info)
            .show();
        return InstanceGuard::AlreadyRunning;
    }
    if !EXPERIMENTAL && !dev {
        coexist::watch_for_dev();
    }
    InstanceGuard::Held(handle)
}

fn install_panic_hook(t: &'static i18n::Strings) {
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown error".to_string());
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        rfd::MessageDialog::new()
            .set_title(t.panic_title)
            .set_description(i18n::fill(
                t.panic_body,
                &[("location", &location), ("message", &message)],
            ))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }));
}

fn report_startup_failure(err: &std::io::Error) {
    let t = i18n::Lang::of_windows().strings();
    rfd::MessageDialog::new()
        .set_title(install::app_name())
        .set_description(i18n::fill(t.upgrade_failed, &[("err", &i18n::explain_io(t, err))]))
        .set_level(rfd::MessageLevel::Error)
        .show();
}

fn main() {
    let exe_path = std::env::current_exe().expect("could not determine the executable's path");
    // Portable or installed: see `install`. Every path below comes from here.
    let layout = install::resolve(&exe_path);
    // The copy of the library taken before this engine first ran must exist before any settings
    // are read or written; without it, startup stops and says why.
    if let Err(err) = layout.prepare() {
        report_startup_failure(&err);
        return;
    }
    // The saved language has to be read before anything can be shown, since even the earliest
    // dialogs (already-running, panic) need to speak it.
    let manager_dir = layout.manager_dir();
    let settings_store = SettingsStore::new(&manager_dir);
    // The language this message will be written in is the default one, not the user's: their
    // choice was in the file that could not be read. Nothing can be done about that, and it is
    // still far better than the silence this replaced.
    let (mut settings, settings_issue) = settings_store.load();
    if let Some(settings::SettingsIssue::Unreadable(err)) = &settings_issue {
        report_startup_failure(err);
        return;
    }
    let t = settings.t();

    install_panic_hook(t);

    // Warnings gathered before the window exists, shown together once it does. Nothing here is
    // worth refusing to start over, and nothing here should be lost either.
    let mut startup_warnings: Vec<String> = Vec::new();

    // The folder assignments are gone in every one of these cases. Which one it was decides
    // whether there is still a copy to go and fetch them from, so each says something different.
    match settings_issue {
        Some(settings::SettingsIssue::Damaged { kept_at: Some(path) }) => {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            startup_warnings.push(i18n::fill(t.settings_damaged, &[("name", &name)]));
        }
        Some(settings::SettingsIssue::Damaged { kept_at: None }) => {
            startup_warnings.push(t.settings_damaged_lost.to_string());
        }
        Some(settings::SettingsIssue::Unreadable(err)) => {
            startup_warnings.push(i18n::fill(t.settings_unreadable, &[("err", &i18n::explain_io(t, &err))]));
        }
        None => {}
    }

    let _instance_guard = match acquire_single_instance_guard(t) {
        InstanceGuard::Held(handle) => handle,
        InstanceGuard::AlreadyRunning => return,
        InstanceGuard::Unavailable => {
            // Starting without the guard means a second copy could appear alongside a first. That
            // is a nuisance, and a visible, self-explanatory one — two icons in the tray. Refusing
            // to start, with nothing on screen to say why, is the worse of the two by a distance.
            // `HANDLE` is a bare pointer with no destructor, so a null one costs nothing to hold.
            startup_warnings.push(t.instance_guard_warning.to_string());
            windows::Win32::Foundation::HANDLE::default()
        }
    };

    // An update from the Store closes Khipu to replace it; this asks Windows to start it again
    // afterwards, quietly, into the tray where it was. Not after a crash, a hang or a reboot: the
    // first two would loop, and the last belongs to Windows' own setting.
    unsafe {
        use windows::Win32::System::Recovery::{
            RESTART_NO_CRASH, RESTART_NO_HANG, RESTART_NO_REBOOT, RegisterApplicationRestart,
        };
        let _ = RegisterApplicationRestart(
            windows::core::w!("--tray"),
            RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT,
        );
    }

    // The portable copy's Run entry says `--tray`; the installed copy's startup task cannot carry
    // arguments, so it is asked how it was started instead.
    let start_hidden = std::env::args().any(|a| a == "--tray") || install::launched_at_login();

    // Before the settings switch first reads it, so that an entry written before the name had a
    // space shows as what it is: this copy starting at login. The installed copy never wrote one.
    if !EXPERIMENTAL && !layout.packaged {
        autostart::adopt_legacy(&exe_path);
    }

    // A copy from before 0.0.12 may have left its expansion helper running. Two engines would
    // expand every trigger twice, so it is stopped before this one starts.
    if !EXPERIMENTAL {
        legacy::stop_bundled_engine(&layout);
    }

    let match_file_path = layout.library();
    // Set when there are bytes on disk that could not be turned into a model. While it is set the
    // app refuses to save, because the model below is empty and writing an empty model back would
    // replace every expansion the user has with nothing.
    // The dialog says the file could not be read; it must not then be the thing that destroys it.
    let mut load_error: Option<String> = None;
    let match_file = match yaml::io::load(&match_file_path) {
        Ok(mf) => mf,
        Err(e) => {
            let message = e.friendly_message(t);
            rfd::MessageDialog::new()
                .set_title(install::app_name())
                .set_description(message.as_str())
                .set_level(rfd::MessageLevel::Error)
                .show();
            // "There is no file yet" is the one failure where writing a fresh one is exactly
            // right, and saving already does that. Latching on it would leave a folder without a
            // base.yml permanently unable to gain one.
            let missing = matches!(
                &e,
                yaml::io::LoadError::Io(io) if io.kind() == std::io::ErrorKind::NotFound
            );
            if !missing {
                load_error = Some(message);
            }
            yaml::model::MatchFile::default()
        }
    };

    // Expansion files the engine before 0.0.12 also read, named once so none stops working unsaid.
    let unread: Vec<String> = layout
        .unread_libraries()
        .into_iter()
        .filter(|name| !settings.unread_libraries_seen.contains(name))
        .collect();
    if !unread.is_empty() {
        let folder = layout.legacy_library_dir().display().to_string();
        startup_warnings.push(i18n::fill(t.unread_libraries, &[("files", &unread.join(", ")), ("folder", &folder)]));
        settings.unread_libraries_seen.extend(unread);
        // A copy that cannot record it says it again next time: the better way to fail.
        let _ = settings_store.save(&settings);
    }

    let backups_dir = manager_dir.join("backups");

    // Questions written the 0.0.11 way become data the first time this version opens them, with a
    // backup like any save. Should the save fail, both shapes read the same: nothing is lost, and
    // the next start tries again.
    let mut match_file = match_file;
    if load_error.is_none() && yaml::form::upgrade_questions(&mut match_file) > 0 {
        let _ = yaml::io::save(&match_file_path, &match_file, &backups_dir);
    }
    let tray = match tray::Tray::new(t) {
        Ok(tray) => tray,
        Err(e) => {
            rfd::MessageDialog::new()
                .set_title(install::app_name())
                .set_description(i18n::fill(t.native_tray_error, &[("err", &i18n::without_code(&e))]))
                .set_level(rfd::MessageLevel::Error)
                .show();
            std::process::exit(1);
        }
    };

    let icon = icons::window_fallback();

    // Never larger than the screen it is opening on. The generous defaults suit a desktop monitor;
    // on a laptop panel they would put the buttons below the bottom edge, which on a window started in
    // the tray, with no taskbar button yet, is genuinely hard to recover from.
    let work_area = display::work_area(display::system_scale());
    let fit = |desired: [f32; 2]| match work_area {
        Some(area) => area.fits(desired),
        None => desired,
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(if EXPERIMENTAL { "Khipu · Vista de prueba" } else { install::app_name() })
        .with_inner_size(fit(display::DEFAULT_SIZE))
        // Not passed through `fit`. This is the floor, and clamping a floor to the screen is how
        // a small primary monitor ends up licensing a window too small to use on a large one.
        .with_min_inner_size(display::MIN_SIZE)
        .with_visible(!start_hidden)
        // A button on the taskbar like any other app's, while the window is open; a hidden window
        // has none. A start in the tray leaves it off until the window is first shown
        // (`show_and_focus`), so logging in does not flash a button for the moment eframe shows
        // the cloaked window before hiding it.
        .with_taskbar(!start_hidden)
        // See-through where nothing is painted, so the Mica behind it shows (`app::page_fill`).
        .with_transparent(true);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    // The preview build can open behind whatever is in use, for screenshots taken while somebody
    // is typing elsewhere: shown without being activated, so the keyboard stays where it was.
    if EXPERIMENTAL && std::env::var_os("EM_PREVIEW_BACKGROUND").is_some() {
        viewport = viewport.with_active(false);
    }
    // And at an exact size, `1925x1295`, for captures drawn at `EM_PREVIEW_ZOOM`: the layout of a
    // window that size divided by the zoom, at every pixel of the larger one.
    if EXPERIMENTAL {
        let size = std::env::var("EM_PREVIEW_SIZE").ok().and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some([w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?])
        });
        if let Some(size) = size {
            viewport = viewport.with_inner_size(size);
        }
    }

    let native_options = eframe::NativeOptions {
        viewport,
        // Without this, eframe's "persistence" feature (window position, which folders are
        // expanded, ...) defaults to a system-wide per-user config directory — breaking the
        // "everything lives in this one portable folder" promise. Keep it inside our own state
        // folder instead.
        persistence_path: Some(manager_dir.join("ui_state.ron")),
        // The swap does not wait for the monitor; each frame waits for the compositor instead, in
        // `pacing`, which costs the processor nothing while it waits. See that module for why.
        glow_options: eframe::egui_glow::GlowConfiguration { vsync: false, ..Default::default() },
        ..Default::default()
    };

    // Ready to expand as soon as the window exists.
    typing_watch::publish(&match_file, &settings.excluded_apps);

    let startup_ctx = StartupContext {
        match_file,
        match_file_path,
        backups_dir,
        settings,
        settings_store,
        exe_path,
        tray,
        start_hidden,
        startup_warnings,
        load_error,
    };

    let _ = eframe::run_native(
        "Khipu",
        native_options,
        Box::new(move |cc| Ok(Box::new(KhipuApp::new(cc, startup_ctx)))),
    );
}
