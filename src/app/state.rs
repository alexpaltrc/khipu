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

//! Everything the interface reads, and every mutation it can perform.
//!
//! The screens under [`crate::screens`] never open `expansions.yml` or `settings.json` themselves: they
//! call a method here, and that method is what validates, saves, reloads and sets the banner. If a
//! change has to reach the disk, it belongs here, not in a view.
//!
//! What there is to change is split by subject: [`library`], [`prefix`], [`transfer`] and
//! [`preferences`] reach the disk; [`list`], [`selection`], [`notes`] and [`history`] are what the
//! window shows meanwhile. This file has the state itself and how it is opened, saved and handed to
//! the typing watch.

mod history;
mod library;
mod list;
mod notes;
mod preferences;
mod prefix;
mod selection;
mod transfer;

pub use list::*;
pub use notes::*;
pub use transfer::*;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use history::History;

use super::draft::EditState;
use super::news::RELEASE;
use super::words;
use crate::autostart;
use crate::i18n::{Lang, Strings, fill};
use crate::settings::{Settings, SettingsStore};
use crate::typing_watch::Health;
use crate::yaml::model::MatchFile;

/// Deliberately not boxed. `EditState` makes this enum about 240 bytes, and clippy asks for a
/// `Box` on that basis — but the reasoning behind that lint is arrays and queues of the enum, and
/// there is exactly one `View` in the whole program (`AppState::view`). Boxing it would buy back a
/// quarter of a kilobyte, once, in exchange for an allocation every time the editor opens and a
/// dereference at every place the editor is drawn.
#[allow(clippy::large_enum_variant)]
pub enum View {
    List,
    Edit(EditState),
    Tips,
    Onboarding,
    /// Everything that can be done *to* a folder rather than inside it: rename, change the prefix
    /// of its triggers, export it, delete it.
    ///
    /// A screen and not a permanent side panel, which is the whole point: these are five things a
    /// person does to a folder perhaps twice in its life, and a panel that shows them at all times
    /// spends a fifth of the window on them for ever. Reached from the library, one step back.
    FolderOptions(String),
}

/// Whether expansions are working, as the library says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Active,
    Paused,
    /// The typing watch stopped, and nothing here can start it again.
    Failed,
}

impl Status {
    /// Paused by hand or stepped aside for Khipu Dev is the same to whoever is typing; a watch that
    /// stopped is not, and says so even while paused.
    fn of(watch: Health, paused: bool) -> Self {
        match (watch.failed, paused || watch.yielded) {
            (true, _) => Self::Failed,
            (_, true) => Self::Paused,
            _ => Self::Active,
        }
    }

    pub fn word(self, lang: Lang) -> &'static str {
        match self {
            Self::Active => words::in_lang(lang, "Activo", "Active", "Aktibo", "सक्रिय"),
            Self::Paused => words::in_lang(lang, "Pausado", "Paused", "Naka-pause", "रुका हुआ"),
            Self::Failed => words::in_lang(lang, "Sin respuesta", "Not responding", "Hindi tumutugon", "जवाब नहीं"),
        }
    }
}

/// What the model wants done and only [`crate::shell`] can do. Taken with [`AppState::take_asks`]
/// once the change that asked is over.
pub enum Ask {
    /// The language changed: the tray and the names of the keys speak it too.
    Language,
    /// The theme changed.
    Theme,
    /// Pause, or go on: the tray keeps which.
    TogglePause,
    /// A file, chosen in Windows' own dialog, for [`AppState::picked`].
    File(FileFor),
}

/// What a file is being asked for.
pub enum FileFor {
    /// To write these to. `folder` is the one they are all of, when there is one.
    Export { export: crate::transfer::Export, folder: Option<String> },
    Logs,
    Import,
}

