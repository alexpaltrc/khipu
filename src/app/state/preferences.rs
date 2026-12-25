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

//! What Ajustes changes, and the welcome and «Novedades» once they are over.

use std::time::Instant;

use super::{AppState, Ask};
use crate::app::news::RELEASE;
use crate::app::words;
use crate::exclusions::{self, ExcludedApp};
use crate::hotkey::{self, Shortcut};
use crate::i18n::{Lang, explain_io, fill};
use crate::theme::ThemeMode;
use crate::{autostart, install};

impl AppState {
    /// Opens Ajustes over the current screen. The one way in.
    pub fn open_settings(&mut self) {
        self.settings_note = None;
        self.settings_open = true;
    }

    pub fn close_settings(&mut self) {
        self.typing_trial = Default::default();
        self.settings_open = false;
        self.settings_note = None;
        self.khipu_spotlight = None;
        self.shortcut_taken = None;
        self.cancel_shortcut_capture();
    }

    /// Starts listening for a new shortcut. Every key goes to the box until one is chosen, Esc is
    /// pressed, or [`cancel_shortcut_capture`](Self::cancel_shortcut_capture) is called.
    pub fn begin_shortcut_capture(&mut self) {
        if let Some(hotkey) = &self.hotkey {
            hotkey.begin_capture();
            self.shortcut_capture = Some(0);
            self.shortcut_taken = None;
        }
    }

    pub fn cancel_shortcut_capture(&mut self) {
        if self.shortcut_capture.take().is_some()
            && let Some(hotkey) = &self.hotkey
        {
            hotkey.end_capture();
        }
    }

    /// Makes `wanted` the shortcut, if no other program has it. If one does, the shortcut stays
    /// what it was and Settings says why.
    pub fn set_launcher_shortcut(&mut self, wanted: Shortcut) {
        self.shortcut_capture = None;
        let list: &[Shortcut] = if wanted == hotkey::DEFAULT {
            &hotkey::CANDIDATES
        } else {
            std::slice::from_ref(&wanted)
        };
        let Some(hotkey) = self.hotkey.as_mut() else {
            return;
        };
        let Some(won) = hotkey.claim(list) else {
            self.shortcut_taken = Some(wanted);
            return;
        };
        self.search_shortcut = won;
        self.shortcut_taken = None;
        let stored = (wanted != hotkey::DEFAULT).then(|| wanted.to_config());
        if self.settings.launcher_shortcut != stored {
            self.settings.launcher_shortcut = stored;
            self.save_settings();
        }
    }

    /// Remembers that the first-run screen has been seen.
    pub fn finish_onboarding(&mut self) {
        self.welcome_trial = Default::default();
        self.settings.onboarding_done = true;
        // Everything is new to somebody who has just arrived: there is no update to tell them about.
        self.settings.whats_new_seen = Some(RELEASE.to_string());
        let _ = self.settings_store.save(&self.settings);
    }

    /// Closes «Novedades» for good, until a release with new things.
    pub fn dismiss_whats_new(&mut self) {
        self.whats_new_open = false;
        self.settings.whats_new_seen = Some(RELEASE.to_string());
        let _ = self.settings_store.save(&self.settings);
    }

    /// Stops expanding in `app`. See [`crate::exclusions`].
    pub fn exclude_app(&mut self, app: ExcludedApp) {
        if self.settings.excluded_apps.iter().any(|a| a.exe.eq_ignore_ascii_case(&app.exe)) {
            return;
        }
        let name = app.name.clone();
        self.settings.excluded_apps.push(app);
        self.settings.excluded_apps.sort_by_key(|a| a.name.to_lowercase());
        let done = words::text(
            self,
            "Tus expansiones ya no se activan en {app}.",
            "Your expansions no longer work in {app}.",
            "Hindi na gagana ang mga expansion mo sa {app}.",
            "आपके विस्तार अब {app} में काम नहीं करेंगे।",
        );
        self.write_exclusions(fill(done, &[("app", &name)]));
    }

    /// Expands again in the program run by `exe`.
    pub fn include_app(&mut self, exe: &str) {
        let Some(at) = self.settings.excluded_apps.iter().position(|a| a.exe == exe) else {
            return;
        };
        let name = self.settings.excluded_apps.remove(at).name;
        let done = words::text(
            self,
            "Tus expansiones vuelven a activarse en {app}.",
            "Your expansions work in {app} again.",
            "Gagana na ulit ang mga expansion mo sa {app}.",
            "आपके विस्तार फिर से {app} में काम करेंगे।",
        );
        self.write_exclusions(fill(done, &[("app", &name)]));
    }

    /// The programs that are open and could join that list.
    pub fn open_apps(&self) -> Vec<ExcludedApp> {
        let excluded = |exe: &str| self.settings.excluded_apps.iter().any(|a| a.exe.eq_ignore_ascii_case(exe));
        exclusions::open_apps().into_iter().filter(|app| !excluded(&app.exe)).collect()
    }

    /// Saves the list. The typing watch gets it with the expansions, saved or not.
    fn write_exclusions(&mut self, done: String) {
        self.typing_stale = true;
        if self.save_settings() {
            self.set_info_banner(done);
        }
    }

    /// Starts Khipu with Windows, on the first run. Turning it off is Windows' own switch.
    pub fn enable_autostart(&mut self) {
        let t = self.t();
        let result = autostart::enable(&self.exe_path);
        // Read back rather than assuming the write is the whole answer: Windows keeps a separate
        // veto over start-up entries, and the welcome's last tip says what is really true.
        self.autostart_enabled = autostart::is_enabled(&self.exe_path);
        match result {
            Ok(()) => {}
            // The installed copy's startup task can be vetoed in Windows' own Settings, and only
            // there: the useful thing to say is where.
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && install::is_packaged() => {
                self.set_error_banner(t.autostart_vetoed.to_string());
            }
            Err(e) => {
                self.set_error_banner(fill(t.autostart_error, &[("err", &explain_io(t, &e))]));
            }
        }
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        if self.settings.theme_mode == mode {
            return;
        }
        self.settings.theme_mode = mode;
        self.settings.khipu_theme = mode == ThemeMode::Khipu;
        self.settings.ultra_dark = mode == ThemeMode::UltraDark;
        self.save_settings();
        self.ask(Ask::Theme);
    }

    /// The hidden theme has just been found (↑ ↑ ↓ ↓ ← → ← → in Consejos). It joins the other three
    /// in Ajustes for good, and Ajustes opens with it pointed out — offered, not put on: wearing it
    /// is still the user's click.
    ///
    /// Found again, it is pointed out again; nothing else happens twice.
    pub fn find_khipu_theme(&mut self) {
        if !self.settings.khipu_theme_found {
            self.settings.khipu_theme_found = true;
            self.save_settings();
        }
        self.open_settings();
        self.khipu_spotlight = Some(Instant::now());
    }

    pub fn set_language(&mut self, lang: Lang) {
        if self.settings.lang == lang {
            return;
        }
        self.settings.lang = lang;
        self.save_settings();
        self.ask(Ask::Language);
    }

    /// The list's look: comfortable rows, compact rows, or, with `grid`, the grid of cards.
    pub fn set_list_view(&mut self, compact: bool, grid: bool) {
        if self.settings.compact_view == compact && self.settings.grid_view == grid {
            return;
        }
        self.settings.compact_view = compact;
        self.settings.grid_view = grid;
        self.save_settings();
    }
}
