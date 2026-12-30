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

//! `settings.json` — every preference, and everything about an expansion that `expansions.yml` has
//! no place for.
//!
//! The one piece here that is not a plain preference is `folder_by_trigger`. `expansions.yml` has
//! nowhere to put folders. So a folder is an assignment *keyed by trigger*, which means every
//! operation that changes a trigger has to move its assignment with it — `rename_trigger`,
//! `remove_trigger` — or the folder quietly detaches.
//!
//! `drop_folders_not_in` clears assignments whose trigger is gone. Its caller,
//! `AppState::drop_orphan_folders`, returns early when `load_error` is set, and that guard is the
//! whole safety of it: a momentarily unreadable `expansions.yml` looks exactly like "the user deleted
//! everything", and pruning against that would wipe every folder assignment at once.
//!
//! A file that cannot be parsed is copied aside and reported, never overwritten with defaults. It
//! is the only record of work the user did in this app.

use crate::i18n::{Lang, Strings};
use crate::theme::ThemeMode;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PREFIX_SUGGESTIONS: [&str; 5] = [";", ":", "::", "?", "//"];

/// The prefix a new install starts with.
///
/// It was `:` until 0.0.7. Outlook, Teams, WhatsApp, Discord and Slack all read a colon followed by a
/// word as the start of an emoji code, and open their emoji picker over `:hi` before it can be
/// replaced. A semicolon followed by a letter means nothing in any of them.
pub const DEFAULT_PREFIX: &str = ";";

/// What a settings file written before 0.0.7 meant by saying nothing: those versions always wrote
/// the field, but one that somehow lacks it belongs to somebody whose expansions start with `:`.
fn legacy_prefix() -> String {
    ":".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(default = "legacy_prefix")]
    pub prefix: String,
    pub window_pos: Option<(f32, f32)>,
    pub window_size: Option<(f32, f32)>,
    /// Optional folder grouping, never written into `expansions.yml`, keyed by the match's current trigger.
    pub folder_by_trigger: BTreeMap<String, String>,
    /// Folders that exist because somebody made them, rather than because something is filed in
    /// them.
    ///
    /// Without this a folder is only the *value* of an assignment, so an empty one cannot be said
    /// to exist at all: "Crear carpeta" would make a name that vanished the instant the modal
    /// closed, and moving the last expansion out of a folder would silently destroy it. Both are
    /// things the interface promises not to do. A name is in here from the moment it is created
    /// until the moment the folder is deleted; [`all_folder_names`](Settings::all_folder_names)
    /// returns the union, so nothing that reads folder names has to know which kind it is looking
    /// at. An older settings file simply has none, which reads back as "every folder is derived" —
    /// exactly how it behaved before.
    pub folders: BTreeSet<String>,
    /// Renders the list as short single-line rows instead of two-line cards.
    pub compact_view: bool,
    /// Lays the list out as a grid of cards, as many to a line as the width allows. Wins over
    /// `compact_view`, which is kept as it was so that leaving the grid goes back to the rows it left.
    /// On by default since 0.0.7, also for a file written before the field existed, unless that
    /// file chose Compacta (see [`SettingsStore::load`]).
    pub grid_view: bool,
    /// Interface language. Independent of the expansions themselves, which are never translated.
    pub lang: Lang,
    /// Light/dark appearance, or follow Windows.
    ///
    /// The hidden theme is written here as `Light`, with [`khipu_theme`](Self::khipu_theme) beside
    /// it. A version from before it existed would not know the word `Khipu`, call the whole file
    /// damaged and set it aside — and with it every folder. Written this way it reads a light
    /// theme and an unknown field, which it skips.
    #[serde(serialize_with = "theme_on_disk")]
    pub theme_mode: ThemeMode,
    /// Whether the hidden theme is the one being worn. Folded into `theme_mode` as soon as the file
    /// is read; see there for why it is a field of its own.
    pub khipu_theme: bool,
    /// Whether the hidden theme has been found, which is what puts it in Ajustes.
    pub khipu_theme_found: bool,
    /// Whether «Ultra oscuro» is the theme being worn. Written beside a `theme_mode` of `Dark`, for
    /// the reason [`khipu_theme`](Self::khipu_theme) is: a version from before it reads the plain
    /// dark theme, the nearest it has, instead of a damaged file.
    pub ultra_dark: bool,
    /// Whether the first-run screen has been seen. Defaults to `false`, which is also what an
    /// older settings file without the field deserialises to — so an existing install shows the
    /// screen once and then never again, and a fresh one shows it on its very first start.
    pub onboarding_done: bool,
    /// The shortcut that opens the search window, as [`crate::hotkey::Shortcut::to_config`] writes
    /// it. `None` is the default, Alt+Space — kept as nothing rather than as "Alt+Space" so that
    /// the default keeps its fallback to Alt+Shift+Space, which a shortcut somebody chose does not
    /// get. Something unreadable here also starts with the default.
    pub launcher_shortcut: Option<String>,
    /// The expansions marked with a star, by trigger — kept here for the same reason folders are:
    /// `expansions.yml` has nowhere to put it. Every operation that changes a trigger carries its star along,
    /// exactly as it carries its folder.
    pub favorites: BTreeSet<String>,
    /// The release whose «Novedades» card has been closed. Nothing, as in a file from before the
    /// card existed, means an update nobody has been told about yet.
    pub whats_new_seen: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub library_review_seen: bool,
    /// Expansion files beside the library that this version does not read, already pointed out
    /// once. See [`crate::install::Layout::unread_libraries`].
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub unread_libraries_seen: BTreeSet<String>,
    /// The programs expansions stay off in (see [`crate::exclusions`]), each with the name it had
    /// when chosen, so the list shows it the same way even once the program is closed.
    pub excluded_apps: Vec<crate::exclusions::ExcludedApp>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            prefix: DEFAULT_PREFIX.to_string(),
            window_pos: None,
            window_size: None,
            folder_by_trigger: BTreeMap::new(),
            folders: BTreeSet::new(),
            compact_view: false,
            grid_view: true,
            lang: Lang::default(),
            theme_mode: ThemeMode::default(),
            khipu_theme: false,
            khipu_theme_found: false,
            ultra_dark: false,
            onboarding_done: false,
            launcher_shortcut: None,
            favorites: BTreeSet::new(),
            whats_new_seen: None,
            library_review_seen: false,
            unread_libraries_seen: BTreeSet::new(),
            excluded_apps: Vec::new(),
        }
    }
}