/// All application state that isn't specific to rendering one particular screen. There is one, in
/// an entity the shell keeps, and every screen reads it.
pub struct AppState {
    pub match_file: MatchFile,
    pub match_file_path: PathBuf,
    pub backups_dir: PathBuf,
    pub settings: Settings,
    pub settings_store: SettingsStore,
    pub view: View,
    /// Ajustes is a dialog over whatever screen is behind it, not a screen of its own. See
    /// [`crate::screens::settings`].
    pub settings_open: bool,
    /// What was said while Ajustes was open. It is shown inside the dialog, because the banner
    /// behind it is under the dimmed backdrop, and it is dropped when the dialog closes.
    pub settings_note: Option<Banner>,
    pub typing_trial: super::trial::Trial,
    /// «Novedades», over the list after an update. See [`crate::screens::news`].
    pub whats_new_open: bool,
    /// The prefix in force before Ajustes changed it in this run: the one the expansions still
    /// carry until they are renamed to the new one. See [`crate::folders::retarget`].
    prefix_before: Option<String>,
    /// The prefix in use before the one being tried, which «Cancelar» goes back to. Not always the
    /// one above: «Solo las nuevas» keeps a prefix the expansions do not carry.
    prefix_kept: Option<String>,
    /// There is a new prefix, and the question about it is still to be asked ([`Self::offer_prefix_rename`]).
    pub prefix_due: bool,
    pub search: String,
    /// The folder the list shows: `None` is all of them, and an empty name the expansions in none.
    pub folder: Option<String>,
    /// Whether it shows only the starred ones, on top of the folder and not instead of it.
    pub favorites_only: bool,
    /// Text from another program is being held over the window, and the list would take it.
    pub text_over: bool,
    pub banner: Option<Banner>,
    /// Why the expansions file could not be read, if it could not. Saving is refused while this
    /// is set: the model in memory is empty, and it did not come from disk.
    pub load_error: Option<String>,
    /// Whether Windows will start this copy at login, for the welcome's last tip.
    pub autostart_enabled: bool,
    pub exe_path: PathBuf,
    /// Whether several are being chosen: every row has a box, a click ticks it, and the island has
    /// the actions on what is ticked.
    pub picking: bool,
    /// Triggers of the expansions currently checked in the list, for bulk actions.
    pub selected: BTreeSet<String>,
    /// Where a Shift-click range starts, following the same rule as a file list: the last row that
    /// was clicked on its own.
    pub selection_anchor: Option<String>,
    /// The expansions held by the pointer, on their way to a folder of the island. By trigger, as
    /// everything here: a place in the list may be another's before they are let go.
    pub dragging: Option<Vec<String>>,
    /// It is by the folders at the foot, so the list stays still behind them.
    pub by_folders: bool,
    /// The expansions the dialog of the list asks a folder for.
    pub moving: Option<Vec<String>>,
    /// The folders something was moved to lately, the last first: the ones offered first.
    pub recent_folders: Vec<String>,
    /// The trigger that was just saved. The list takes it, to go to its row and say which it is.
    pub saved: Option<String>,
    /// The form as it was opened. See [`AppState::draft_changed`].
    pub(super) opened: Option<EditState>,
    /// Whether expansions are paused right now.
    ///
    /// A *copy*, which the shell keeps true. The pause belongs to [`crate::tray::Tray`]: it owns the
    /// timed one, the icon and the menu's words. The copy is what lets the library show
    /// "Activo"/"Pausado" without a screen ever being handed the tray.
    pub paused: bool,
    /// How the typing watch is doing: a copy too, and kept true the same way.
    pub watch: Health,
    /// The triggers a new prefix would change, each with what it would become, while Khipu asks
    /// whether to: after a new prefix in Ajustes. See [`AppState::offer_prefix_rename`].
    pub prefix_rename: Option<Vec<(String, String)>>,
    /// What Ctrl+Z and Ctrl+Y step through.
    history: History,
    /// An export or import waiting for its folders to be chosen. See [`PendingTransfer`].
    pub pending_transfer: Option<PendingTransfer>,
    pub library_issues: Vec<crate::transfer::Issue>,
    pub review_open: bool,
    /// See [`AppState::take_asks`].
    asks: Vec<Ask>,
    /// Set the moment the hidden theme is found, and cleared once its option in Ajustes has been
    /// pointed out: the option is drawn with a halo
    /// and given the keyboard until then.
    pub khipu_spotlight: Option<Instant>,
    /// The first-run screen's trial box, and whether the expansion has fired in it yet.
    pub welcome_trial: super::trial::Trial,
    pub onboarding_expanded: bool,
    /// The shortcut that actually opens the search window. Whatever the tips screen promises has to
    /// be this.
    pub search_shortcut: crate::hotkey::Shortcut,
    /// The thread that owns the shortcut. `None` only if the state was built without one.
    pub hotkey: Option<crate::hotkey::HotkeyWatch>,
    /// While the shortcut box in Settings is listening: the modifiers held at this moment.
    pub shortcut_capture: Option<u32>,
    /// The last shortcut asked for that another program already has. Said under the box until a
    /// shortcut is taken.
    pub shortcut_taken: Option<crate::hotkey::Shortcut>,
    /// Bumped by every change to the expansions or their folders; see [`AppState::touch_list`].
    list_revision: u64,
    /// The revision Dev's typing watch was last given. See [`AppState::publish_typing`].
    typing_published: u64,
    /// What it was given has changed with the expansions as they were.
    typing_stale: bool,
    list_cache: Option<Rc<ListCache>>,
    list_cache_key: Option<ListCacheKey>,
}

