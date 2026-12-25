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
//! change has to reach the disk, it belongs in this file, not in a view.

use super::draft::EditState;
use super::news::RELEASE;
use super::words;
use crate::autostart;
use crate::i18n::{fill, Lang, Strings};
use crate::settings::{Settings, SettingsStore};
use crate::theme::ThemeMode;
use crate::typing_watch::Health;
use crate::yaml::io as yaml_io;
use crate::yaml::model::{MatchEntry, MatchFile};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Far more characters than any row can display, so the width-aware trim the label does afterwards
/// still has plenty to work with.
const PREVIEW_MAX_CHARS: usize = 200;

/// Shortens `s` to `max_chars` characters, adding an ellipsis if anything was cut. Counts
/// characters rather than bytes, so it can never split one in half.
pub fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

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

/// Which half of a transfer the folder picker is standing in front of.
pub enum TransferDirection {
    /// Nothing has been named yet: the picker comes first, and the save dialog after it.
    Export,
    /// The file has already been read, so the picker can offer the folders it turned out to hold.
    Import,
}

/// One folder in the transfer picker, and whether it is travelling.
pub struct TransferGroup {
    /// `None` is the group of expansions that were never put in a folder.
    pub folder: Option<String>,
    pub count: usize,
    pub selected: bool,
}

/// An export or an import held back until the user says which folders it covers.
///
/// The document is carried here whole — already built, for an export, and already read, for an
/// import — and the folders are filtered out of it only when the picker is confirmed. An import
/// cannot ask the question any earlier than this: until the file has been read there is no way to
/// know which folders are in it.
pub struct PendingTransfer {
    pub direction: TransferDirection,
    pub export: crate::transfer::Export,
    pub groups: Vec<TransferGroup>,
    /// Imports only: expansions in the file that the picker does not offer, because nothing in
    /// their folder can be added. Added to the skipped count at the end. See
    /// [`crate::transfer::import_groups`].
    pub left_out: usize,
    pub issues: Vec<(usize, String, crate::transfer::ImportIssue)>,
}

impl PendingTransfer {
    /// Every folder selected to begin with, so confirming the picker without touching anything
    /// does exactly what the button did before the picker existed.
    ///
    /// Takes the groups already computed rather than working them out again: the caller had to
    /// count them to know whether the picker was worth showing at all.
    fn new(
        direction: TransferDirection,
        export: crate::transfer::Export,
        groups: Vec<(Option<String>, usize)>,
    ) -> Self {
        Self {
            direction,
            export,
            groups: groups
                .into_iter()
                .map(|(folder, count)| TransferGroup {
                    folder,
                    count,
                    selected: true,
                })
                .collect(),
            left_out: 0,
            issues: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BannerKind {
    Info,
    Error,
}

/// The changes that can be taken back, and the ones taken back that can be done again.
///
/// Saving, deleting, starring, switching off and filing into folders each push a step here — so
/// none of them needs to ask first whether it is wanted, and none of them is final the moment it is
/// done: the island offers «Deshacer» for a few seconds, and Ctrl+Z and the ⋯ menu go on offering it
/// after the island has gone.
///
/// Only while the list is as the last step left it. Anything that changes the list without a step
/// (the file edited by hand, the prefix renamed in Ajustes) makes `revision` fall behind, and the
/// history is let go of: putting back an old state would wipe out that change too, unseen.
#[derive(Default)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
    revision: u64,
}

/// One step of the [`History`]: everything as it was on the other side of it.
struct Step {
    state: Snapshot,
    /// Whether `expansions.yml` differs across it, so that taking it back must write the file and hand
    /// the expansions to the typing watcher again. Not for a star or a folder, which live in `settings.json` alone.
    file: bool,
    /// What the island said when it was done ("Expansión eliminada"), said again when it is undone.
    said: String,
}

/// How many steps back Ctrl+Z reaches. Each holds a copy of the expansions, so the history cannot
/// be endless; fifty is far more than anyone retraces, and small beside the expansions themselves.
const HISTORY_DEPTH: usize = 50;

/// The expansions, which of them are off, and the folders and stars filed against them — the
/// whole of what a save or a deletion touches, and nothing of the window's own preferences.
pub struct Snapshot {
    entries: Vec<MatchEntry>,
    off: BTreeSet<String>,
    folder_by_trigger: std::collections::BTreeMap<String, String>,
    folders: BTreeSet<String>,
    favorites: BTreeSet<String>,
    /// The list's revision when it was taken: see [`AppState::record`].
    revision: u64,
    /// The number the next message will take: one posted since is about the change made since.
    posted: u64,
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

/// How many messages have been posted: each takes the next number as its key.
static POSTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A message as the island shows it: what it says, whether it is an error and whether it can be
/// taken back, the share of its time still to go (none for an error, which waits to be closed), and
/// which message it is — a new one has a new key.
pub struct Note<'a> {
    /// Without its closing stop, which would sit oddly in front of «Deshacer».
    pub message: &'a str,
    pub kind: BannerKind,
    pub undo: bool,
    pub left: Option<f32>,
    pub key: u64,
}

pub struct Banner {
    pub kind: BannerKind,
    pub message: String,
    /// Set only on a message that announces a change, to the list as that change left it; it is
    /// always said by the island, which offers to take the change back — until anything else
    /// changes the list, when the offer would take that away too and is withdrawn.
    pub undo: Option<u64>,
    /// When it was posted: a plain message goes away by itself a few seconds after this.
    pub posted: Instant,
    /// Since when the pointer has been on it: its time does not run meanwhile.
    held: Option<Instant>,
    /// Which message this is, counted from the start: the island tells one from the next by it.
    pub seq: u64,
}

/// How long the island offers to undo: time to see what happened and change one's mind, and
/// not so long that the «+» is away when it is wanted. The pointer on it holds it.
pub const UNDO_LIFE: Duration = Duration::from_secs(8);

impl Banner {
    /// How long a message stays up by itself: one that needs nothing from anyone, long enough to
    /// read it twice and never so long it outstays the moment; one that offers an undo, for
    /// [`UNDO_LIFE`]. `None` for an error, which stays until it is closed.
    pub fn lifetime(&self) -> Option<std::time::Duration> {
        if self.kind != BannerKind::Info {
            return None;
        }
        if self.undo.is_some() {
            return Some(UNDO_LIFE);
        }
        let reading = 4.0 + 0.05 * self.message.chars().count() as f32;
        Some(std::time::Duration::from_secs_f32(reading.min(10.0)))
    }

    /// What is left of that, as of `now`.
    fn left(&self, now: Instant) -> Option<Duration> {
        Some(self.lifetime()?.saturating_sub(self.held.unwrap_or(now).saturating_duration_since(self.posted)))
    }

    /// The pointer came onto it, or went: its time stops, and goes on from where it was.
    fn hold(&mut self, over: bool, now: Instant) {
        if over {
            self.held.get_or_insert(now);
        } else if let Some(since) = self.held.take() {
            self.posted += now - since;
        }
    }
}

/// One expansion as the list draws it.
#[derive(Default)]
pub struct ListRow {
    pub trigger: String,
    /// What the user calls it, if they named it: drawn ahead of the text, and searched like it.
    pub name: Option<String>,
    /// The replacement, already shortened. Hard-capped here rather than at the widget:
    /// `Label::truncate` does the final width-aware trim, but it has to lay the text out to know
    /// where to cut, so handing it a multi-kilobyte replacement would make the row pay for glyphs
    /// nobody can see.
    pub preview: String,
    /// Switched off: kept, drawn dimmer, and absent from typing and from the launcher.
    pub off: bool,
    /// Starred: a filled star on its row, and ahead of the rest in the list and the launcher.
    pub favorite: bool,
    /// A form: it asks for its blanks before it writes, so its card wears a quiet mark that says so.
    pub form: bool,
    /// A date: `preview` is what it writes right now, drawn as a pill led by a clock.
    pub live: bool,
}

/// Everything the list screen needs, derived once from the expansions and the folder assignments.
///
/// Rebuilt only when something it depends on actually changes (see [`AppState::list`]). Deriving it
/// per frame instead meant re-reading every expansion, re-rendering every preview and re-sorting
/// every folder sixty times a second just to draw a list that had not moved — invisible at a dozen
/// expansions, and several milliseconds of pure waste at a few thousand.
#[derive(Default)]
pub struct ListCache {
    /// Folder navigation is rebuilt with the list, never re-sorted on every repaint.
    pub folder_names: Vec<String>,
    pub folders: std::collections::BTreeMap<String, crate::folders::FolderInfo>,
    pub rows: Vec<ListRow>,
    /// Every index into `rows`, in order: what the list shows with no folder picked. Kept so that
    /// case can be lent out like the other two instead of being counted out afresh every frame.
    pub all: Vec<usize>,
    /// Folder name → indices into `rows`, in the A→Z order folders are shown in.
    pub grouped: Vec<(String, Vec<usize>)>,
    /// Indices into `rows` for the expansions that belong to no folder.
    pub ungrouped: Vec<usize>,
    /// Expansions in the file, including the ones this list never shows — so the screen can tell
    /// "you have none yet" apart from "your search matched none".
    pub total_entries: usize,
    /// Whether any row is a date, whose text goes stale as the minutes pass; see [`clock_minute`].
    pub live: bool,
}

impl ListCache {
    /// Which rows are shown, in the order the file has them: with a folder picked its own, and with
    /// an empty name the ones in none. Lent from the cache's own grouping, so a frame costs neither
    /// a scan of the expansions nor a copy of the indices; `favorites` narrows whatever the folder
    /// shows, and only then is a list of its own built.
    pub fn shown(&self, folder: Option<&str>, favorites: bool) -> Cow<'_, [usize]> {
        let shown: &[usize] = match folder {
            None => &self.all,
            Some("") => &self.ungrouped,
            Some(folder) => {
                self.grouped.iter().find(|(name, _)| name == folder).map_or(&[], |(_, rows)| rows)
            }
        };
        if favorites {
            shown.iter().copied().filter(|&i| self.rows[i].favorite).collect()
        } else {
            shown.into()
        }
    }

    /// The triggers a Shift-click range is allowed to run over: `shown`, in the order it is drawn.
    ///
    /// Built at the moment of the click rather than kept beside the list: a range is only ever needed
    /// on the frame a row is actually clicked, which is at most one row in the whole list.
    pub fn triggers(&self, shown: &[usize]) -> Vec<String> {
        shown.iter().map(|&i| self.rows[i].trigger.clone()).collect()
    }
}

/// What the cached list was built from. Anything that can change the list changes this, so a stale
/// cache cannot survive.
#[derive(PartialEq)]
pub(super) struct ListCacheKey {
    revision: u64,
    search: String,
    lang: Lang,
    /// Belt and braces alongside `revision`: even if some future edit path forgot to bump the
    /// revision, adding or removing an expansion or a folder assignment still invalidates the cache.
    entry_count: usize,
    folder_assignment_count: usize,
    /// The minute it was built in, so a date row never shows a time already gone: see
    /// [`clock_minute`].
    minute: u64,
}

/// The minutes since 1970. The list is rebuilt when it turns, which keeps its date rows true: every
/// time zone sits a whole number of minutes from UTC, so a local minute turns when this one does.
/// One rebuild a minute, and only while the list is on screen, which asks for it
/// when it shows a date, see [`seconds_to_next_minute`].
fn clock_minute() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 60)
}