/// `theme_mode` as an older version can read it. See [`Settings::theme_mode`].
fn theme_on_disk<S: serde::Serializer>(mode: &ThemeMode, out: S) -> Result<S::Ok, S::Error> {
    match mode {
        ThemeMode::Khipu => ThemeMode::Light.serialize(out),
        ThemeMode::UltraDark => ThemeMode::Dark.serialize(out),
        other => other.serialize(out),
    }
}

impl Settings {
    pub fn t(&self) -> &'static Strings {
        self.lang.strings()
    }

    pub fn folder_of(&self, trigger: &str) -> Option<&str> {
        self.folder_by_trigger.get(trigger).map(|s| s.as_str())
    }

    /// Files `trigger` under `folder`, or under none. The folder it leaves is declared first.
    ///
    /// A folder made by an import or by typing a new name in the editor exists only through its
    /// assignments. Moving the last expansion out of one would then make the folder itself vanish,
    /// and the library's filter with it: a reorganisation deleting a folder nobody asked to delete.
    /// Declared, it stays as the empty folder it now is, exactly like one made with "+ Nueva
    /// carpeta". Renames and prefix changes rewrite the map directly and do not come through here.
    pub fn set_folder(&mut self, trigger: &str, folder: Option<String>) {
        if let Some(left) = self.folder_by_trigger.get(trigger) {
            self.folders.insert(left.clone());
        }
        match folder.filter(|f| !f.trim().is_empty()) {
            Some(f) => {
                self.folder_by_trigger.insert(trigger.to_string(), f.trim().to_string());
            }
            None => {
                self.folder_by_trigger.remove(trigger);
            }
        }
    }

    /// Keeps a folder assignment attached to its match when the trigger text itself changes
    /// (editing a trigger, or a bulk prefix rename).
    pub fn rename_trigger(&mut self, old: &str, new: &str) {
        self.rename_triggers([(old, new)]);
    }

    /// The same for many renames made at once. Everything is lifted before any of it is set down,
    /// so a chain (`;a` becomes `;;a` while `;;a` becomes `;;;a`) moves each one step and no further.
    pub fn rename_triggers<'a>(&mut self, renames: impl IntoIterator<Item = (&'a str, &'a str)>) {
        let moving: Vec<_> = renames
            .into_iter()
            .map(|(old, new)| (new, self.folder_by_trigger.remove(old), self.favorites.remove(old)))
            .collect();
        for (new, folder, favorite) in moving {
            if let Some(folder) = folder {
                self.folder_by_trigger.insert(new.to_string(), folder);
            }
            if favorite {
                self.favorites.insert(new.to_string());
            }
        }
    }

    pub fn remove_trigger(&mut self, trigger: &str) {
        self.folder_by_trigger.remove(trigger);
        self.favorites.remove(trigger);
    }

    pub fn is_favorite(&self, trigger: &str) -> bool {
        self.favorites.contains(trigger)
    }

    pub fn set_favorite(&mut self, trigger: &str, on: bool) {
        if on {
            self.favorites.insert(trigger.to_owned());
        } else {
            self.favorites.remove(trigger);
        }
    }

    /// Drops every folder assignment whose trigger is not in `live`, and says how many went.
    ///
    /// The interface keeps this map in step as expansions are added, renamed and deleted through
    /// it. Nothing keeps it in step with the file, and the file is meant to be edited by hand —
    /// that is the whole point of the portable folder. Delete a match in `expansions.yml` and its
    /// assignment stays behind, keyed to a trigger that no longer exists.
    ///
    /// Such a key cannot be reached from anywhere: the list groups only rows that exist, so no
    /// folder header is drawn for it and there is nothing to click to rename or delete it. It is
    /// not inert, though. [`all_folder_names`](Self::all_folder_names) reads the map's *values*,
    /// so the orphan keeps its folder in the edit form's picker, offering a folder that holds
    /// nothing, and keeps that name reserved against a real folder being renamed onto it.
    pub fn drop_folders_not_in(&mut self, live: &std::collections::HashSet<String>) -> usize {
        let before = self.folder_by_trigger.len() + self.favorites.len();
        self.folder_by_trigger
            .retain(|trigger, _| live.contains(trigger));
        // A star on a trigger that is gone would come back, unasked, on whatever expansion is
        // given that trigger next.
        self.favorites.retain(|trigger| live.contains(trigger));
        before - self.folder_by_trigger.len() - self.favorites.len()
    }

    /// Every folder there is: the ones somebody made, plus the ones implied by an assignment.
    ///
    /// The union rather than either half. `folders` alone would lose the folders of a settings file
    /// written before it existed, and the assignments alone would lose every empty folder — and an
    /// empty folder is a perfectly ordinary thing to have five seconds after making one.
    pub fn all_folder_names(&self) -> Vec<String> {
        let mut set: BTreeSet<&str> = self.folder_by_trigger.values().map(String::as_str).collect();
        set.extend(self.folders.iter().map(String::as_str));
        set.into_iter().map(str::to_owned).collect()
    }

    /// Declares a folder, whether or not anything is in it yet. Returns `false` if that name was
    /// already taken, which is what the create dialog reports rather than silently merging two.
    pub fn create_folder(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.all_folder_names().iter().any(|f| f == name) {
            return false;
        }
        self.folders.insert(name.to_owned());
        true
    }

    /// Forgets a folder's *declaration*. The assignments pointing at it are the caller's business:
    /// deleting a folder in this app deletes its expansions, and that is [`crate::app::AppState`]'s
    /// decision to carry out, not this file's.
    pub fn forget_folder(&mut self, name: &str) {
        self.folders.remove(name);
    }
}