/// What start-up read before there was any interface.
pub struct Loaded {
    pub match_file: MatchFile,
    pub match_file_path: PathBuf,
    pub backups_dir: PathBuf,
    pub settings: Settings,
    pub settings_store: SettingsStore,
    pub exe_path: PathBuf,
    /// What went wrong on the way, said together once there is a window.
    pub warnings: Vec<String>,
    /// See [`AppState::load_error`].
    pub load_error: Option<String>,
}

impl AppState {
    /// The state as the program opens with it: the welcome on a first run, and «Novedades» over the
    /// list after an update.
    pub fn new(loaded: Loaded) -> Self {
        let Loaded { match_file, match_file_path, backups_dir, settings, settings_store, exe_path, warnings, load_error } = loaded;
        let mut state = Self {
            library_issues: crate::transfer::library_issues(&match_file),
            match_file,
            match_file_path,
            backups_dir,
            view: if settings.onboarding_done { View::List } else { View::Onboarding },
            whats_new_open: settings.onboarding_done && settings.whats_new_seen.as_deref() != Some(RELEASE),
            settings,
            settings_store,
            settings_open: false,
            settings_note: None,
            typing_trial: Default::default(),
            prefix_before: None,
            prefix_kept: None,
            prefix_due: false,
            search: String::new(),
            folder: None,
            favorites_only: false,
            text_over: false,
            banner: None,
            load_error,
            // Asked with the path: a Run entry naming a different copy starts that one, not this one.
            autostart_enabled: autostart::is_enabled(&exe_path),
            exe_path,
            picking: false,
            selected: BTreeSet::new(),
            selection_anchor: None,
            dragging: None,
            by_folders: false,
            moving: None,
            recent_folders: Vec::new(),
            saved: None,
            opened: None,
            paused: false,
            watch: Health::default(),
            prefix_rename: None,
            history: History::default(),
            pending_transfer: None,
            review_open: false,
            khipu_spotlight: None,
            welcome_trial: Default::default(),
            onboarding_expanded: false,
            search_shortcut: crate::hotkey::DEFAULT,
            hotkey: None,
            shortcut_capture: None,
            shortcut_taken: None,
            list_revision: 0,
            typing_published: 0,
            typing_stale: false,
            list_cache: None,
            list_cache_key: None,
            asks: Vec::new(),
        };
        state.review_open = !state.settings.library_review_seen && !state.library_issues.is_empty();
        if state.library_issues.is_empty() {
            state.drop_orphan_folders();
        }
        if !warnings.is_empty() {
            state.set_error_banner(warnings.join("\n\n"));
        }
        state
    }

    fn ask(&mut self, what: Ask) {
        self.asks.push(what);
    }

