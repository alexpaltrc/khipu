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
//! Then the single-instance mutex, the library and the tray icon, and with all of it in hand,
//! `shell::run`, which is the rest of the day. Note the mutex is named per *session*, not per
//! folder: a second copy started from a different folder is still a second copy, and two tray
//! icons for one program is the thing being prevented.
//!
//! Warnings gathered along the way are not shown as they happen. Nothing here is worth refusing to
//! start over, so they are carried in `Loaded` and put on screen together once there is
//! somewhere to put them.

#[allow(dead_code, reason = "until the last screen is written")]
mod app;
mod autostart;
mod coexist;
mod crash;
use khipu_datefmt as datefmt;
mod disk;
mod display;
#[allow(dead_code, reason = "until the last screen is written")]
mod exclusions;
#[allow(dead_code, reason = "until the last screen is written")]
mod folders;
#[allow(dead_code, reason = "until the last screen is written")]
mod hotkey;
use khipu_i18n as i18n;
mod icons;
mod install;
mod instance;
mod legacy;
mod native_insert;
#[allow(dead_code, reason = "until the last screen is written")]
mod paste;
mod screens;
#[allow(dead_code, reason = "until the last screen is written")]
mod settings;
mod shell;
mod support;
mod sysevents;
mod textdrop;
#[allow(dead_code, reason = "until the last screen is written")]
mod theme;
mod transfer;
mod tray;
mod typing_watch;
mod wake;
#[allow(dead_code, reason = "until the last screen is written")]
mod yaml;

use settings::SettingsStore;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

pub(crate) fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// A message from Khipu itself, before there is a window of its own to say it in.
fn say(level: rfd::MessageLevel, text: &str) {
    rfd::MessageDialog::new()
        .set_title(install::app_name())
        .set_description(text)
        .set_level(level)
        .show();
}

/// A panic, said to whoever has seen it happen too often for Khipu to start again by itself. From a
/// thread of its own: a dialog hands out the messages of the thread it is on, and those of the
/// interface must not run in the middle of what panicked.
fn say_panic(t: &i18n::Strings, panic: &std::panic::PanicHookInfo) {
    let location = panic.location().map(|at| format!("{}:{}", at.file(), at.line())).unwrap_or_default();
    let message = panic.payload_as_str().unwrap_or("unknown error");
    let dialog = rfd::MessageDialog::new()
        .set_title(t.panic_title)
        .set_description(i18n::fill(t.panic_body, &[("location", &location), ("message", message)]))
        .set_level(rfd::MessageLevel::Error);
    if let Ok(shown) = std::thread::Builder::new().spawn(move || dialog.show()) {
        let _ = shown.join();
    }
}

fn report_startup_failure(err: &std::io::Error) {
    let t = i18n::Lang::of_windows().strings();
    say(rfd::MessageLevel::Error, &i18n::fill(t.upgrade_failed, &[("err", &i18n::explain_io(t, err))]));
}

fn main() {
    let exe_path = match std::env::current_exe() {
        Ok(path) => path,
        Err(err) => return report_startup_failure(&err),
    };
    // Portable or installed: see `install`. Every path below comes from here.
    let layout = install::resolve(&exe_path);
    // The copy of the library taken before this engine first ran must exist before any settings
    // are read or written; without it, startup stops and says why.
    if let Err(err) = layout.prepare() {
        return report_startup_failure(&err);
    }
    // The saved language has to be read before anything can be shown, since even the earliest
    // dialogs (already-running, panic) need to speak it.
    let manager_dir = layout.manager_dir();
    let settings_store = SettingsStore::new(&manager_dir);
    let (mut settings, settings_issue) = settings_store.load();
    let t = settings.t();

    let after_crash = crash::count(std::env::args());
    crash::arm(after_crash, tray::pause_argument, move |panic| say_panic(t, panic));

    // Warnings gathered before the window exists, shown together once it does. Nothing here is
    // worth refusing to start over, and nothing here should be lost either.
    let mut startup_warnings: Vec<String> = Vec::new();

    // The folder assignments are gone in both damaged cases. Which one it was decides whether
    // there is still a copy to go and fetch them from, so each says something different.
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
        // Something is holding the file: starting on the defaults could end up written over it.
        Some(settings::SettingsIssue::Unreadable(err)) => return report_startup_failure(&err),
        None => {}
    }

    // The portable copy's Run entry says `--tray`; the installed copy's startup task cannot carry
    // arguments, so it is asked how it was started instead.
    let start_hidden = std::env::args().any(|a| a == "--tray") || install::launched_at_login();

    let claim = instance::claim(after_crash.is_some());
    match claim {
        instance::Claim::Ours => {}
        // Nobody opened this one, so nobody is waiting to see anything.
        instance::Claim::Taken if start_hidden => return,
        // The other one shows itself, which is what whoever opened this wanted.
        instance::Claim::Taken if instance::ask_to_show() => return,
        instance::Claim::Taken => return say(rfd::MessageLevel::Info, t.already_running),
        instance::Claim::Unknown => startup_warnings.push(t.instance_guard_warning.to_string()),
    }
    if !install::is_dev() {
        coexist::watch_for_dev();
    } else if !coexist::dev_arrives() {
        // An everyday copy from before 0.0.12 is open, and it cannot step aside.
        return say(rfd::MessageLevel::Info, t.already_running);
    }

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

    // Before the settings switch first reads it, so that an entry written before the name had a
    // space shows as what it is: this copy starting at login. The installed copy never wrote one.
    if !layout.packaged {
        autostart::adopt_legacy(&exe_path);
    }

    // A copy from before 0.0.12 may have left its expansion helper running. Two engines would
    // expand every trigger twice, so it is stopped before this one starts.
    legacy::stop_bundled_engine(&layout);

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
            say(rfd::MessageLevel::Error, &message);
            // "There is no file yet" is the one failure where writing a fresh one is exactly
            // right, and saving already does that. Latching on it would leave a folder without a
            // library permanently unable to gain one.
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
    let tray = match tray::Tray::new(t, tray::PauseState::of(std::env::args()), matches!(claim, instance::Claim::Ours)) {
        Ok(tray) => tray,
        Err(e) => {
            say(rfd::MessageLevel::Error, &i18n::fill(t.native_tray_error, &[("err", &i18n::without_code(&e))]));
            std::process::exit(1);
        }
    };

    // Ready to expand as soon as the keyboard is listened to.
    typing_watch::publish(&match_file, &settings.excluded_apps);

    let loaded = app::Loaded {
        match_file,
        match_file_path,
        backups_dir,
        settings,
        settings_store,
        exe_path,
        warnings: startup_warnings,
        load_error,
    };
    shell::run(shell::Start { loaded, tray, hidden: start_hidden, folder: manager_dir });
}