/// Why the settings on disk were not the ones the app started with — kept until there is a window
/// to say it in, since [`SettingsStore::load`] runs long before one exists.
pub enum SettingsIssue {
    /// The file is there but could not be read. Left exactly where it is.
    Unreadable(std::io::Error),
    /// The file is there and readable but is not settings any more. `kept_at` is where its
    /// contents were put, or `None` if even that could not be done.
    Damaged { kept_at: Option<PathBuf> },
}

/// The file without the mark some editors put in front of UTF-8 text, which JSON does not allow.
fn without_mark(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)
}

pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(manager_dir: &Path) -> Self {
        Self {
            path: manager_dir.join("settings.json"),
        }
    }

    /// Reads the settings, and says what went wrong if anything did.
    ///
    /// Every failure used to collapse into `unwrap_or_default()`. That is the right *state* to
    /// carry on with, and the wrong thing to say nothing about: `folder_by_trigger` is the only
    /// copy of the folder structure there is, and the next of the app's dozen-odd saves writes the
    /// defaults straight over the file it came from. Losing all of it is survivable. Losing all of
    /// it without a word, and with the first-run screen suppressed so there is not even that hint,
    /// is not.
    ///
    /// A file that cannot be opened is reported as [`SettingsIssue::Unreadable`] and startup stops
    /// there: it is very probably still good, and the first save would write defaults over it. One
    /// that opens but is not settings any more is copied aside first, then reported.
    pub fn load(&self) -> (Settings, Option<SettingsIssue>) {
        let (mut settings, issue) = match std::fs::read(&self.path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return (Settings { lang: Lang::of_windows(), ..Settings::default() }, None);
            }
            Ok(bytes) => match serde_json::from_slice::<Settings>(without_mark(&bytes)) {
                Ok(mut settings) => {
                    // The grid is what a file without the field gets, since 0.0.7. Somebody who
                    // chose Compacta before the grid existed made a choice, though, and keeps it.
                    let says_grid = serde_json::from_slice::<serde_json::Value>(without_mark(&bytes))
                        .is_ok_and(|v| v.get("grid_view").is_some());
                    if settings.compact_view && !says_grid {
                        settings.grid_view = false;
                    }
                    (settings, None)
                }
                Err(_) => (
                    Settings::default(),
                    Some(SettingsIssue::Damaged {
                        kept_at: self.keep_damaged_copy(),
                    }),
                ),
            },
            // Read errors are kept apart from parse errors on purpose. A file that cannot be
            // opened is very probably still perfectly good — a scanner holding it, a share that
            // dropped — and moving it aside for that would be the one action that could actually
            // lose something.
            Err(e) => (
                Settings::default(),
                Some(SettingsIssue::Unreadable(e)),
            ),
        };
        // A settings file means this app has run here before, so whoever is at the keyboard has
        // already been past a first run — even if their file predates this field and therefore
        // deserialises it as `false`, and even if it is one of the broken ones above. Only a
        // folder with no settings at all is genuinely new.
        settings.onboarding_done = true;
        // Wearing the hidden theme means it was found: a file that says one without the other must
        // not leave someone in a theme whose option they cannot see. One that lost both — saved by
        // 0.0.5, say — loses the theme, and the same arrows in Consejos find it again.
        if settings.khipu_theme {
            settings.theme_mode = ThemeMode::Khipu;
            settings.khipu_theme_found = true;
        } else if settings.ultra_dark && settings.theme_mode == ThemeMode::Dark {
            settings.theme_mode = ThemeMode::UltraDark;
        }
        (settings, issue)
    }

    /// Moves a settings file that will not parse out of the way, under a timestamped name.
    ///
    /// Not left where it is, because the next save would write over the only copy of the folder
    /// assignments; not deleted, for the same reason. Timestamped exactly as the match file's
    /// backups are — a second bad file must not erase the first, which is the one more likely to
    /// still hold something worth reading.
    fn keep_damaged_copy(&self) -> Option<PathBuf> {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let target = self.path.with_extension(format!("json.{ts}.bad"));
        crate::disk::rename(&self.path, &target).ok().map(|()| target)
    }

    pub fn save(&self, settings: &Settings) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // A serialization failure used to be swallowed and `{}` written in its place: a valid,
        // empty settings file, every folder assignment gone, reported as a success. Nothing in
        // `Settings` can actually fail to serialize — serde_json writes a non-finite float as
        // `null` rather than erroring, and there is nothing else in here that could — but "cannot
        // happen" and "erases everything in silence if it does" is not a pair worth keeping.
        let json = serde_json::to_string_pretty(settings)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

        // A refused flush is not worth a word here: the folder is carried on USB sticks and network
        // shares, where it can fail on a write that was perfectly fine.
        crate::disk::replace(&self.path, json.as_bytes()).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn malformed_preferences_are_kept_and_locked_ones_left_in_place() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = scratch("preserve-settings");
        let store = SettingsStore::new(&dir);
        std::fs::write(&store.path, "{").unwrap();
        let Some(SettingsIssue::Damaged { kept_at: Some(kept) }) = store.load().1 else {
            panic!("a malformed file has to be reported and kept");
        };
        assert_eq!(std::fs::read(&kept).unwrap(), b"{");
        std::fs::write(&store.path, r#"{"favorites":[";demo"]}"#).unwrap();
        let locked = std::fs::OpenOptions::new().read(true).share_mode(0).open(&store.path).unwrap();
        assert!(matches!(store.load().1, Some(SettingsIssue::Unreadable(_))));
        drop(locked);
        assert_eq!(std::fs::read(&store.path).unwrap(), br#"{"favorites":[";demo"]}"#);
        let (settings, issue) = store.load();
        assert!(issue.is_none() && settings.is_favorite(";demo"));
    }

    fn live(triggers: &[&str]) -> HashSet<String> {
        triggers.iter().map(|t| t.to_string()).collect()
    }

    fn settings_with(pairs: &[(&str, &str)]) -> Settings {
        let mut s = Settings::default();
        for (trigger, folder) in pairs {
            s.folder_by_trigger
                .insert(trigger.to_string(), folder.to_string());
        }
        s
    }

    /// The star follows its expansion: renamed with it, gone with it, and never left behind on a
    /// trigger nothing has any more. An old settings file, written before stars, has none.
    #[test]
    fn the_star_follows_its_trigger() {
        let mut s = Settings::default();
        s.set_favorite(":firma", true);
        s.set_favorite(":hola", true);
        s.rename_trigger(":firma", ";firma");
        assert!(s.is_favorite(";firma") && !s.is_favorite(":firma"));
        s.remove_trigger(":hola");
        assert!(!s.is_favorite(":hola"));
        s.set_favorite(":suelta", true);
        assert_eq!(s.drop_folders_not_in(&live(&[";firma"])), 1);
        assert_eq!(s.favorites.iter().collect::<Vec<_>>(), [";firma"]);
        s.set_favorite(";firma", false);
        assert!(s.favorites.is_empty());
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.favorites.is_empty());
    }

    /// A new install starts with `;`; a file that says nothing about the prefix keeps the `:` its
    /// expansions were written with, and one that says something keeps what it says.
    #[test]
    fn the_semicolon_is_only_for_new_installs() {
        assert_eq!(Settings::default().prefix, ";");
        let silent: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(silent.prefix, ":");
        let said: Settings = serde_json::from_str(r#"{"prefix": "//"}"#).unwrap();
        assert_eq!(said.prefix, "//");
    }

    /// Moving the last expansion out of a folder that existed only through its assignments empties
    /// the folder; it does not delete it.
    #[test]
    fn moving_out_the_last_expansion_keeps_the_folder() {
        let mut s = settings_with(&[(":uno", "Importada")]);
        s.set_folder(":uno", Some("Otra".into()));
        assert_eq!(s.all_folder_names(), vec!["Importada".to_string(), "Otra".to_string()]);
        s.set_folder(":uno", None);
        assert_eq!(s.all_folder_names(), vec!["Importada".to_string(), "Otra".to_string()]);
        assert_eq!(s.folder_of(":uno"), None);
    }

    /// The case that put this here: a match deleted by hand in `expansions.yml` leaves an assignment
    /// keyed to a trigger nothing can reach, and its folder goes on appearing in the picker.
    #[test]
    fn an_assignment_whose_trigger_is_gone_is_dropped() {
        let mut s = settings_with(&[(":firma", "Trabajo"), (":borrado", "Fantasma")]);
        assert_eq!(s.drop_folders_not_in(&live(&[":firma"])), 1);
        assert_eq!(s.all_folder_names(), vec!["Trabajo".to_string()]);
    }

    /// A folder that still has a real expansion in it must survive, even when another expansion
    /// filed under the same name has gone: the name is only dead once nothing is left in it.
    #[test]
    fn a_folder_survives_while_one_of_its_expansions_does() {
        let mut s = settings_with(&[(":uno", "Trabajo"), (":dos", "Trabajo")]);
        assert_eq!(s.drop_folders_not_in(&live(&[":uno"])), 1);
        assert_eq!(s.folder_of(":uno"), Some("Trabajo"));
        assert_eq!(s.all_folder_names(), vec!["Trabajo".to_string()]);
    }

    /// Nothing to do is reported as nothing to do — the caller only writes the file back when the
    /// count is non-zero, so a wrong answer here would mean a disk write on every single start.
    #[test]
    fn a_map_with_nothing_stale_in_it_is_left_alone() {
        let mut s = settings_with(&[(":uno", "Trabajo")]);
        assert_eq!(s.drop_folders_not_in(&live(&[":uno", ":otro"])), 0);
        assert_eq!(s.folder_of(":uno"), Some("Trabajo"));
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("khipu-settings-test-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The hidden theme comes back as itself, and goes on disk in words 0.0.5 already knew: an
    /// older version reading this file must find a light theme, not a damaged file.
    #[test]
    fn the_hidden_theme_round_trips_and_an_older_version_reads_light() {
        let dir = scratch("khipu-theme");
        let store = SettingsStore::new(&dir);
        let s = Settings {
            theme_mode: ThemeMode::Khipu,
            khipu_theme: true,
            khipu_theme_found: true,
            ..Settings::default()
        };
        store.save(&s).unwrap();

        let text = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(text.contains("\"theme_mode\": \"Light\"") || text.contains("\"theme_mode\":\"Light\""), "{text}");
        assert!(!text.contains("\"Khipu\""), "{text}");

        let (back, issue) = store.load();
        assert!(issue.is_none());
        assert_eq!(back.theme_mode, ThemeMode::Khipu);
        assert!(back.khipu_theme_found);

        // What 0.0.5 had: the same struct without the two new fields, unknown ones skipped.
        #[derive(Deserialize)]
        struct Older {
            theme_mode: ThemeMode,
        }
        let older: Older = serde_json::from_str(&text).unwrap();
        assert_eq!(older.theme_mode, ThemeMode::Light);
    }

    /// «Ultra oscuro» comes back as itself, and an older version reads the plain dark theme.
    #[test]
    fn ultra_dark_round_trips_and_an_older_version_reads_dark() {
        let dir = scratch("ultra-dark");
        let store = SettingsStore::new(&dir);
        let s = Settings { theme_mode: ThemeMode::UltraDark, ultra_dark: true, ..Settings::default() };
        store.save(&s).unwrap();
        let text = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(!text.contains("UltraDark"), "{text}");
        let (back, issue) = store.load();
        assert!(issue.is_none());
        assert_eq!(back.theme_mode, ThemeMode::UltraDark);

        #[derive(Deserialize)]
        struct Older {
            theme_mode: ThemeMode,
        }
        let older: Older = serde_json::from_str(&text).unwrap();
        assert_eq!(older.theme_mode, ThemeMode::Dark);
    }

    /// Worn means found, even when the file forgot to say so: the option must be there to leave by.
    #[test]
    fn the_grid_is_the_default_unless_compact_was_chosen_before_it() {
        let read = |name: &str, json: &str| {
            let dir = scratch(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("settings.json"), json).unwrap();
            SettingsStore::new(&dir).load().0
        };
        assert!(Settings::default().grid_view);
        assert!(read("grid-old-cards", r#"{"compact_view": false}"#).grid_view);
        let compact = read("grid-old-compact", r#"{"compact_view": true}"#);
        assert!(compact.compact_view && !compact.grid_view);
        assert!(!read("grid-said-no", r#"{"compact_view": false, "grid_view": false}"#).grid_view);
    }

    #[test]
    fn an_update_from_before_the_news_card_has_not_seen_it() {
        let dir = scratch("whats-new-seen");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), r#"{"compact_view": false}"#).unwrap();
        let store = SettingsStore::new(&dir);
        let (mut back, _) = store.load();
        assert_eq!(back.whats_new_seen, None);
        back.whats_new_seen = Some("0.0.7".into());
        store.save(&back).unwrap();
        assert_eq!(store.load().0.whats_new_seen.as_deref(), Some("0.0.7"));
    }

    #[test]
    fn wearing_the_hidden_theme_shows_its_option() {
        let dir = scratch("khipu-worn");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), r#"{"theme_mode": "Light", "khipu_theme": true}"#).unwrap();
        let (back, _) = SettingsStore::new(&dir).load();
        assert_eq!(back.theme_mode, ThemeMode::Khipu);
        assert!(back.khipu_theme_found);
    }

    /// A folder with no settings in it is the only genuinely new one, and the only one that should
    /// still be offered the first-run screen.
    #[test]
    fn a_folder_with_no_settings_yet_is_a_first_run() {
        let store = SettingsStore::new(&scratch("absent"));
        let (settings, issue) = store.load();
        assert!(issue.is_none());
        assert!(!settings.onboarding_done);
    }

    /// The round trip, and the proof that the temporary file the save writes through does not stay
    /// behind in the state folder.
    #[test]
    fn a_saved_file_reads_back_and_leaves_no_scratch_file() {
        let dir = scratch("roundtrip");
        let store = SettingsStore::new(&dir);
        store.save(&settings_with(&[(":firma", "Trabajo")])).unwrap();

        let (settings, issue) = store.load();
        assert!(issue.is_none());
        assert_eq!(settings.folder_of(":firma"), Some("Trabajo"));
        assert!(settings.onboarding_done, "the file was there, so this is not a first run");
        assert!(
            !dir.join("settings.json.tmp").exists(),
            "the file the save writes through must not survive it"
        );
    }

    /// The case this was written for: the file is unreadable as settings, so the app has to start
    /// with none — but the folder assignments must still exist somewhere afterwards, and the app
    /// must be told so it can say so.
    #[test]
    fn a_damaged_file_is_kept_and_reported_rather_than_overwritten() {
        let dir = scratch("damaged");
        let store = SettingsStore::new(&dir);
        let damaged = r#"{"folder_by_trigger": {":firma": "Trab"#;
        std::fs::write(dir.join("settings.json"), damaged).unwrap();

        let (settings, issue) = store.load();

        assert!(settings.folder_by_trigger.is_empty());
        let Some(SettingsIssue::Damaged { kept_at: Some(path) }) = issue else {
            panic!("a file that will not parse has to be reported as damaged, and kept");
        };
        assert_eq!(std::fs::read_to_string(&path).unwrap(), damaged);

        // And the save that follows — there is one within seconds of every start — must land on
        // the real file without touching what was put aside.
        store.save(&settings).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), damaged);
    }

    #[test]
    fn a_settings_file_saved_by_another_editor_still_opens() {
        let dir = std::env::temp_dir().join(format!("khipu-test-settings-bom-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let store = SettingsStore::new(&dir);

        // Notepad's «UTF-8 with BOM».
        std::fs::write(&path, "\u{feff}{\"folder_by_trigger\":{\";a\":\"Uno\"}}").unwrap();
        let (settings, issue) = store.load();
        assert!(issue.is_none());
        assert_eq!(settings.folder_of(";a"), Some("Uno"));

        // Bytes that are no text at all are damage, set aside like any other, and not a file that
        // could not be opened, which stops every start from then on.
        let garbage = b"{\"prefix\":\"\xff\xfe\"}";
        std::fs::write(&path, garbage).unwrap();
        let (_, issue) = store.load();
        let Some(SettingsIssue::Damaged { kept_at: Some(kept) }) = issue else { panic!("Not set aside") };
        assert_eq!(std::fs::read(kept).unwrap(), garbage);
        assert!(!path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