    /// What the changes made since the last time left for the shell, in order.
    pub fn take_asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }

    /// Pauses the expansions, or goes on.
    pub fn toggle_pause(&mut self) {
        self.ask(Ask::TogglePause);
    }

    /// Whether a dialog of the model's stands over the page.
    pub fn covered(&self) -> bool {
        self.settings_open || self.news_in_front() || self.asking()
    }

    /// Whether a dialog waits for an answer, which nothing done elsewhere may take away.
    pub(super) fn asking(&self) -> bool {
        self.review_open
            || self.prefix_rename.is_some()
            || self.pending_transfer.is_some()
            || self.moving.is_some()
    }

    /// Whether «Novedades» is in sight: over the list only. If the launcher or a file opened something
    /// else, the card waits for the list to be back.
    pub fn news_in_front(&self) -> bool {
        self.whats_new_open && matches!(self.view, View::List)
    }

    pub fn status(&self) -> Status {
        Status::of(self.watch, self.paused)
    }

    /// Shorthand for the active language's string table.
    pub fn t(&self) -> &'static Strings {
        self.settings.t()
    }

    /// Marks the list as out of date.
    ///
    /// Call this from anywhere that changes an expansion or a folder assignment, once it is changed.
    /// The search box and the interface language are watched by the cache key itself and need no call.
    fn touch_list(&mut self) {
        self.typing_trial.invalidate();
        self.list_revision = self.list_revision.wrapping_add(1);
        // A folder that is gone, deleted or taken back, would show nothing and give no way out.
        if self.folder.as_ref().is_some_and(|folder| !folder.is_empty() && !self.settings.all_folder_names().contains(folder)) {
            self.folder = None;
        }
    }

    /// Writes `settings.json`, and says why when it cannot. A change that needs its folders and stars
    /// written with it puts its snapshot back when this returns `false`.
    fn save_settings(&mut self) -> bool {
        if let Err(e) = self.settings_store.save(&self.settings) {
            let t = self.t();
            self.set_error_banner(fill(t.settings_save_error, &[("err", &crate::i18n::explain_io(t, &e))]));
            return false;
        }
        true
    }

    /// Hands the typing watch the expansions and «No expandir en», once per change to them. The shell
    /// calls it after every change to anything here.
    pub fn publish_typing(&mut self) {
        if std::mem::take(&mut self.typing_stale) || self.typing_published != self.list_revision {
            self.typing_published = self.list_revision;
            self.library_issues = crate::transfer::library_issues(&self.match_file);
            crate::typing_watch::publish(&self.match_file, &self.settings.excluded_apps);
        }
    }
}