/// How long until [`clock_minute`] turns.
pub fn seconds_to_next_minute() -> std::time::Duration {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    std::time::Duration::from_secs(60) - std::time::Duration::from_millis((now.as_millis() % 60_000) as u64)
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
    pub(super) prefix_before: Option<String>,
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
    pub(super) history: History,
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
    pub(super) list_revision: u64,
    /// The revision Dev's typing watch was last given. See [`AppState::publish_typing`].
    pub(super) typing_published: u64,
    /// What it was given has changed with the expansions as they were.
    pub(super) typing_stale: bool,
    pub(super) list_cache: Option<Rc<ListCache>>,
    pub(super) list_cache_key: Option<ListCacheKey>,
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

    pub fn set_info_banner(&mut self, message: impl Into<String>) {
        self.post(BannerKind::Info, message.into());
    }

    pub fn set_error_banner(&mut self, message: impl Into<String>) {
        self.post(BannerKind::Error, message.into());
    }

    /// Where a message goes: the banner, or the dialog in front of it while Ajustes is open.
    fn post(&mut self, kind: BannerKind, message: String) {
        let seq = POSTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let banner = Some(Banner { kind, message, undo: None, posted: Instant::now(), held: None, seq });
        if self.settings_open {
            self.settings_note = banner;
        } else {
            self.banner = banner;
        }
    }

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
    pub fn set_launcher_shortcut(&mut self, wanted: crate::hotkey::Shortcut) {
        self.shortcut_capture = None;
        let list: &[crate::hotkey::Shortcut] = if wanted == crate::hotkey::DEFAULT {
            &crate::hotkey::CANDIDATES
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
        let stored = (wanted != crate::hotkey::DEFAULT).then(|| wanted.to_config());
        if self.settings.launcher_shortcut != stored {
            self.settings.launcher_shortcut = stored;
            if let Err(e) = self.settings_store.save(&self.settings) {
                let msg = fill(self.t().launcher_shortcut_save_error, &[("err", &crate::i18n::explain_io(self.t(), &e))]);
                self.set_error_banner(msg);
            }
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

    /// Every expansion this app manages, as trigger, name and one-line preview, for the search window.
    /// The ones switched off are left out: the launcher fires expansions, and these do not fire.
    ///
    /// Starred ones come first. The launcher ranks by what the query matched and keeps this order
    /// inside each rank, so a star lifts an expansion among its equals without beating a trigger typed
    /// out in full.
    pub fn list_all(&self) -> Vec<super::search::Hit> {
        let t = self.t();
        let mut hits: Vec<_> = self
            .match_file
            .entries
            .iter()
            .filter_map(|entry| match entry {
                MatchEntry::Simple(m) if !self.match_file.is_off(&m.trigger) && entry.is_safely_editable() => {
                    Some(super::search::Hit {
                        trigger: m.trigger.clone(),
                        entry: Some(m.clone()),
                        name: entry.name().map(str::to_owned),
                        // A form reads as the message it writes, its questions drawn as pills
                        // the way the editor and the list draw them.
                        preview: entry.preview(t),
                        live: entry.is_live(),
                    })
                }
                _ => None,
            })
            .collect();
        // Stable, so each half keeps the file's order.
        hits.sort_by_key(|hit| !self.settings.is_favorite(&hit.trigger));
        hits
    }

    /// Stars or unstars one expansion, at once: a star is a mark on the list, not an edit, and
    /// asking for Guardar to keep one would be asking for a step nobody expects.
    pub fn set_favorite(&mut self, trigger: &str, on: bool) {
        if self.settings.is_favorite(trigger) == on {
            return;
        }
        let before = self.snapshot();
        self.settings.set_favorite(trigger, on);
        self.touch_list();
        if let Err(e) = self.settings_store.save(&self.settings) {
            let msg = fill(words::text(
                self,
                "No se pudo guardar el favorito. {err}",
                "Could not save the favorite. {err}",
                "Hindi ma-save ang paborito. {err}",
                "पसंदीदा सहेजा नहीं जा सका। {err}",
            ), &[("err", &crate::i18n::explain_io(self.t(), &e))]);
            self.set_error_banner(msg);
        }
        self.record(before, false);
    }

    /// Stops expanding in `app`. See [`crate::exclusions`].
    pub fn exclude_app(&mut self, app: crate::exclusions::ExcludedApp) {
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
    pub fn open_apps(&self) -> Vec<crate::exclusions::ExcludedApp> {
        let excluded = |exe: &str| self.settings.excluded_apps.iter().any(|a| a.exe.eq_ignore_ascii_case(exe));
        crate::exclusions::open_apps().into_iter().filter(|app| !excluded(&app.exe)).collect()
    }

    /// Saves the list. The typing watch gets it with the expansions, saved or not.
    fn write_exclusions(&mut self, done: String) {
        self.typing_stale = true;
        if let Err(e) = self.settings_store.save(&self.settings) {
            let msg = fill(words::text(
                self,
                "No se pudo guardar la lista. {err}",
                "Could not save the list. {err}",
                "Hindi ma-save ang listahan. {err}",
                "सूची सहेजी नहीं जा सकी। {err}",
            ), &[("err", &crate::i18n::explain_io(self.t(), &e))]);
            self.set_error_banner(msg);
            return;
        }
        self.set_info_banner(done);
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

    /// Hands the typing watch the expansions and «No expandir en», once per change to them. The shell
    /// calls it after every change to anything here.
    pub fn publish_typing(&mut self) {
        if std::mem::take(&mut self.typing_stale) || self.typing_published != self.list_revision {
            self.typing_published = self.list_revision;
            self.library_issues = crate::transfer::library_issues(&self.match_file);
            crate::typing_watch::publish(&self.match_file, &self.settings.excluded_apps);
        }
    }

    /// The list as it should be drawn, rebuilding it only if something it depends on has changed.
    /// Nothing but the copy it keeps is touched, so asking for it is no change of the model: a screen
    /// asks through [`crate::screens::Khipu::list`].
    ///
    /// Handed out behind an [`Rc`] so a caller can hold on to it while still mutating the rest of
    /// the state — selecting a row, opening the editor, deleting something — without the borrow
    /// checker forcing the whole list to be re-derived just to satisfy it.
    pub fn list(&mut self) -> Rc<ListCache> {
        let key = ListCacheKey {
            revision: self.list_revision,
            search: self.search.clone(),
            lang: self.settings.lang,
            entry_count: self.match_file.entries.len(),
            folder_assignment_count: self.settings.folder_by_trigger.len(),
            // Only a list showing a date has a reason to be rebuilt as the minutes turn.
            minute: if self.list_cache.as_ref().is_some_and(|c| c.live) { clock_minute() } else { 0 },
        };
        if self.list_cache_key.as_ref() == Some(&key)
            && let Some(list) = &self.list_cache
        {
            return Rc::clone(list);
        }
        let list = Rc::new(self.build_list());
        self.list_cache = Some(Rc::clone(&list));
        self.list_cache_key = Some(key);
        list
    }

    fn build_list(&self) -> ListCache {
        let t = self.t();
        let query = self.search.trim().to_lowercase();

        // Only text, date and form expansions are ever surfaced — anything else (shell commands, regex
        // matches, per-app conditionals, ...) stays untouched in the YAML file but out of this
        // list, by design, so coworkers only ever see the kinds they are meant to use.
        let mut rows: Vec<ListRow> = Vec::new();
        for entry in self.match_file.entries.iter().filter(|e| e.is_safely_editable()) {
            let preview = entry.preview(t);
            if !query.is_empty() {
                let matches = entry.trigger_str().to_lowercase().contains(&query)
                    || entry.name().is_some_and(|name| name.to_lowercase().contains(&query))
                    || preview.to_lowercase().contains(&query);
                if !matches {
                    continue;
                }
            }
            rows.push(ListRow {
                trigger: entry.trigger_label(),
                name: entry.name().map(str::to_owned),
                preview: truncate(&preview, PREVIEW_MAX_CHARS),
                off: self.match_file.is_off(entry.trigger_str()),
                favorite: self.settings.is_favorite(entry.trigger_str()),
                form: matches!(entry, crate::yaml::model::MatchEntry::Simple(m) if m.as_form().is_some()),
                live: entry.is_live(),
            });
        }

        // Starred ones go to the top and what is switched off to the bottom: of the whole list, and
        // so of every folder too, since the buckets below are filled in this order. Off outranks the
        // star: an expansion that does not fire is not one to keep at hand. The sort is stable, so
        // each band keeps the file's order.
        rows.sort_by_key(|row| (row.off, !row.favorite));

        // Grouped in one pass (O(n)) rather than re-scanning the rows once per folder name
        // (O(folders × n)). `BTreeMap` also gives the A→Z folder ordering for free.
        let mut grouped: std::collections::BTreeMap<String, Vec<usize>> =
            std::collections::BTreeMap::new();
        let mut ungrouped: Vec<usize> = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            match self.settings.folder_of(&row.trigger) {
                // The folder name is only copied the first time it's seen, not once per row.
                Some(folder) => match grouped.get_mut(folder) {
                    Some(bucket) => bucket.push(index),
                    None => {
                        grouped.insert(folder.to_string(), vec![index]);
                    }
                },
                None => ungrouped.push(index),
            }
        }

        // The order the list is drawn in is one of `all`, `ungrouped` or a folder's bucket, picked
        // by the screen's filter: [`ListCache::shown`]. The one place that needs it as triggers
        // builds it at the moment it is asked for: [`ListCache::triggers`].
        let rows_live = rows.iter().any(|row| row.live);
        ListCache {
            folder_names: self.settings.all_folder_names(),
            folders: crate::folders::summarize(&self.match_file.entries, &self.settings),
            all: (0..rows.len()).collect(),
            rows,
            grouped: grouped.into_iter().collect(),
            ungrouped,
            total_entries: self.match_file.entries.len(),
            live: rows_live,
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
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && crate::install::is_packaged() => {
                self.set_error_banner(t.autostart_vetoed.to_string());
            }
            Err(e) => {
                self.set_error_banner(fill(t.autostart_error, &[("err", &crate::i18n::explain_io(t, &e))]));
            }
        }
    }

    pub fn set_prefix(&mut self, prefix: String) {
        if prefix.trim().is_empty() {
            return;
        }
        // The first prefix left behind is the one the expansions still carry, however many are
        // tried after it (or typed a key at a time) before they are renamed.
        if self.prefix_before.is_none() && self.settings.prefix != prefix {
            self.prefix_before = Some(self.settings.prefix.clone());
        }
        self.settings.prefix = prefix;
        self.prefix_due = true;
        if let Err(e) = self.settings_store.save(&self.settings) {
            let msg = fill(self.t().prefix_save_error, &[("err", &crate::i18n::explain_io(self.t(), &e))]);
            self.set_error_banner(msg);
        }
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        if self.settings.theme_mode == mode {
            return;
        }
        self.settings.theme_mode = mode;
        self.settings.khipu_theme = mode == ThemeMode::Khipu;
        self.settings.ultra_dark = mode == ThemeMode::UltraDark;
        self.save_theme_settings();
        self.ask(Ask::Theme);
    }

    fn save_theme_settings(&mut self) {
        if let Err(e) = self.settings_store.save(&self.settings) {
            let msg = fill(self.t().theme_save_error, &[("err", &crate::i18n::explain_io(self.t(), &e))]);
            self.set_error_banner(msg);
        }
    }

    /// The hidden theme has just been found (↑ ↑ ↓ ↓ ← → ← → in Consejos). It joins the other three
    /// in Ajustes for good, and Ajustes opens with it pointed out — offered, not put on: wearing it
    /// is still the user's click.
    ///
    /// Found again, it is pointed out again; nothing else happens twice.
    pub fn find_khipu_theme(&mut self) {
        if !self.settings.khipu_theme_found {
            self.settings.khipu_theme_found = true;
            self.save_theme_settings();
        }
        self.open_settings();
        self.khipu_spotlight = Some(Instant::now());
    }

    pub fn set_language(&mut self, lang: Lang) {
        if self.settings.lang == lang {
            return;
        }
        self.settings.lang = lang;
        if let Err(e) = self.settings_store.save(&self.settings) {
            let msg = fill(self.t().language_save_error, &[("err", &crate::i18n::explain_io(self.t(), &e))]);
            self.set_error_banner(msg);
        }
        self.ask(Ask::Language);
    }

    /// Right after a new prefix is picked in Ajustes: if expansions still carry the one before,
    /// one question offers to change them too. Nothing to change, nothing asked — the new prefix
    /// was only ever for the expansions still to come.
    pub fn offer_prefix_rename(&mut self) {
        self.prefix_due = false;
        let new_prefix = self.settings.prefix.clone();
        let before = self.prefix_before.clone();
        let mut renamed = Vec::new();
        let mut resulting: Vec<String> = Vec::new();

        for entry in &self.match_file.entries {
            if let MatchEntry::Simple(m) = entry {
                // What stays as it is (`:--`, a trigger already wearing the new prefix) is still
                // listed below, so a rename that would land on one of them is caught as the
                // collision it is. The rule itself: [`crate::folders::retarget`].
                let new_trigger = crate::folders::retarget(&m.trigger, before.as_deref(), &new_prefix)
                    .unwrap_or_else(|| m.trigger.clone());
                resulting.push(new_trigger.clone());
                if new_trigger != m.trigger {
                    renamed.push((m.trigger.clone(), new_trigger));
                }
            } else {
                resulting.push(entry.trigger_label());
            }
        }

        let t = self.t();
        if renamed.is_empty() {
            return;
        }

        let mut seen = std::collections::HashSet::new();
        let mut collisions = Vec::new();
        for r in &resulting {
            if !seen.insert(crate::folders::reservation(r)) {
                collisions.push(r.clone());
            }
        }
        if !collisions.is_empty() {
            self.set_error_banner(fill(
                t.prefix_collision,
                &[("list", &collisions.join(", "))],
            ));
            return;
        }

        self.prefix_rename = Some(renamed);
    }

    /// The prefix question answered yes: exactly the renames it listed.
    pub fn accept_prefix_rename(&mut self) {
        let Some(renamed) = self.prefix_rename.take() else {
            return;
        };
        let t = self.t();
        let before = self.snapshot();

        // Exactly the renames the question listed: worked out again here, `:--` lost its symbols
        // to the prefix alone, a change nobody was shown and the collision check never saw.
        let by_old: std::collections::HashMap<&str, &str> =
            renamed.iter().map(|(old, new)| (old.as_str(), new.as_str())).collect();
        for entry in &mut self.match_file.entries {
            if let MatchEntry::Simple(m) = entry
                && let Some(new) = by_old.get(m.trigger.as_str())
            {
                m.rename(new);
            }
        }
        self.match_file
            .rename_triggers(renamed.iter().map(|(old, new)| (old.as_str(), new.as_str())));
        for (old, new) in &renamed {
            self.settings.rename_trigger(old, new);
            self.selection_rename(old, new);
        }
        let persisted = self.persist_assignments();
        self.touch_list();
        // From here on the expansions carry the new prefix.
        let prefix_before = self.prefix_before.take();

        if !persisted || !self.save_and_announce(crate::i18n::fill_count(t.prefix_applied, renamed.len(), &[])) {
            // Still the old prefix on disk, so still the old one here, and the offer still to be made.
            self.put_back(before);
            for (old, new) in &renamed {
                self.selection_rename(new, old);
            }
            self.prefix_before = prefix_before;
        }
    }

    /// Removes every entry whose trigger is in `triggers`, cleaning up their folder assignments
    /// too. Matches by trigger rather than index, which moves as they go.
    fn remove_by_triggers(&mut self, triggers: &[String]) {
        // A `HashSet` membership check keeps this O(n) even for a huge bulk delete — `.retain`
        // with `.any(...)` over `triggers` for every entry would be O(entries × triggers), which
        // gets slow fast once both sides are in the thousands.
        let to_remove: std::collections::HashSet<&str> = triggers.iter().map(String::as_str).collect();
        self.match_file
            .entries
            .retain(|e| !to_remove.contains(e.trigger_str()));
        self.match_file.prune_off();
        for t in triggers {
            self.settings.remove_trigger(t);
            self.selection_forget(t);
        }
        let _ = self.settings_store.save(&self.settings);
        self.touch_list();
    }

    /// Follows a renamed expansion through the selection.
    ///
    /// `selected` and `selection_anchor` hold trigger strings, and a trigger is not an identity —
    /// it is the one thing about an expansion the user is most likely to change. Renaming without
    /// this leaves the old name behind: the bar counts a row that is no longer there, and the next
    /// drag carries the dead name into [`assign_folder_to_triggers`].
    fn selection_rename(&mut self, old: &str, new: &str) {
        if self.selected.remove(old) {
            self.selected.insert(new.to_string());
        }
        if self.selection_anchor.as_deref() == Some(old) {
            self.selection_anchor = Some(new.to_string());
        }
    }

    /// Drops a deleted expansion from the selection. The anchor goes with it: a Shift-click
    /// extending from a row that no longer exists finds nothing to measure from and silently
    /// degrades into a plain click, which is a worse answer than starting a fresh range.
    fn selection_forget(&mut self, trigger: &str) {
        self.selected.remove(trigger);
        if self.selection_anchor.as_deref() == Some(trigger) {
            self.selection_anchor = None;
        }
    }

    pub fn toggle_selected(&mut self, trigger: &str) {
        if !self.selected.remove(trigger) {
            self.selected.insert(trigger.to_string());
        }
        self.selection_anchor = Some(trigger.to_string());
    }

    /// A click that ticks a row, by the conventions of a Windows file list: Ctrl adds or removes one,
    /// and Shift extends from the last one clicked to this. Either starts choosing several, and while
    /// that goes on a plain click is a Ctrl-click.
    ///
    /// `visible_order` is the list exactly as drawn, so a Shift range covers what the user actually
    /// sees between the two rows rather than some hidden underlying order.
    pub fn click_select(
        &mut self,
        trigger: &str,
        ctrl: bool,
        shift: bool,
        visible_order: &[String],
    ) {
        let ctrl = ctrl || self.picking;
        self.picking = true;
        if shift
            && let Some(anchor) = self.selection_anchor.clone()
        {
            let from = visible_order.iter().position(|t| t == &anchor);
            let to = visible_order.iter().position(|t| t == trigger);
            if let (Some(a), Some(b)) = (from, to) {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                if !ctrl {
                    self.selected.clear();
                }
                for t in &visible_order[lo..=hi] {
                    self.selected.insert(t.clone());
                }
                // The anchor deliberately stays put, so dragging the shift-click around keeps
                // growing and shrinking the same range.
                return;
            }
        }

        if ctrl {
            self.toggle_selected(trigger);
            return;
        }

        // A plain click on an already-multi-selected row keeps the selection, so it can be dragged
        // as a group — clicking a single row still collapses down to just that one.
        let only_this = self.selected.len() == 1 && self.selected.contains(trigger);
        if only_this {
            self.selected.clear();
            self.selection_anchor = None;
        } else {
            self.selected.clear();
            self.selected.insert(trigger.to_string());
            self.selection_anchor = Some(trigger.to_string());
        }
    }

    /// Shows a folder in the list, from its top and with nothing ticked: a selection made under one
    /// filter cannot be seen under the next.
    pub fn show_folder(&mut self, folder: Option<String>) {
        self.folder = folder;
        self.drop_selection();
        self.picking = false;
        self.search.clear();
        self.view = View::List;
    }

    /// Looks for `text` in the folder being shown.
    pub fn search_for(&mut self, text: &str) {
        if self.search != text {
            self.search = text.to_owned();
            self.drop_selection();
        }
    }

    /// What was ticked goes out of sight, and choosing ends with it: it is said, since nobody asked.
    fn drop_selection(&mut self) {
        if !self.selected.is_empty() {
            self.stop_picking();
            self.set_info_banner(words::text(
                self,
                "Se quitó la selección al cambiar de carpeta o de búsqueda.",
                "The selection was cleared when the folder or search changed.",
                "Inalis ang pinili nang magbago ang folder o paghahanap.",
                "फ़ोल्डर या खोज बदलने पर चयन हटा दिया गया।",
            ));
        }
    }

    pub fn show_favorites(&mut self, only: bool) {
        self.favorites_only = only;
        self.clear_selection();
    }

    /// Every row gets its box. Deleting, moving or taking back what is ticked does not end it.
    pub fn start_picking(&mut self) {
        self.picking = true;
    }

    pub fn stop_picking(&mut self) {
        self.picking = false;
        self.clear_selection();
    }

    /// Picks an expansion up from the list, with everything ticked if it is.
    pub fn grab(&mut self, trigger: &str) {
        self.by_folders = false;
        self.dragging = Some(if self.selected.contains(trigger) {
            self.triggers_where(|state, trigger| state.selected.contains(trigger))
        } else {
            vec![trigger.to_owned()]
        });
    }

    /// Lets go of what is held on a folder, or on «Sin carpeta».
    pub fn drop_in(&mut self, folder: Option<String>) {
        if let Some(triggers) = self.dragging.take() {
            self.assign_folder_to_triggers(&triggers, folder);
        }
    }

    /// Lets go of it anywhere else: everything stays where it was.
    pub fn let_go(&mut self) {
        self.dragging = None;
    }

    /// Asks which folder `triggers` go to. [`AppState::assign_folder_to_triggers`] answers.
    pub fn start_moving(&mut self, triggers: Vec<String>) {
        self.moving = Some(triggers);
    }

    pub fn cancel_moving(&mut self) {
        self.moving = None;
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.selection_anchor = None;
    }

    /// What a box dragged across the list picked, so far. Choosing several starts when it is let go
    /// ([`AppState::start_picking`]): the rows do not move under it. The anchor goes: a Shift-click
    /// after it starts a fresh range, there being no one row the box was started from.
    pub fn set_selection(&mut self, selected: BTreeSet<String>) {
        self.selected = selected;
        self.selection_anchor = None;
    }

    /// «Seleccionar todas»: every expansion in `shown`, which is what the folder, the star and the
    /// search leave, and nothing else. What is hidden cannot be acted on from there.
    pub fn select_all(&mut self, list: &ListCache, shown: &[usize]) {
        let triggers = list.triggers(shown);
        self.selection_anchor = triggers.first().cloned();
        self.selected.extend(triggers);
    }

    /// The list's look: comfortable rows, compact rows, or, with `grid`, the grid of cards.
    pub fn set_list_view(&mut self, compact: bool, grid: bool) {
        if self.settings.compact_view == compact && self.settings.grid_view == grid {
            return;
        }
        self.settings.compact_view = compact;
        self.settings.grid_view = grid;
        if let Err(e) = self.settings_store.save(&self.settings) {
            let msg = fill(self.t().view_save_error, &[("err", &crate::i18n::explain_io(self.t(), &e))]);
            self.set_error_banner(msg);
        }
    }

    /// Deletes what is ticked, as [`AppState::delete`] does.
    pub fn delete_selected(&mut self) {
        // Only what is still in the file: the selection holds names no row answers to while a
        // rename is being followed.
        let triggers = self.triggers_where(|state, trigger| state.selected.contains(trigger));
        if triggers.is_empty() {
            return;
        }
        let before = self.snapshot();
        self.remove_by_triggers(&triggers);
        self.clear_selection();
        let message = crate::i18n::fill_count(self.t().selection_deleted, triggers.len(), &[]);
        if self.save_and_announce(message) {
            self.record(before, true);
        } else {
            self.put_back(before);
        }
    }

    /// Deletes a folder and every expansion in it, as [`AppState::delete`] does.
    pub fn delete_folder(&mut self, folder: &str) {
        let triggers = self.triggers_where(|state, trigger| state.settings.folder_of(trigger) == Some(folder));
        let before = self.snapshot();
        let message = crate::i18n::fill_count(self.t().folder_deleted, triggers.len(), &[("name", folder)]);
        // The name goes with the contents. Left behind, the folder would come back as an empty one
        // the moment the list was rebuilt.
        self.settings.forget_folder(folder);
        // An empty folder is only a name in the settings: the expansions are not written for it.
        let written = !triggers.is_empty();
        let done = if written {
            self.remove_by_triggers(&triggers);
            self.save_and_announce(message)
        } else {
            let done = self.persist_assignments();
            if done {
                self.touch_list();
                self.set_info_banner(message);
            }
            done
        };
        if !done {
            self.put_back(before);
            return;
        }
        self.clear_selection();
        self.view = View::List;
        self.record(before, written);
    }

    /// The triggers `keep` answers to, in the order of the file.
    fn triggers_where(&self, keep: impl Fn(&Self, &str) -> bool) -> Vec<String> {
        self.match_file.entries.iter().map(MatchEntry::trigger_label).filter(|trigger| keep(self, trigger)).collect()
    }

    /// Makes a folder that holds nothing yet. Returns whether the name was free.
    pub fn create_folder(&mut self, name: &str) -> bool {
        let before = self.snapshot();
        if !self.settings.create_folder(name) {
            let t = self.t();
            self.set_error_banner(fill(t.folder_name_taken, &[("name", name.trim())]));
            return false;
        }
        if !self.persist_assignments() {
            self.put_back(before);
            return false;
        }
        self.touch_list();
        self.record(before, false);
        true
    }

    /// The prefix question answered «Solo las nuevas»: the new prefix stays, and no trigger changes.
    pub fn decline_prefix_rename(&mut self) {
        self.prefix_rename = None;
    }

    /// The prefix question answered «Cancelar», or put away with Esc or a click beside it: the new
    /// prefix was only being looked at, so the one the expansions carry comes back, and nothing
    /// is renamed.
    pub fn cancel_prefix_change(&mut self) {
        self.prefix_rename = None;
        if let Some(before) = self.prefix_before.take() {
            self.settings.prefix = before;
            if let Err(e) = self.settings_store.save(&self.settings) {
                let msg = fill(self.t().prefix_save_error, &[("err", &crate::i18n::explain_io(self.t(), &e))]);
                self.set_error_banner(msg);
            }
        }
    }

    /// Deletes the expansion at `index` of the file. Nothing is asked: it goes, and the island offers
    /// to take it back, as Ctrl+Z does. By place and not by trigger, because a hand-edited file can
    /// hold two with the same one.
    ///
    /// Unlike [`AppState::delete_selected`] this leaves the selection alone: deleting one row is no
    /// reason to forget what was ticked in the list.
    pub fn delete(&mut self, index: usize) {
        let Some(trigger) = self.match_file.entries.get(index).map(MatchEntry::trigger_label) else {
            return;
        };
        let before = self.snapshot();
        self.match_file.entries.remove(index);
        self.match_file.prune_off();
        self.settings.remove_trigger(&trigger);
        self.selection_forget(&trigger);
        let _ = self.settings_store.save(&self.settings);
        self.touch_list();
        self.view = View::List;
        let t = self.t();
        if self.save_and_announce(t.expansion_deleted) {
            self.record(before, true);
        } else {
            self.put_back(before);
        }
    }

    /// Everything a change can touch, as it is now, for the [`History`] and for a change whose file
    /// cannot be written to be taken back.
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            entries: self.match_file.entries.clone(),
            off: self.match_file.off.clone(),
            folder_by_trigger: self.settings.folder_by_trigger.clone(),
            folders: self.settings.folders.clone(),
            favorites: self.settings.favorites.clone(),
            revision: self.list_revision,
            posted: POSTED.load(std::sync::atomic::Ordering::Relaxed),
        }
    }

    /// Puts back what a snapshot holds, in memory and in `settings.json` — everything but
    /// `expansions.yml`. A change whose file could not be written comes back through here: the red
    /// banner says why, and the list never hides a row that still expands.
    fn put_back(&mut self, snapshot: Snapshot) {
        let Snapshot { entries, off, folder_by_trigger, folders, favorites, .. } = snapshot;
        self.match_file.entries = entries;
        self.match_file.off = off;
        self.settings.folder_by_trigger = folder_by_trigger;
        self.settings.folders = folders;
        self.settings.favorites = favorites;
        let _ = self.settings_store.save(&self.settings);
        self.touch_list();
    }

    /// Gives a folder another name. The same one, or none, is no change.
    pub fn rename_folder(&mut self, old: &str, new: &str) {
        let new = new.trim().to_string();
        if new.is_empty() || new == old {
            return;
        }
        let t = self.t();
        if self.settings.all_folder_names().iter().any(|f| f == &new) {
            self.set_error_banner(fill(t.folder_name_taken, &[("name", &new)]));
            return;
        }
        let before = self.snapshot();
        for folder in self.settings.folder_by_trigger.values_mut() {
            if folder == old {
                *folder = new.clone();
            }
        }
        // And the declaration, when there is one — otherwise renaming an empty folder would leave
        // the old name behind and create a second, equally empty one beside it.
        if self.settings.folders.remove(old) {
            self.settings.folders.insert(new.clone());
        }
        if !self.persist_assignments() {
            self.put_back(before);
            return;
        }
        for folder in self.folder.iter_mut().chain(&mut self.recent_folders).filter(|folder| **folder == old) {
            folder.clone_from(&new);
        }
        self.touch_list();
        if matches!(self.view, View::FolderOptions(ref f) if f == old) {
            self.view = View::FolderOptions(new.clone());
        }
        self.set_info_banner(fill(t.folder_renamed, &[("name", &new)]));
        self.record(before, false);
    }

    /// Reconciles the folder map with the file, once, at startup.
    ///
    /// See [`Settings::drop_folders_not_in`] for what an orphan assignment costs. Every entry is
    /// checked, not just the ones the list shows: an advanced match is invisible here but is very
    /// much still in the file, and its folder is not stale just because this app declines to draw
    /// a row for it.
    ///
    /// Skipped when the file could not be read. A failed load leaves an empty model behind, and
    /// pruning against that would delete every folder the user has for the one reason that is
    /// certainly not their doing — the same reasoning that stops [`Self::save_and_announce`] from
    /// writing.
    pub(super) fn drop_orphan_folders(&mut self) {
        if self.load_error.is_some() {
            return;
        }
        let live: std::collections::HashSet<String> = self
            .match_file
            .entries
            .iter()
            .map(MatchEntry::trigger_label)
            .collect();
        // Written back only when something actually went, so an ordinary start still touches
        // nothing on disk.
        if self.settings.drop_folders_not_in(&live) > 0 {
            let _ = self.settings_store.save(&self.settings);
        }
    }

    /// Moves a group of expansions into `folder`, or clears their folder if `None`, wherever that was
    /// chosen: the dialog, the island, what an expansion was dropped on.
    pub fn assign_folder_to_triggers(&mut self, triggers: &[String], folder: Option<String>) {
        self.moving = None;
        // Where each of these lived a moment ago, so the message can offer to put them back — and,
        // first, so anything already where it is being sent can be dropped from the operation.
        //
        // Without this, dragging an expansion that belongs to no folder onto the empty strip that
        // means "no folder" still announced a move and offered to undo one. Nothing had changed.
        // A gesture that does nothing should say nothing.
        //
        // A trigger that no longer names anything is dropped here rather than filed. The folder map
        // is keyed by trigger, and a key with no expansion behind it is unreachable: the list groups
        // only rows that exist, so no folder header is ever drawn for it and there is nothing to
        // click to rename or delete it — while it goes on offering its folder in the edit form's
        // picker and goes on claiming that name against a real folder being renamed.
        let previous: Vec<(String, Option<String>)> = {
            let live: std::collections::HashSet<&str> = self
                .match_file
                .entries
                .iter()
                .map(MatchEntry::trigger_str)
                .collect();
            triggers
                .iter()
                .filter(|trigger| live.contains(trigger.as_str()))
                .map(|trigger| {
                    (
                        trigger.clone(),
                        self.settings.folder_of(trigger).map(str::to_string),
                    )
                })
                .filter(|(_, was)| was.as_deref() != folder.as_deref())
                .collect()
        };

        if previous.is_empty() {
            return;
        }
        let triggers: Vec<String> = previous.iter().map(|(t, _)| t.clone()).collect();
        let triggers = &triggers[..];

        let before = self.snapshot();
        for trigger in triggers {
            self.settings.set_folder(trigger, folder.clone());
        }
        if !self.persist_assignments() {
            self.put_back(before);
            return;
        }
        // By the name it was filed under, which has no spaces around it.
        if let Some(folder) = self.settings.folder_of(&triggers[0]).map(str::to_owned) {
            self.recent_folders.retain(|recent| *recent != folder);
            self.recent_folders.insert(0, folder);
        }
        self.touch_list();
        self.clear_selection();
        let t = self.t();
        let n = triggers.len();
        match &folder {
            Some(f) => self.set_info_banner(crate::i18n::fill_count(t.moved_to_folder, n, &[("name", f)])),
            None => self.set_info_banner(crate::i18n::fill_count(t.removed_from_folder, n, &[])),
        }
        self.record(before, false);
    }

    /// Switches expansions off, or back on.
    ///
    /// Off, an expansion stays in the list and in its folder, but moves to `expansions-off.yml`, which
    /// typing does not read, and leaves the launcher. On, it goes back to `expansions.yml` and to both.
    /// Those already where they are asked to be are dropped first, so the message counts only what
    /// actually changed — and a gesture that changes nothing says nothing.
    pub fn set_off(&mut self, triggers: &[String], off: bool) {
        let changing: Vec<String> = triggers
            .iter()
            .filter(|trigger| self.match_file.is_off(trigger) != off)
            .filter(|trigger| {
                self.match_file
                    .entries
                    .iter()
                    .any(|e| matches!(e, MatchEntry::Simple(m) if m.trigger == **trigger))
            })
            .cloned()
            .collect();
        if changing.is_empty() {
            return;
        }

        let before = self.snapshot();
        for trigger in &changing {
            if off {
                self.match_file.off.insert(trigger.clone());
            } else {
                self.match_file.off.remove(trigger);
            }
        }
        // Switched off, an expansion also goes to the end of the list in memory, because that is
        // where the next start will find it: read back, the file of switched-off expansions comes
        // after `expansions.yml`. Left where it was, the order on screen would change on a restart.
        if off {
            let (moving, staying): (Vec<MatchEntry>, Vec<MatchEntry>) = std::mem::take(&mut self.match_file.entries)
                .into_iter()
                .partition(|e| changing.iter().any(|t| t == e.trigger_str()));
            self.match_file.entries = staying;
            self.match_file.entries.extend(moving);
        }
        self.touch_list();

        let t = self.t();
        let template = if off { t.turned_off } else { t.turned_on };
        let message = crate::i18n::fill_count(template, changing.len(), &[]);
        if self.save_and_announce(message) {
            self.record(before, true);
        } else {
            // Not on disk, so not on screen either: the red banner says why.
            self.put_back(before);
        }
    }

    /// Writes one folder's expansions out to a file, with nothing to choose between first: the
    /// folder was already named by the screen this came from.
    pub fn export_folder(&mut self, folder: &str) {
        let export = crate::transfer::build_export(&self.match_file.entries, |trigger| {
            self.settings.folder_of(trigger).map(str::to_owned)
        }, |trigger| self.match_file.is_off(trigger), |trigger| self.settings.is_favorite(trigger));
        let export = crate::transfer::retain_folders(export, &[Some(folder.to_owned())]);
        if !export.expansions.is_empty() {
            self.ask(Ask::File(FileFor::Export { export, folder: Some(folder.to_owned()) }));
        }
    }

    pub fn apply_folder_prefix(&mut self, folder: &str, prefix: &str) {
        if let Some(error) = self.load_error.clone() { self.set_error_banner(error); return; }
        let changes = match crate::folders::plan(&self.match_file.entries, &self.settings, folder, prefix) {
            Ok(changes) => changes,
            Err(error) => { self.set_error_banner(words::prefix_error(self, &error)); return; }
        };
        if changes.is_empty() { self.set_info_banner(self.t().prefix_already_applied); return; }
        let before = self.snapshot();
        let mut candidate = self.match_file.clone();
        let mut settings = self.settings.clone();
        for change in &changes {
            if let MatchEntry::Simple(m) = &mut candidate.entries[change.index] { m.rename(&change.new); }
        }
        candidate.rename_triggers(changes.iter().map(|c| (c.old.as_str(), c.new.as_str())));
        crate::folders::apply_assignments(&mut settings, &changes);
        let warnings = match yaml_io::save(&self.match_file_path, &candidate, &self.backups_dir) {
            Ok(warnings) => warnings,
            Err(error) => { self.set_error_banner(error.friendly_message(self.t())); return; }
        };
        // If the folder map cannot be persisted, restore the original YAML before accepting the
        // operation. No changed trigger should be left detached from its folder after a restart.
        if let Err(error) = self.settings_store.save(&settings) {
            let t = self.t();
            let mut said = fill(t.settings_save_error, &[("err", &crate::i18n::explain_io(t, &error))]);
            if let Err(e) = yaml_io::save(&self.match_file_path, &self.match_file, &self.backups_dir) {
                self.match_file = candidate;
                self.settings = settings;
                self.touch_list();
                said = format!("{said}\n{}", e.friendly_message(t));
            }
            self.set_error_banner(said);
            return;
        }
        self.match_file = candidate;
        self.settings = settings;
        self.clear_selection();
        self.touch_list();
        let t = self.t();
        let message = crate::i18n::fill_count(t.prefix_applied, changes.len(), &[]);
        self.announce(message, warnings.message(t));
        self.record(before, true);
    }

    /// Writes the expansions the list shows out to a file the user picks.
    ///
    /// With two or more folders in play the picker comes first, so that sending one folder to a
    /// colleague does not mean handing over the whole collection. With one folder or none there is
    /// nothing to choose between, and the question is skipped rather than asked with a single
    /// possible answer.
    pub fn export_expansions(&mut self) {
        let export = crate::transfer::build_export(&self.match_file.entries, |trigger| {
            self.settings.folder_of(trigger).map(str::to_string)
        }, |trigger| self.match_file.is_off(trigger), |trigger| self.settings.is_favorite(trigger));

        let groups = crate::transfer::groups(&export);
        if groups.len() < 2 {
            self.ask(Ask::File(FileFor::Export { export, folder: None }));
            return;
        }
        self.pending_transfer = Some(PendingTransfer::new(
            TransferDirection::Export,
            export,
            groups,
        ));
    }

    /// Asks where to write the logs file: see [`crate::support`].
    pub fn save_logs(&mut self) {
        self.ask(Ask::File(FileFor::Logs));
    }

    /// Asks for a file to add the expansions of. Never replaces anything: see
    /// [`crate::transfer::merge`].
    pub fn import_expansions(&mut self) {
        self.ask(Ask::File(FileFor::Import));
    }

    /// The file that was asked for. Nothing calls this when the dialog was closed without one, which
    /// is not an error worth a message.
    pub fn picked(&mut self, file: FileFor, path: &Path) {
        match file {
            FileFor::Export { export, .. } => self.write_export(path, &export),
            FileFor::Logs => self.write_logs(path),
            FileFor::Import => self.read_import(path),
        }
    }

    fn write_export(&mut self, path: &Path, export: &crate::transfer::Export) {
        let t = self.t();
        let count = export.expansions.len();
        match crate::transfer::write(path, export) {
            Ok(()) => self.set_info_banner(fill(t.export_done, &[("n", &count.to_string())])),
            Err(crate::transfer::TransferError::Io(e)) => {
                self.set_error_banner(fill(t.export_error, &[("err", &crate::i18n::explain_io(t, &e))]))
            }
            Err(_) => self.set_error_banner(t.export_error),
        }
    }

    fn write_logs(&mut self, path: &Path) {
        let t = self.t();
        let report = crate::support::report(&self.match_file, self.paused, self.settings.excluded_apps.len());
        match std::fs::write(path, report) {
            Ok(()) => {
                let done = words::text(
                    self,
                    "Registros guardados. Envía el archivo a quien te ayuda.",
                    "Logs saved. Send the file to whoever is helping you.",
                    "Na-save ang mga log. Ipadala ang file sa tumutulong sa iyo.",
                    "लॉग सहेजे गए। फ़ाइल उसे भेजें जो आपकी मदद कर रहा है।",
                );
                self.set_info_banner(done);
            }
            Err(e) => self.set_error_banner(crate::i18n::explain_io(t, &e)),
        }
    }

    /// The file is read before anything is asked, because until it has been read there is no way
    /// to know which folders it holds — and those are what the picker offers.
    fn read_import(&mut self, path: &Path) {
        let t = self.t();
        let mut export = match crate::transfer::read(path) {
            Ok(export) => export,
            Err(crate::transfer::TransferError::Io(e)) => {
                self.set_error_banner(fill(t.import_error, &[("err", &crate::i18n::explain_io(t, &e))]));
                return;
            }
            Err(_) => {
                // "Not one of ours" and "valid but empty" land in the same place: either way there
                // is nothing to add, and the file is the thing to look at.
                self.set_error_banner(t.import_not_ours);
                return;
            }
        };

        let issues = crate::transfer::prepare_native(&self.match_file.entries, &mut export);
        // Counted against what is already here, so each folder offers what it will really add.
        let (groups, left_out) = crate::transfer::import_groups(&self.match_file.entries, &export);
        if groups.len() < 2 && issues.is_empty() {
            self.merge_import(export, 0);
            return;
        }
        let mut pending = PendingTransfer::new(TransferDirection::Import, export, groups);
        pending.left_out = left_out;
        pending.issues = issues;
        self.pending_transfer = Some(pending);
    }

    /// Adds an already-read import to what is there, and says what happened. `left_out` is the
    /// number of expansions the picker already knew would be skipped and so never offered.
    fn merge_import(&mut self, export: crate::transfer::Export, left_out: usize) {
        let t = self.t();
        let merged = crate::transfer::merge(&self.match_file.entries, export);
        let added = merged.added.len();
        let skipped = merged.skipped + left_out;

        if added == 0 {
            self.set_info_banner(fill(t.import_none_added, &[("k", &skipped.to_string())]));
            return;
        }

        // Also what a failed write goes back to: otherwise the list would show expansions that are
        // not in the file, and the next successful save would write them in unasked.
        let before = self.snapshot();
        self.match_file.entries.extend(merged.added);
        self.match_file.off.extend(merged.off);
        for (trigger, folder) in &merged.folders {
            self.settings.set_folder(trigger, folder.clone());
        }
        for trigger in &merged.favorites {
            self.settings.set_favorite(trigger, true);
        }
        if !self.persist_assignments() {
            self.put_back(before);
            return;
        }
        self.touch_list();

        let message = if skipped == 0 {
            fill(t.import_done, &[("n", &added.to_string())])
        } else {
            fill(
                t.import_done_skipped,
                &[("n", &added.to_string()), ("k", &skipped.to_string())],
            )
        };
        if self.save_and_announce(message) {
            self.record(before, true);
        } else {
            self.put_back(before);
        }
    }

    /// Closes a folder picker without exporting or importing anything.
    pub fn cancel_pending_transfer(&mut self) {
        self.pending_transfer = None;
    }

    pub fn close_library_review(&mut self) {
        self.review_open = false;
        if !self.settings.library_review_seen {
            self.settings.library_review_seen = true;
            if let Err(e) = self.settings_store.save(&self.settings) {
                self.set_error_banner(crate::i18n::explain_io(self.t(), &e));
            }
        }
    }

    /// Carries out the transfer the picker was standing in front of, with the chosen folders only.
    pub fn confirm_pending_transfer(&mut self) {
        let Some(pending) = self.pending_transfer.take() else {
            return;
        };

        let keep: Vec<Option<String>> = pending
            .groups
            .into_iter()
            .filter(|group| group.selected)
            .map(|group| group.folder)
            .collect();
        if keep.is_empty() {
            // The picker will not let its own button be pressed in this state; this is the second
            // line of defence. An export of nothing would still write a file, and an import of
            // nothing would announce "added: 0" as though something had gone wrong.
            return;
        }

        let export = crate::transfer::retain_folders(pending.export, &keep);
        match pending.direction {
            TransferDirection::Export => {
                let folder = match keep.as_slice() {
                    [Some(name)] => Some(name.clone()),
                    _ => None,
                };
                self.ask(Ask::File(FileFor::Export { export, folder }));
            }
            TransferDirection::Import => self.merge_import(export, pending.left_out),
        }
    }

    /// Keeps a change just made in the [`History`], `before` being everything as it was, and lets
    /// the message it posted take it back. Only a plain message: a save that came with a warning
    /// is in red, and the warning is the thing to read. Nor one said inside Ajustes, which went to
    /// its own note and left whatever was in the banner there. A change that said nothing — a star,
    /// a new empty folder — is kept all the same, for Ctrl+Z.
    fn record(&mut self, before: Snapshot, file: bool) {
        // What the island said about it, said again when it is undone.
        let said = self
            .note_slot(self.settings_open)
            .as_ref()
            .filter(|b| b.seq >= before.posted)
            .map(|b| b.message.clone())
            .unwrap_or_default();
        let posted = before.posted;
        if before.revision != self.history.revision {
            // Something changed the list since the last step without leaving one: the old steps
            // would take that away too.
            self.history = History::default();
        }
        self.history.done.push(Step { state: before, file, said });
        if self.history.done.len() > HISTORY_DEPTH {
            self.history.done.remove(0);
        }
        self.history.undone.clear();
        self.history.revision = self.list_revision;
        let revision = self.list_revision;
        if self.settings_open {
            return;
        }
        if let Some(banner) = self.banner.as_mut().filter(|b| b.kind == BannerKind::Info && b.seq >= posted) {
            banner.undo = Some(revision);
        }
    }

    /// Whether the banner's undo was offered on a list that has since changed.
    fn undo_is_stale(&self) -> bool {
        self.banner
            .as_ref()
            .and_then(|b| b.undo)
            .is_some_and(|revision| revision != self.list_revision)
    }

    /// Whether Ctrl+Z has something to take back.
    pub fn can_undo(&self) -> bool {
        self.history.revision == self.list_revision && !self.history.done.is_empty()
    }

    /// Whether Ctrl+Y has something to do again.
    pub fn can_redo(&self) -> bool {
        self.history.revision == self.list_revision && !self.history.undone.is_empty()
    }

    /// Takes back the last change. `quiet` when the island's own «Deshacer» asked: the list going
    /// back, and the island to «+», is the answer. From the keyboard or the menu the change may be
    /// nowhere in sight, so the island says what was taken back.
    ///
    /// Going across closes whatever is open, so while an expansion is written it is not done.
    pub fn undo(&mut self, quiet: bool) {
        if !matches!(self.view, View::Edit(_))
            && self.can_undo()
            && let Some(step) = self.history.done.pop()
        {
            self.step_across(step, true, quiet);
        }
    }

    /// Does again the last change taken back.
    pub fn redo(&mut self) {
        if !matches!(self.view, View::Edit(_))
            && self.can_redo()
            && let Some(step) = self.history.undone.pop()
        {
            self.step_across(step, false, false);
        }
    }

    /// Puts back the state on the other side of `step`, and keeps where it came from as the step
    /// that leads back: undone, it waits to be done again, and done again, to be undone.
    fn step_across(&mut self, step: Step, undoing: bool, quiet: bool) {
        let Step { state, file, said } = step;
        let here = self.snapshot();
        self.banner = None;
        self.put_back(state);
        self.clear_selection();
        // Whatever was open was about an expansion that may no longer be there.
        self.view = View::List;
        let t = self.t();
        if file {
            match yaml_io::save(&self.match_file_path, &self.match_file, &self.backups_dir) {
                Ok(warnings) => {
                    if let Some(warning) = warnings.message(t) {
                        self.set_error_banner(warning);
                    }
                }
                Err(e) => {
                    // Not on disk, so not on screen: back to where it was. The history goes with it,
                    // its steps no longer lining up with what the file holds.
                    self.put_back(here);
                    self.history = History::default();
                    self.set_error_banner(e.friendly_message(t));
                    return;
                }
            }
        }
        // A change that said nothing is undone saying nothing: it was in sight, a star or a folder.
        if !quiet && !said.is_empty() && self.banner.is_none() {
            let template = if undoing { t.undone_what } else { t.redone_what };
            self.set_info_banner(fill(template, &[("what", words::without_stop(&said))]));
        }
        let back = Step { state: here, file, said };
        if undoing {
            self.history.undone.push(back);
        } else {
            self.history.done.push(back);
        }
        self.history.revision = self.list_revision;
    }

    fn note_slot(&mut self, settings: bool) -> &mut Option<Banner> {
        if settings {
            &mut self.settings_note
        } else {
            &mut self.banner
        }
    }

    /// What the island is saying: the window's message, or the one said inside Ajustes.
    pub fn note(&self, settings: bool) -> Option<Note<'_>> {
        let banner = if settings { self.settings_note.as_ref()? } else { self.banner.as_ref()? };
        if !settings && self.undo_is_stale() {
            return None;
        }
        let share = |life: Duration| Some(banner.left(Instant::now())?.as_secs_f32() / life.as_secs_f32());
        let left = banner.lifetime().and_then(share);
        Some(Note {
            message: words::without_stop(&banner.message),
            kind: banner.kind,
            undo: banner.undo.is_some(),
            left,
            key: banner.seq,
        })
    }

    /// Whether the message of the window is said in the bar at its top: on any screen but the list,
    /// where the island says it, and never one that can be taken back, which is always the island's.
    pub fn note_in_bar(&self) -> bool {
        !matches!(self.view, View::List) && self.banner.as_ref().is_some_and(|banner| banner.undo.is_none())
    }

    /// Stops the time of the message being said while the pointer is on it.
    pub fn hold_note(&mut self, settings: bool, over: bool) {
        if let Some(banner) = self.note_slot(settings) {
            banner.hold(over, Instant::now());
        }
    }

    /// Lets go of what the island is saying: its cross was pressed.
    pub fn close_note(&mut self, settings: bool) {
        *self.note_slot(settings) = None;
    }

    /// Lets go of the messages whose time is over, and of an undo that no longer applies. Returns
    /// whether any went, and how long until the next does.
    pub fn expire_notes(&mut self) -> (bool, Option<Duration>) {
        let stale = self.undo_is_stale();
        let now = Instant::now();
        let mut gone = false;
        let mut next: Option<Duration> = None;
        for (slot, stale) in [(&mut self.banner, stale), (&mut self.settings_note, false)] {
            let left = slot.as_ref().and_then(|note| note.left(now));
            if stale || left.is_some_and(|left| left.is_zero()) {
                *slot = None;
                gone = true;
            } else if slot.as_ref().is_some_and(|note| note.held.is_none()) {
                next = left.into_iter().chain(next).min();
            }
        }
        (gone, next)
    }

    /// Whether another expansion already has this trigger, compared the way the typing watch
    /// matches: two spellings of the same accented letter are the same trigger.
    pub fn trigger_taken(&self, trigger: &str, except: Option<usize>) -> bool {
        self.match_file.entries.iter().enumerate().any(|(i, entry)| {
            Some(i) != except && khipu_typing::same_trigger(entry.trigger_str(), trigger)
        })
    }

    /// Writes the folders and stars, and says why when it cannot: nothing about an expansion is
    /// taken as done if they could not follow it. Each caller restores its snapshot on failure.
    fn persist_assignments(&mut self) -> bool {
        if let Err(error) = self.settings_store.save(&self.settings) {
            let t = self.t();
            self.set_error_banner(fill(t.settings_save_error, &[("err", &crate::i18n::explain_io(t, &error))]));
            return false;
        }
        true
    }

    pub fn save_edit(&mut self, edit: &EditState) {
        let t = self.t();
        let new_match = edit.build_match();
        if new_match.trigger.trim().is_empty() {
            self.set_error_banner(t.trigger_empty);
            return;
        }

        // Advanced matches count too. They are not shown in the list, so a trigger that collides
        // with one would look free, save without complaint, and then never fire.
        if self.trigger_taken(&new_match.trigger, edit.editing_index) {
            self.set_error_banner(fill(t.trigger_duplicate, &[("name", &new_match.trigger)]));
            return;
        }

        let previous_trigger = edit.editing_index.and_then(|i| match &self.match_file.entries[i] {
            MatchEntry::Simple(m) => Some(m.trigger.clone()),
            MatchEntry::Advanced(_) => None,
        });

        // What to put back if the file cannot be written. Until `expansions.yml` has it, the edit exists
        // only in the form — so the form stays, and the list must not show a row that disk lacks.
        let before = self.snapshot();

        match edit.editing_index {
            Some(index) => self.match_file.entries[index] = MatchEntry::Simple(new_match.clone()),
            None => self.match_file.entries.push(MatchEntry::Simple(new_match.clone())),
        }

        if let Some(previous_trigger) = &previous_trigger {
            self.match_file.rename_trigger(previous_trigger, &new_match.trigger);
            self.settings.rename_trigger(previous_trigger, &new_match.trigger);
            self.selection_rename(previous_trigger, &new_match.trigger);
        }
        self.settings.set_folder(&new_match.trigger, edit.resolved_folder());
        self.settings.set_favorite(&new_match.trigger, edit.favorite);
        self.touch_list();

        if self.persist_assignments() && self.save_and_announce(t.expansion_saved) {
            self.view = View::List;
            self.saved = Some(new_match.trigger);
            self.record(before, true);
        } else {
            // The red banner `save_and_announce` raised says why; the draft is still on screen,
            // untouched, to try again or cancel.
            self.put_back(before);
            if let Some(previous_trigger) = &previous_trigger {
                self.selection_rename(&new_match.trigger, previous_trigger);
            }
        }
    }

    /// Gives one expansion a new trigger, the way the editor would, without opening it: its
    /// folder, star, off mark and place in a selection go with it, and the island offers it back.
    /// Returns whether it was written; a refusal raises its own banner.
    pub fn rename_expansion(&mut self, old: &str, new: &str) -> bool {
        let t = self.t();
        let new = new.trim();
        if new.is_empty() {
            self.set_error_banner(t.trigger_empty);
            return false;
        }
        if new == old {
            return true;
        }
        let Some(index) = self
            .match_file
            .entries
            .iter()
            .position(|e| matches!(e, MatchEntry::Simple(m) if m.trigger == old))
        else {
            return false;
        };
        if self.trigger_taken(new, Some(index)) {
            self.set_error_banner(fill(t.trigger_duplicate, &[("name", new)]));
            return false;
        }

        let before = self.snapshot();

        if let MatchEntry::Simple(m) = &mut self.match_file.entries[index] {
            m.rename(new);
        }
        self.match_file.rename_trigger(old, new);
        self.settings.rename_trigger(old, new);
        self.selection_rename(old, new);
        self.touch_list();

        if self.persist_assignments() && self.save_and_announce(t.trigger_changed) {
            self.record(before, true);
            true
        } else {
            self.put_back(before);
            self.selection_rename(new, old);
            false
        }
    }

    /// Writes `expansions.yml` and says so. The typing watch picks the change up right after
    /// ([`Self::publish_typing`]). Returns whether the file was written.
    fn save_and_announce(&mut self, success_message: impl Into<String>) -> bool {
        // The model never came from disk. Writing it back would put an empty file where one we
        // could not read used to be, and every expansion in it would be gone. Say so instead, in
        // the same words the dialog at startup used.
        if let Some(message) = self.load_error.clone() {
            self.set_error_banner(message);
            return false;
        }
        let t = self.t();
        match yaml_io::save(&self.match_file_path, &self.match_file, &self.backups_dir) {
            Ok(warnings) => {
                self.announce(success_message.into(), warnings.message(t));
                true
            }
            Err(e) => {
                self.set_error_banner(e.friendly_message(t));
                false
            }
        }
    }

    /// Says what a write did, with any warning under it in the red banner.
    fn announce(&mut self, message: String, warning: Option<String>) {
        match &warning {
            None => self.set_info_banner(message),
            Some(warning) => self.set_error_banner(format!("{message}\n\n{warning}")),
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
            MatchEntry::Simple(crate::yaml::model::SimpleMatch { replace: format!("text of {trigger}"), trigger, vars: vec![], label: None })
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
    fn everything_is_what_the_filter_shows_and_a_range_follows_its_order() {
        let mut state = sample("select", &[";a", ";b", ";c", ";d"]);
        let list = state.list();
        state.select_all(&list, &[1, 2]);
        assert_eq!(state.selected.iter().collect::<Vec<_>>(), [";b", ";c"]);
        assert_eq!(state.selection_anchor.as_deref(), Some(";b"));
        // Drawn in another order, the range is what lies between the two rows as they are seen.
        let seen = [";d", ";b", ";a", ";c"].map(str::to_owned);
        state.click_select(";a", false, true, &seen);
        assert_eq!(state.selected.iter().collect::<Vec<_>>(), [";a", ";b"]);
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
    fn a_message_goes_by_itself_but_not_from_under_the_pointer() {
        let mut state = sample("notes", &[]);
        state.set_info_banner("Listo");
        let (gone, next) = state.expire_notes();
        assert!(!gone && next.is_some_and(|left| left > Duration::from_secs(4)));
        // Looked at for longer than it had: it has all that time still.
        let posted = Instant::now() - Duration::from_secs(3);
        let Some(banner) = state.banner.as_mut() else { panic!("It was posted") };
        (banner.posted, banner.held) = (posted, Some(posted));
        assert_eq!(state.expire_notes(), (false, None), "no clock runs under the pointer");
        state.hold_note(false, false);
        assert!(matches!(state.expire_notes(), (false, Some(left)) if left > Duration::from_secs(4)));
        let Some(banner) = state.banner.as_mut() else { panic!("It is still there") };
        banner.posted -= Duration::from_secs(10);
        assert_eq!(state.expire_notes(), (true, None));
        assert!(state.banner.is_none());
        state.set_error_banner("No");
        assert_eq!(state.expire_notes(), (false, None), "an error waits to be closed");
    }

    #[test]
    fn a_file_is_asked_for_and_never_waited_for() {
        let mut state = sample("asks", &[";a", ";b"]);
        state.export_expansions();
        state.toggle_pause();
        let mut asks = state.take_asks().into_iter();
        let (Some(Ask::File(file)), Some(Ask::TogglePause), None) = (asks.next(), asks.next(), asks.next()) else {
            panic!("Both, in order")
        };
        assert!(state.take_asks().is_empty());
        let path = state.backups_dir.with_file_name("sent.yml");
        state.picked(file, &path);
        assert!(crate::transfer::read(&path).is_ok_and(|sent| sent.expansions.len() == 2));
        // The same file back: nothing in it is new.
        state.picked(FileFor::Import, &path);
        assert!(state.match_file.entries.len() == 2 && state.banner.is_some());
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
    fn what_is_ticked_goes_with_the_folder_and_the_search_and_says_so() {
        let mut state = sample("picking", &[";a", ";b"]);
        let seen = [";a", ";b"].map(str::to_owned);
        state.click_select(";a", true, false, &seen);
        assert!(state.picking && state.selected.contains(";a"));
        // Once choosing, a plain click ticks too.
        state.click_select(";b", false, false, &seen);
        assert_eq!(state.selected.len(), 2);
        state.show_favorites(true);
        assert!(state.picking && state.selected.is_empty() && state.banner.is_none());
        state.search_for("text");
        assert!(state.picking && state.banner.is_none(), "nothing was lost");
        state.toggle_selected(";a");
        state.search_for("tex");
        assert!(!state.picking && state.selected.is_empty() && state.banner.is_some());
        state.start_picking();
        state.show_folder(None);
        assert!(!state.picking);
    }

    #[test]
    fn what_is_dropped_on_a_folder_goes_there_and_the_folder_is_the_first_offered() {
        let mut state = sample("carry", &[";a", ";b", ";c"]);
        let folder = |state: &AppState, trigger| state.settings.folder_of(trigger).map(str::to_owned);
        state.toggle_selected(";a");
        state.toggle_selected(";c");
        state.grab(";b");
        assert_eq!(state.dragging.as_deref(), Some(&[";b".to_owned()][..]), "it is not one of the ticked");
        state.let_go();
        state.grab(";c");
        state.drop_in(Some("Casa".into()));
        assert_eq!([";a", ";b", ";c"].map(|t| folder(&state, t)), [Some("Casa".into()), None, Some("Casa".into())]);
        state.start_moving(vec![";b".into()]);
        assert!(state.covered());
        state.assign_folder_to_triggers(&[";b".into()], Some("Banco".into()));
        assert!(!state.covered());
        assert_eq!(state.recent_folders, ["Banco", "Casa"]);
        state.folder = Some("Banco".into());
        state.undo(true);
        assert_eq!(state.folder, None, "a folder taken back is not one to be left in");
    }

    #[test]
    fn a_folder_renamed_is_still_the_one_being_shown() {
        let mut state = sample("renamed", &[";a"]);
        state.assign_folder_to_triggers(&[";a".into()], Some("Casa".into()));
        state.show_folder(Some("Casa".into()));
        state.rename_folder("Casa", "Hogar");
        assert_eq!((state.folder.as_deref(), &state.recent_folders[..]), (Some("Hogar"), &["Hogar".to_owned()][..]));
    }

    #[test]
    fn the_list_shows_what_the_folder_and_the_star_leave() {
        let row = |trigger: &str, favorite| ListRow { trigger: trigger.into(), favorite, ..Default::default() };
        let list = ListCache {
            rows: vec![row(":a", true), row(":b", false), row(":c", true)],
            all: vec![0, 1, 2],
            grouped: vec![("Casa".into(), vec![1, 2])],
            ungrouped: vec![0],
            ..Default::default()
        };
        let shown = |folder, favorites| list.triggers(&list.shown(folder, favorites));
        assert_eq!(shown(None, false), [":a", ":b", ":c"]);
        assert_eq!(shown(None, true), [":a", ":c"]);
        assert_eq!(shown(Some(""), false), [":a"]);
        assert_eq!(shown(Some("Casa"), true), [":c"]);
        assert!(shown(Some("Borrada"), false).is_empty());
    }
}