/// A state over a folder of its own, for any test that needs one.
#[cfg(test)]
pub fn sample(name: &str, triggers: &[&str]) -> AppState {
    let dir = std::env::temp_dir().join(format!("khipu-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let entries = triggers
        .iter()
        .map(|trigger| {
            let trigger = (*trigger).to_owned();
            crate::yaml::model::MatchEntry::Simple(crate::yaml::model::SimpleMatch { replace: format!("text of {trigger}"), trigger, vars: vec![], label: None })
        })
        .collect();
    let settings_store = SettingsStore::new(&dir);
    AppState::new(Loaded {
        match_file: MatchFile { entries, ..Default::default() },
        match_file_path: dir.join("expansions.yml"),
        backups_dir: dir.join("backups"),
        settings: Settings { onboarding_done: true, whats_new_seen: Some(RELEASE.into()), lang: Lang::Es, ..Default::default() },
        settings_store,
        exe_path: dir.join("Khipu.exe"),
        warnings: vec![],
        load_error: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_watch_that_stopped_says_so_even_while_paused() {
        let (well, stopped) = (Health::default(), Health { failed: true, yielded: false });
        assert_eq!(Status::of(well, false), Status::Active);
        assert_eq!(Status::of(well, true), Status::Paused);
        assert_eq!(Status::of(Health { yielded: true, ..well }, false), Status::Paused, "stepped aside for Khipu Dev");
        assert_eq!(Status::of(stopped, true), Status::Failed);
    }

    #[test]
    fn the_first_run_gets_the_welcome_and_an_update_gets_the_news() {
        let state = sample("first", &[]);
        assert!(matches!(state.view, View::List) && !state.whats_new_open);
        let again = |settings: Settings| {
            AppState::new(Loaded {
                match_file: MatchFile::default(),
                match_file_path: state.match_file_path.clone(),
                backups_dir: state.backups_dir.clone(),
                settings,
                settings_store: SettingsStore::new(&state.backups_dir),
                exe_path: state.exe_path.clone(),
                warnings: vec!["uno".into(), "dos".into()],
                load_error: None,
            })
        };
        let first = again(Settings::default());
        assert!(matches!(first.view, View::Onboarding) && !first.whats_new_open);
        assert_eq!(first.banner.as_ref().map(|b| b.message.as_str()), Some("uno\n\ndos"));
        let updated = again(Settings { onboarding_done: true, whats_new_seen: Some("0.0.1".into()), ..Default::default() });
        assert!(matches!(updated.view, View::List) && updated.whats_new_open);
    }

    #[test]
    fn a_search_that_found_nothing_never_replaces_a_draft_or_the_welcome() {
        let mut state = sample("draft-kept", &[]);
        state.start_from_trigger(None, ";nueva");
        let View::Edit(edit) = &mut state.view else { panic!("The form is open") };
        assert_eq!((edit.prefix.as_str(), edit.word.as_str()), (";", "nueva"));
        edit.replace = "a medio escribir".into();
        state.start_from_trigger(None, ";otra");
        assert!(matches!(&state.view, View::Edit(edit) if edit.word == "nueva" && edit.replace == "a medio escribir"));
        state.view = View::Onboarding;
        state.start_from_trigger(None, ";otra");
        assert!(matches!(state.view, View::Onboarding));
    }

    #[test]
    fn a_search_that_found_nothing_closes_ajustes_but_never_a_question() {
        let mut state = sample("in-front", &[";a"]);
        state.whats_new_open = true;
        state.open_settings();
        state.start_moving(vec![";a".into()]);
        state.start_from_trigger(None, ";nueva");
        assert!(matches!(state.view, View::List) && state.settings_open && state.moving.is_some());
        state.cancel_moving();
        state.start_from_trigger(None, ";nueva");
        assert!(matches!(state.view, View::Edit(_)) && !state.covered(), "nothing stands over the form");
        state.view = View::List;
        assert!(state.covered(), "the card waited for the list");
    }

    #[test]
    fn an_empty_library_at_startup_leaves_the_folders_and_stars_to_be_found_again() {
        let mut state = sample("gone-library", &[";a"]);
        state.settings.set_folder(";a", Some("Uno".into()));
        state.settings.set_favorite(";a", true);
        let again = |entries| AppState::new(Loaded {
            match_file: MatchFile { entries, ..Default::default() },
            match_file_path: state.match_file_path.clone(),
            backups_dir: state.backups_dir.clone(),
            settings: state.settings.clone(),
            settings_store: SettingsStore::new(&state.backups_dir),
            exe_path: state.exe_path.clone(),
            warnings: vec![],
            load_error: None,
        });
        let empty = again(vec![]);
        assert_eq!(empty.settings.folder_of(";a"), Some("Uno"));
        assert!(empty.settings.is_favorite(";a"));
        // With a library to compare against, what is gone from it still goes.
        let other = again(sample("gone-library-other", &[";b"]).match_file.entries);
        assert_eq!(other.settings.folder_of(";a"), None);
        assert!(!other.settings.is_favorite(";a"));
    }

    #[test]
    fn one_of_two_with_the_same_trigger_leaves_the_other_its_folder_and_star() {
        let twins = |name: &str| {
            let mut state = sample(name, &[";a", ";a"]);
            state.settings.set_folder(";a", Some("Uno".into()));
            state.settings.set_favorite(";a", true);
            state
        };
        let mut state = twins("twins-delete");
        state.delete(1);
        assert_eq!(state.match_file.entries.len(), 1);
        assert_eq!(state.settings.folder_of(";a"), Some("Uno"));
        assert!(state.settings.is_favorite(";a"));
        state.delete(0);
        assert_eq!(state.settings.folder_of(";a"), None);

        let mut state = twins("twins-rename");
        state.toggle_selected(";a");
        assert!(state.rename_expansion(";a", ";b"));
        for trigger in [";a", ";b"] {
            assert_eq!(state.settings.folder_of(trigger), Some("Uno"), "{trigger}");
            assert!(state.settings.is_favorite(trigger), "{trigger}");
        }
    }

    #[test]
    fn a_star_that_cannot_be_written_is_not_shown_nor_its_undo_offered() {
        let mut state = sample("star-unwritten", &[";a"]);
        let settings = state.match_file_path.with_file_name("settings.json");
        std::fs::create_dir_all(&settings).unwrap();
        state.set_favorite(";a", true);
        assert!(!state.settings.is_favorite(";a") && !state.can_undo());
        assert!(state.banner.as_ref().is_some_and(|b| b.kind == BannerKind::Error));

        std::fs::remove_dir(&settings).unwrap();
        state.set_favorite(";a", true);
        std::fs::remove_file(&settings).unwrap();
        std::fs::create_dir_all(&settings).unwrap();
        state.undo(false);
        assert!(state.settings.is_favorite(";a"), "still what the disk was last given");
        assert!(state.banner.as_ref().is_some_and(|b| b.kind == BannerKind::Error));
    }
}
