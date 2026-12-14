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

//! Every user-visible string in the application, in each supported language.
//!
//! Translations live in one `Strings` struct per language rather than a runtime lookup table on
//! purpose: adding a new string is a compile error until *every* language provides it, so a
//! half-translated release is impossible. Lookups are plain field accesses on a `&'static` struct,
//! so translation costs nothing at runtime.
//!
//! Strings that embed a value use named placeholders (`{n}`, `{name}`, ...) filled by [`fill`],
//! never positional ones, so a translator is free to reorder them to suit their grammar.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Lang {
    #[default]
    En,
    Es,
    Fil,
    Hi,
}

impl Lang {
    pub const ALL: [Lang; 4] = [Lang::En, Lang::Es, Lang::Fil, Lang::Hi];

    /// The language Windows itself is shown in, when it is one of these; English otherwise.
    ///
    /// Only for a first run, where there is no choice of the user's to read yet: the welcome is
    /// the one screen that cannot ask which language to speak before speaking.
    #[cfg(windows)]
    pub fn of_windows() -> Lang {
        // SAFETY: takes nothing, returns a LANGID by value.
        let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        Self::from_langid(id)
    }

    /// The primary language is the low ten bits of a LANGID; the region above it does not matter.
    #[cfg(any(windows, test))]
    fn from_langid(id: u16) -> Lang {
        match id & 0x3ff {
            0x0a => Lang::Es,
            0x64 => Lang::Fil,
            0x39 => Lang::Hi,
            _ => Lang::En,
        }
    }

    /// The language's own name for itself — what a speaker of it expects to see in a picker.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::Fil => "Filipino",
            Lang::Hi => "हिन्दी",
        }
    }

    /// A plain-Latin name for the language, used wherever its own script cannot be drawn yet.
    pub fn latin_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::Fil => "Filipino",
            Lang::Hi => "Hindi",
        }
    }

    /// A representative character of the language's own script, for checking whether the currently
    /// loaded fonts can actually draw its name.
    pub fn script_sample(self) -> char {
        match self {
            Lang::Hi => 'ह',
            _ => 'A',
        }
    }

    pub fn strings(self) -> &'static Strings {
        match self {
            Lang::En => &EN,
            Lang::Es => &ES,
            Lang::Fil => &FIL,
            Lang::Hi => &HI,
        }
    }
}

/// [`fill`] for a sentence about a number of things, with `{n}` set to `n`.
///
/// "{n} expansión(es) movida(s)" is how a template avoids choosing, and it reads like a form to
/// fill in. So a counted string carries its forms instead, split by `|`: `one|many`, or
/// `none|one|many` when zero deserves its own sentence ("the folder was empty" rather than "and
/// its 0 expansions"). A template without `|` is used for every count. Two forms are enough for
/// the four languages here: Filipino repeats the same text where it does not inflect, and Hindi's
/// singular is one, as in English and Spanish.
pub fn fill_count(template: &str, n: usize, args: &[(&str, &str)]) -> String {
    let forms: Vec<&str> = template.split('|').collect();
    let form = match (forms.len(), n) {
        (3, 0) => forms[0],
        (3, 1) => forms[1],
        (3, _) => forms[2],
        (2, 1) => forms[0],
        (2, _) => forms[1],
        _ => template,
    };
    let count = n.to_string();
    let mut all = Vec::with_capacity(args.len() + 1);
    all.push(("n", count.as_str()));
    all.extend_from_slice(args);
    fill(form, &all)
}

/// Substitutes `{name}` placeholders in a translated string.
///
/// One left-to-right pass over the template, which is what makes it safe. The earlier version ran
/// `str::replace` once per argument, each pass over the result of the last — so a value substituted
/// early was itself searched for later keys. Every value here that the user typed is exposed to
/// that: a folder named `{n}` came out of "Deleted the folder \"{name}\" and its {n} expansions" as
/// the count, and a trigger containing `{more}` did the same to the prefix confirmation. Nothing
/// substituted in this version is ever looked at again.
///
/// A key with no argument for it is left on screen as `{key}` rather than quietly dropped. The two
/// are the same size of mistake — a translator loses a placeholder, or renames one — but only one
/// of them can be seen and reported. Silently vanishing is how an OS error message disappears from
/// a failure banner in one language and nobody finds out. `placeholders_agree_across_languages`
/// below is meant to catch it first; this is what happens if it ever does not.
pub fn fill(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        // `{` is one byte, so this stays on a character boundary in any UTF-8 string.
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let key = &after[..close];
                match args.iter().find(|(k, _)| *k == key) {
                    Some((_, value)) => out.push_str(value),
                    None => {
                        out.push('{');
                        out.push_str(key);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            // An opening brace with nothing closing it is just a brace.
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Why a file could not be read or written, and what to do about it, for someone who has never
/// seen an error code.
///
/// Windows' own text for these is a cause with no way out — «Acceso denegado. (os error 5)» —
/// and the number on the end means nothing to whoever reads it. The handful of causes an ordinary
/// machine actually produces each get a sentence that says what happened and what to try; anything
/// else keeps Windows' words, without the number, followed by the one advice that is always true.
pub fn explain_io(t: &Strings, e: &std::io::Error) -> String {
    use std::io::ErrorKind;
    let plain = match e.raw_os_error() {
        Some(5) => t.io_denied,                         // ERROR_ACCESS_DENIED
        Some(32 | 33) => t.io_in_use,                   // ERROR_SHARING_VIOLATION, LOCK_VIOLATION
        Some(2 | 3) => t.io_not_found,                  // ERROR_FILE_NOT_FOUND, PATH_NOT_FOUND
        Some(39 | 112) => t.io_disk_full,               // ERROR_HANDLE_DISK_FULL, DISK_FULL
        Some(19) => t.io_write_protected,               // ERROR_WRITE_PROTECT
        Some(53 | 59 | 64 | 67 | 1231) => t.io_network, // the share or the network went away
        _ => match e.kind() {
            ErrorKind::PermissionDenied => t.io_denied,
            ErrorKind::NotFound => t.io_not_found,
            _ => return fill(t.io_other, &[("detail", &without_code(&e.to_string()))]),
        },
    };
    plain.to_string()
}

/// An OS message without the «(os error 5)» Rust appends to it, nor its closing full stop, so it
/// can sit inside a sentence of ours.
pub fn without_code(text: &str) -> String {
    let text = text.find(" (os error ").map_or(text, |at| &text[..at]);
    text.trim().trim_end_matches(['.', '。', '।']).trim().to_string()
}

pub struct Strings {
    // --- main window ---------------------------------------------------------------------
    pub settings_button: &'static str,
    pub tips_button_tip: &'static str,
    pub tip_search_body: &'static str,
    pub onboarding_version: &'static str,
    pub onboarding_welcome_tip: &'static str,
    pub onboarding_what_title: &'static str,
    pub onboarding_what_body: &'static str,
    pub onboarding_what_tip: &'static str,
    pub onboarding_try_title: &'static str,
    pub onboarding_try_body: &'static str,
    pub onboarding_try_placeholder: &'static str,
    pub onboarding_try_ok: &'static str,
    pub onboarding_try_tip: &'static str,
    /// Shown under the trial field when it holds something that is not on its way to the trigger.
    pub onboarding_try_hint: &'static str,
    /// The trial step's tip when the launcher shortcut is ours; `{keys}` is that shortcut.
    pub onboarding_try_launcher_tip: &'static str,
    /// The last step: what closing the window does, and where Khipu is found again.
    pub onboarding_close_title: &'static str,
    /// The last step's tip, by whether starting with Windows took; `{settings}` is where to change it.
    pub onboarding_autostart_note: &'static str,
    pub onboarding_autostart_off_note: &'static str,
    pub onboarding_where_body: &'static str,
    /// How to quit for real, under the step's text; `{quit}` is the tray menu's own word for it.
    pub onboarding_quit_body: &'static str,
    pub onboarding_next: &'static str,
    pub onboarding_start: &'static str,
    pub search_window_hint: &'static str,
    pub search_window_empty: &'static str,
    pub tip_where_title: &'static str,
    pub tip_where_body: &'static str,
    pub tip_pin_title: &'static str,
    pub tip_pin_body: &'static str,
    pub tip_undo_title: &'static str,
    pub tip_undo_body: &'static str,
    pub tip_pause_title: &'static str,
    pub tip_pause_body: &'static str,
    pub new_expansion: &'static str,
    pub search_label: &'static str,
    pub empty_title: &'static str,
    pub empty_hint: &'static str,
    pub no_matches: &'static str,
    /// The view button and its three layouts.
    pub view_label: &'static str,
    pub view_comfortable: &'static str,
    pub view_compact: &'static str,
    pub view_grid: &'static str,
    pub prefix_field_hint: &'static str,
    pub word_field_hint: &'static str,
    pub made_by: &'static str,
    pub delete: &'static str,
    pub delete_tip: &'static str,
    pub cancel: &'static str,
    pub delete_selected: &'static str,

    // --- confirmation modal --------------------------------------------------------------
    pub see_more: &'static str,

    // --- edit form -----------------------------------------------------------------------
    pub edit_title_new: &'static str,
    pub edit_title_existing: &'static str,
    pub preset_date_only: &'static str,
    pub preset_datetime_utc: &'static str,
    pub preset_month_day_year: &'static str,
    pub preset_day_month_year: &'static str,
    pub month_language_label: &'static str,
    pub month_language_hint: &'static str,
    pub preset_custom: &'static str,
    pub blocks_hint: &'static str,
    pub blocks_empty: &'static str,
    pub blocks_fields: &'static str,
    pub blocks_separators: &'static str,
    pub blocks_remove_tip: &'static str,
    pub blocks_advanced: &'static str,
    pub block_year: &'static str,
    pub block_month_name: &'static str,
    pub block_month_number: &'static str,
    pub block_day: &'static str,
    pub block_hour: &'static str,
    pub block_hour_utc: &'static str,
    pub blocks_utc_note: &'static str,
    pub block_minute: &'static str,
    pub block_space: &'static str,
    pub format_label: &'static str,
    pub no_folder: &'static str,
    pub new_folder: &'static str,
    pub save: &'static str,

    // --- settings ------------------------------------------------------------------------
    pub back: &'static str,
    pub settings_title: &'static str,
    pub appearance_section: &'static str,
    pub theme_system: &'static str,
    pub theme_light: &'static str,
    pub theme_dark: &'static str,
    /// The dark theme on pure black, for OLED screens. Named for anyone, not for who knows what
    /// OLED is; short enough to need no short form.
    pub theme_ultra_dark: &'static str,
    /// The hidden theme. The same words in every language: it is a name, not a description.
    pub theme_khipu: &'static str,
    /// Light and dark without the word «theme», for when the hidden theme makes the row too long
    /// for the full names.
    pub theme_hint: &'static str,
    pub language_section: &'static str,
    pub language_hint: &'static str,
    pub transfer_section: &'static str,
    pub export_button: &'static str,
    pub import_button: &'static str,
    pub transfer_file_kind: &'static str,
    pub export_filename_stem: &'static str,
    pub export_done: &'static str,
    pub export_error: &'static str,
    pub import_done: &'static str,
    pub import_done_skipped: &'static str,
    pub import_none_added: &'static str,
    pub import_blocked: &'static str,
    pub import_partial: &'static str,
    pub import_duplicate: &'static str,
    pub import_bad_trigger: &'static str,
    pub upgrade_review: &'static str,
    pub upgrade_details: &'static str,
    pub upgrade_failed: &'static str,
    pub import_edge_space: &'static str,
    pub import_command: &'static str,
    pub import_format: &'static str,
    pub import_not_ours: &'static str,
    pub import_error: &'static str,
    /// The folder picker that stands in front of an export or an import. Only shown when there is
    /// more than one folder to choose between, so none of these appear in the commonest case.
    pub transfer_pick_export_title: &'static str,
    pub transfer_pick_import_title: &'static str,
    pub transfer_pick_all: &'static str,
    pub transfer_pick_none: &'static str,
    pub transfer_pick_export_total: &'static str,
    pub transfer_pick_import_total: &'static str,
    pub transfer_pick_export_go: &'static str,
    pub transfer_pick_import_go: &'static str,
    pub prefix_section: &'static str,
    pub prefix_hint: &'static str,

    // --- banners and dialogs -------------------------------------------------------------
    pub banner_close_tip: &'static str,
    pub undo: &'static str,
    /// What the island says once its undo is done, before it turns back into «+».
    pub undone: &'static str,
    /// What it says when Ctrl+Z or the ⋯ menu took a change back, or did it again: what the
    /// island said about the change, after it.
    pub undone_what: &'static str,
    pub redone_what: &'static str,
    pub redo: &'static str,
    pub autostart_error: &'static str,
    pub autostart_vetoed: &'static str,
    pub prefix_save_error: &'static str,
    pub view_save_error: &'static str,
    pub language_save_error: &'static str,
    pub theme_save_error: &'static str,
    pub launcher_shortcut_section: &'static str,
    pub launcher_shortcut_prompt: &'static str,
    pub launcher_shortcut_reset_tip: &'static str,
    pub launcher_shortcut_taken: &'static str,
    pub launcher_shortcut_save_error: &'static str,
    pub prefix_already_applied: &'static str,
    pub prefix_collision: &'static str,
    pub prefix_confirm_title: &'static str,
    pub prefix_confirm_body: &'static str,
    pub prefix_applied: &'static str,
    pub expansion_deleted: &'static str,
    pub trigger_empty: &'static str,
    pub trigger_duplicate: &'static str,
    pub trigger_shadow: &'static str,
    pub expansion_saved: &'static str,
    pub trigger_changed: &'static str,
    pub folder_deleted: &'static str,
    pub selection_deleted: &'static str,
    pub folder_name_taken: &'static str,
    pub folder_renamed: &'static str,
    pub moved_to_folder: &'static str,
    pub removed_from_folder: &'static str,
    pub turned_off: &'static str,
    pub turned_on: &'static str,

    // --- match previews ------------------------------------------------------------------
    pub preview_advanced_vars: &'static str,
    pub preview_advanced: &'static str,

    // --- file / process errors -----------------------------------------------------------
    pub err_read_file: &'static str,
    pub err_parse_yaml: &'static str,
    pub err_self_check: &'static str,
    pub err_write_file: &'static str,
    /// The save went through but the copy that would have let it be undone did not.
    pub save_backup_failed: &'static str,
    /// The save went through but Windows would not confirm the bytes reached the disk.
    pub save_flush_failed: &'static str,
    pub err_validation_empty: &'static str,
    pub err_validation_duplicate: &'static str,
    pub err_espansod_missing: &'static str,
    pub err_espansod_timeout: &'static str,
    pub err_espanso_start: &'static str,
    pub err_espanso_no_response: &'static str,
    pub err_restart_unconfirmed: &'static str,
    pub err_espanso_action: &'static str,
    pub err_espanso_comm: &'static str,
    pub io_denied: &'static str,
    pub io_in_use: &'static str,
    pub io_not_found: &'static str,
    pub io_disk_full: &'static str,
    pub io_write_protected: &'static str,
    pub io_network: &'static str,
    pub io_other: &'static str,
    pub verb_pause_timed: &'static str,
    pub verb_pause: &'static str,
    pub verb_resume: &'static str,
    pub verb_auto_resume: &'static str,

    // --- tray ----------------------------------------------------------------------------
    pub tray_pause: &'static str,
    pub tray_resume: &'static str,
    pub tray_pause_10: &'static str,
    pub tray_quit: &'static str,
    pub tray_tooltip: &'static str,
    /// The tooltip while «Novedades» waits after an update, with the dot on the icon.
    pub tray_tooltip_news: &'static str,

    // --- startup dialogs -----------------------------------------------------------------
    pub already_running: &'static str,
    /// Shown when the single-instance lock could not be taken at all, so this copy
    /// started without knowing whether another one is already running.
    pub instance_guard_warning: &'static str,
    /// The settings file would not parse. Its contents were moved to `{name}`, which is the only
    /// place the folder assignments still exist.
    pub settings_damaged: &'static str,
    /// The same, but the damaged file could not even be moved out of the way.
    pub settings_damaged_lost: &'static str,
    /// The settings file could not be read at all. Nothing was touched.
    pub settings_unreadable: &'static str,
    pub panic_title: &'static str,
    pub panic_body: &'static str,
    pub tray_error: &'static str,
    pub native_tray_error: &'static str,
    pub startup_espanso_warning: &'static str,
    /// Shown when espanso's own `default.yml` could not be read or written, which is the one
    /// failure that lets espanso's tray icon and its Windows toasts come back unannounced.
    pub config_patch_warning: &'static str,
    pub hindi_font_missing: &'static str,
}

pub static EN: Strings = Strings {
    settings_button: "Settings",
    tips_button_tip: "Tips",
    tip_search_body: "Press {keys} in any program and a search box appears. Type part of a trigger, its name or its text, pick one with the arrows and Enter — or a click — and it is written where your cursor was. Esc closes it.",
    onboarding_version: "Version {version}",
    onboarding_welcome_tip: "Free forever and private: no account, no internet, and everything stays on this computer.",
    onboarding_what_title: "What is an expansion?",
    onboarding_what_body: "You type a short trigger and it turns into the full text you saved — in any program: email, chat, a document, the browser.",
    onboarding_what_tip: "Khipu is extremely light: open or in the tray, your computer won't even notice it.",
    onboarding_try_title: "Try it yourself",
    onboarding_try_body: "Type {trigger} in the box below — the whole thing, without spaces.",
    onboarding_try_placeholder: "Try it here",
    onboarding_try_ok: "That is all there is to it. It behaves the same way in every other program.",
    onboarding_try_tip: "You can pause expansions at any time, from the app or by right-clicking the tray icon.",
    onboarding_try_hint: "Nothing changed? Clear the box and type {trigger} in one go: correcting half way through can make Khipu lose track.",
    onboarding_try_launcher_tip: "Forgot a trigger, or it did not work? Press {keys} in any program and find it by its text.",
    onboarding_close_title: "When you close Khipu",
    onboarding_autostart_note: "Khipu starts with Windows. To turn it off, go to Windows Settings › Apps › Startup.",
    onboarding_autostart_off_note: "To start Khipu with Windows, turn it on in Windows Settings › Apps › Startup.",
    onboarding_where_body: "It keeps working in the system tray, next to the clock. Windows hides it behind the small arrow with the hidden icons: drag it onto the taskbar to keep it in sight.",
    onboarding_quit_body: "To close it completely, right-click its icon and choose “{quit}”.",
    onboarding_next: "Next",
    onboarding_start: "Get started",
    search_window_hint: "Search your expansions",
    search_window_empty: "Nothing matches that.",
    tip_where_title: "Where did the window go?",
    tip_where_body: "It lives in the system tray, next to the clock. One click brings it back. Closing it with the X does not shut it down — it puts it away, so it never sits in front of the work you were doing.",
    tip_pin_title: "Keep the icon where you can see it",
    tip_pin_body: "Windows hides new tray icons behind the small arrow. Open it and drag the Khipu icon down onto the taskbar — it stays there from then on.",
    tip_undo_title: "An expansion fired when you did not want it to",
    tip_undo_body: "Press Backspace, once, right after it happens. The expansion is undone and your text is left as you typed it.",
    tip_pause_title: "Pause it when it is in the way",
    tip_pause_body: "Right-click the tray icon: pause for ten minutes, or pause until you say otherwise. Useful when you are typing something your triggers would interfere with — a password field, a piece of code.",
    new_expansion: "New expansion",
    search_label: "Search expansions",
    empty_title: "You don't have any text expansions yet.",
    empty_hint: "Use the round + button below to create your first one.",
    no_matches: "No expansion matches your search.",
    view_label: "View",
    view_comfortable: "Comfortable",
    view_compact: "Compact",
    view_grid: "Grid",
    prefix_field_hint: "prefix",
    word_field_hint: "word",
    made_by: "Created by Alex Palacios",
    delete: "Delete",
    delete_tip: "Delete",
    cancel: "Cancel",
    delete_selected: "Delete selected",

    see_more: "Show {n} more",

    edit_title_new: "New expansion",
    edit_title_existing: "Edit expansion",
    preset_date_only: "Date only (ISO 8601)",
    preset_datetime_utc: "Date and time in UTC (ISO 8601)",
    preset_month_day_year: "Month, day and year",
    preset_day_month_year: "Day, month and year",
    month_language_label: "Month language",
    month_language_hint: "This wins over your Windows language and over the app's: the month is written this way on any computer.",
    preset_custom: "Custom",
    blocks_hint: "Drag the blocks below to build your format, or click one to add it at the end.",
    blocks_empty: "Drop blocks here",
    blocks_fields: "Pieces of the date",
    blocks_separators: "Separators (reusable)",
    blocks_remove_tip: "Remove",
    blocks_advanced: "This format uses codes the blocks cannot show. Edit it as text below.",
    block_year: "Year",
    block_month_name: "Month (name)",
    block_month_number: "Month (number)",
    block_day: "Day",
    block_hour: "Hour (local)",
    block_hour_utc: "Hour (UTC)",
    blocks_utc_note: "The whole date will be in UTC, not only the hour — that is how a timestamp stays coherent.",
    block_minute: "Minutes",
    block_space: "space",
    format_label: "Format (strftime code):",
    no_folder: "No folder",
    new_folder: "New folder",
    save: "Save",

    back: "Back",
    settings_title: "Settings",
    appearance_section: "Appearance",
    theme_system: "System",
    theme_light: "Light theme",
    theme_dark: "Dark theme",
    theme_ultra_dark: "Ultra dark",
    theme_khipu: "I got chiiills",
    theme_hint: "Each click moves to the next theme: system, light, dark and ultra dark. \"System\" follows your Windows light/dark setting.",
    language_section: "Language",
    language_hint: "Changes the language of this window only, not your expansions.",
    transfer_section: "Export and import",
    export_button: "Export my expansions",
    import_button: "Import expansions",
    transfer_file_kind: "Khipu export",
    export_filename_stem: "Khipu expansions",
    export_done: "Exported: {n}.",
    export_error: "The file could not be written. {err}",
    import_done: "Added: {n}.",
    import_done_skipped: "Added: {n}. Skipped: {k} — that trigger was already in use.",
    import_none_added: "Nothing was added: every trigger in that file is already in use.",
    import_blocked: "Nothing was imported. The original file is unchanged.",
    import_partial: "Not included",
    import_duplicate: "Trigger already in use",
    import_bad_trigger: "Missing or invalid trigger",
    upgrade_review: "Expansions to review",
    upgrade_details: "These entries are preserved, but their triggers may not work. You can review them again in Settings.",
    upgrade_failed: "Khipu couldn’t open your library safely. Your original files were left in place. Check access and available space, then reopen Khipu.\n\n{err}",
    import_edge_space: "The trigger starts or ends with a space",
    import_command: "External command",
    import_format: "Unsupported text, date or question format",
    import_not_ours: "That file does not look like a Khipu export.",
    import_error: "The file could not be read. {err}",
    transfer_pick_export_title: "Which folders do you want to export?",
    transfer_pick_import_title: "Which folders do you want to import?",
    transfer_pick_all: "All",
    transfer_pick_none: "None",
    transfer_pick_export_total: "{n} expansion will be exported.|{n} expansions will be exported.",
    transfer_pick_import_total: "{n} expansion will be added.|{n} expansions will be added.",
    transfer_pick_export_go: "Export",
    transfer_pick_import_go: "Import",
    prefix_section: "Prefix",
    prefix_hint: "The prefix is what you type before each trigger, for example \":\" in \":hello\". When you change it, Khipu offers to change it on the expansions you already have too.",

    banner_close_tip: "Close",
    undo: "Undo",
    undone: "Undone",
    undone_what: "Undone: {what}",
    redone_what: "Redone: {what}",
    redo: "Redo",
    autostart_error: "Could not change the Windows start-up setting. {err}",
    autostart_vetoed: "Windows has this app's start-up turned off. Turn it on in Settings › Apps › Startup.",
    prefix_save_error: "Could not save the prefix setting. {err}",
    view_save_error: "Could not save the view setting. {err}",
    language_save_error: "Could not save the language setting. {err}",
    theme_save_error: "Could not save the theme setting. {err}",
    launcher_shortcut_section: "Search shortcut",
    launcher_shortcut_prompt: "Press the shortcut",
    launcher_shortcut_reset_tip: "Back to {keys}",
    launcher_shortcut_taken: "Another program already uses {keys}.",
    launcher_shortcut_save_error: "Could not save the shortcut setting. {err}",
    prefix_already_applied: "All your expansions already use this prefix.",
    prefix_collision: "The change was not applied: at least two expansions would end up with the same trigger ({list}). Please review them before changing the prefix.",
    prefix_confirm_title: "Change your expansions too?",
    prefix_confirm_body: "{n} trigger would move to the new prefix.|{n} triggers would move to the new prefix.",
    prefix_applied: "Updated the prefix of {n} expansion.|Updated the prefix of {n} expansions.",
    expansion_deleted: "Expansion deleted.",
    trigger_empty: "The trigger cannot be empty.",
    trigger_duplicate: "Another expansion already uses the trigger \"{name}\".",
    trigger_shadow: "\"{short}\" fires the moment you type it, so \"{long}\" would never work.",
    expansion_saved: "Expansion saved.",
    trigger_changed: "Trigger changed.",
    folder_deleted: "Deleted the folder \"{name}\", which was empty.|Deleted the folder \"{name}\" and its expansion.|Deleted the folder \"{name}\" and its {n} expansions.",
    selection_deleted: "Deleted {n} expansion.|Deleted {n} expansions.",
    folder_name_taken: "A folder named \"{name}\" already exists.",
    folder_renamed: "Folder renamed to \"{name}\".",
    moved_to_folder: "{n} expansion moved to \"{name}\".|{n} expansions moved to \"{name}\".",
    removed_from_folder: "{n} expansion taken out of its folder.|{n} expansions taken out of their folder.",
    turned_off: "{n} expansion turned off.|{n} expansions turned off.",
    turned_on: "{n} expansion turned back on.|{n} expansions turned back on.",

    preview_advanced_vars: "Advanced (uses special variables) — edit it in the .yml file",
    preview_advanced: "Advanced — edit it in the .yml file",

    err_read_file: "Could not read the expansions file. {err}",
    err_parse_yaml: "The expansions file (base.yml) has a YAML formatting error and could not be read:\n{err}\n\nYour expansions will not work until it is fixed. You can open it with a text editor to correct it by hand.",
    err_self_check: "Khipu made a mistake while preparing the file, so it saved nothing: your expansions are exactly as they were. Try the change again; if it fails again, please tell us. Technical detail: {err}",
    err_write_file: "Could not save the expansions file. {err}",
    save_backup_failed: "No backup copy of the previous file could be made first. {err}\n\nThe change is saved. What is missing is the copy in the backups folder that would let you go back.",
    save_flush_failed: "Windows would not confirm that the file reached the disk. {err}\n\nThe change is saved and already works. On a USB stick or a network drive this is common; if the machine loses power in the next few seconds, the change could be lost.",
    err_validation_empty: "The trigger cannot be empty.",
    err_validation_duplicate: "There is already an expansion using exactly the trigger \"{name}\".",
    err_espansod_missing: "A part of Khipu is missing: the program that types your expansions is not where it should be. Reinstall Khipu to put it back.",
    err_espansod_timeout: "The expansions took more than {n} seconds to answer. Try again in a moment; if it keeps happening, restart the computer.",
    err_espanso_start: "Could not turn the expansions on: Windows would not start the program that types them. An antivirus may be blocking it. Restart the computer; if it keeps happening, reinstall Khipu.",
    err_espanso_no_response: "The expansions did not answer after being turned on. Pause and resume them from the Khipu icon next to the clock; if that does not help, restart the computer.",
    err_restart_unconfirmed: "The change was saved, but Khipu could not confirm that expansions reloaded. You may need to pause and resume them.",
    err_espanso_action: "Khipu could not {verb}.\n\n{detail}",
    err_espanso_comm: "Khipu could not {verb}: the expansions are not answering. Wait a moment and try again; if it keeps happening, close Khipu from its icon and open it again.",
    io_denied: "Windows blocked it: another program may have the file open. Close it and try again.",
    io_in_use: "Another program, often OneDrive or an antivirus, is using the file. Wait a few seconds and try again.",
    io_not_found: "The file is no longer where it was. Check that it still exists and try again.",
    io_disk_full: "The disk is full. Free up some space and try again.",
    io_write_protected: "The drive does not accept changes. Remove its lock, or use another drive.",
    io_network: "The network drive could not be reached. Check your connection and try again.",
    io_other: "Windows said: «{detail}». Try again; if it keeps happening, restart the computer.",
    verb_pause_timed: "pause temporarily",
    verb_pause: "pause",
    verb_resume: "resume",
    verb_auto_resume: "resume automatically",

    tray_pause: "Pause",
    tray_resume: "Resume",
    tray_pause_10: "Pause for 10 minutes",
    tray_quit: "Quit",
    tray_tooltip: "Khipu — click to open, right-click to pause",
    tray_tooltip_news: "Khipu — updated, with news: click to see what's new",

    already_running: "Khipu is already running. Look for it in the system tray, next to the clock (it may be hidden behind the arrow for hidden icons).",
    instance_guard_warning: "Khipu could not check whether another copy of it is already open. This happens when one was opened as administrator.\n\nKhipu has opened anyway. If you see two Khipu icons next to the clock, close one of them.",
    settings_damaged: "Your settings file could not be read as settings, so Khipu has started with the defaults — which means your folders are not there. The old file was kept as {name}; nothing has been deleted.",
    settings_damaged_lost: "Your settings file could not be read as settings, so Khipu has started with the defaults — which means your folders are not there. The old file could not be moved out of the way either, so the next change you save will replace it.",
    settings_unreadable: "Your settings file could not be opened. {err}\n\nKhipu has started with the defaults, so your folders are not showing. The file itself has not been touched — close whatever may be holding it and open the app again.",
    panic_title: "Khipu hit an unexpected error",
    panic_body: "Khipu had to close because of an unexpected internal error.\n\nYour saved expansions are not affected.\n\nTechnical detail ({location}):\n{message}",
    tray_error: "Khipu could not put its icon next to the clock ({err}).\n\nYour expansions still work, and espanso's own icon is back so you can pause or quit them from there. Restarting the computer usually fixes it; if it does not, reinstall Khipu.",
    native_tray_error: "Khipu couldn’t show its icon next to the clock ({err}). Expansions are off. Try opening Khipu again.",
    startup_espanso_warning: "Could not confirm that expansions are on. {err}\n\nKhipu will stay open so you can review the configuration, but expansions may not work yet.",
    config_patch_warning: "Could not adjust espanso's own settings. {err}\n\nNothing else is affected: espanso may simply go on showing its own icon and notices next to Khipu's.",
    hindi_font_missing: "Hindi was selected, but no font supporting Devanagari was found on this computer, so the text may not display correctly. Choose another language if you see empty boxes.",
};

pub static ES: Strings = Strings {
    settings_button: "Ajustes",
    tips_button_tip: "Consejos",
    tip_search_body: "Presiona {keys} en cualquier programa y aparece un buscador. Escribe parte del activador, de su nombre o de su texto, elige con las flechas y Entrar —o con un clic— y se escribe donde estaba tu cursor. Esc lo cierra.",
    onboarding_version: "Versión {version}",
    onboarding_welcome_tip: "Gratis para siempre y privada: sin cuentas, sin internet, y todo se queda en tu equipo.",
    onboarding_what_title: "¿Qué es una expansión?",
    onboarding_what_body: "Escribes un activador corto y se convierte en el texto completo que guardaste, en cualquier programa: correo, chat, un documento, el navegador.",
    onboarding_what_tip: "Khipu es extremadamente ligera: abierta o en la bandeja, tu equipo ni la nota.",
    onboarding_try_title: "Pruébalo tú",
    onboarding_try_body: "Escribe {trigger} en la caja de abajo — completo y sin espacios.",
    onboarding_try_placeholder: "Pruébalo aquí",
    onboarding_try_ok: "Eso es todo. Se comporta igual en cualquier otro programa.",
    onboarding_try_tip: "Puedes pausar las expansiones en cualquier momento, desde la app o con clic derecho en el icono de la bandeja.",
    onboarding_try_hint: "¿No cambió? Borra todo y escribe {trigger} de corrido: si corriges a medias, a veces Khipu pierde la pista.",
    onboarding_try_launcher_tip: "¿Olvidaste un activador, o no funcionó? Pulsa {keys} en cualquier programa y búscalo por su texto.",
    onboarding_close_title: "Al cerrar Khipu",
    onboarding_autostart_note: "Khipu se inicia con Windows. Para apagarlo, ve a Configuración de Windows › Aplicaciones › Inicio.",
    onboarding_autostart_off_note: "Para que Khipu se inicie con Windows, actívalo en Configuración de Windows › Aplicaciones › Inicio.",
    onboarding_where_body: "Sigue funcionando en la bandeja del sistema, junto al reloj. Windows lo guarda tras la flechita de los iconos ocultos: arrástralo a la barra de tareas para tenerlo siempre a la vista.",
    onboarding_quit_body: "Para cerrarlo del todo, haz clic derecho en su icono y elige «{quit}».",
    onboarding_next: "Siguiente",
    onboarding_start: "Empezar",
    search_window_hint: "Busca entre tus expansiones",
    search_window_empty: "Nada coincide.",
    tip_where_title: "¿Dónde quedó la ventana?",
    tip_where_body: "Vive en la bandeja del sistema, junto al reloj. Un clic y vuelve. Cerrarla con la X no la apaga: la guarda, para que nunca se te atraviese mientras trabajas.",
    tip_pin_title: "Deja el icono siempre a la vista",
    tip_pin_body: "Windows esconde los iconos nuevos detrás de la flechita. Ábrela y arrastra el de Khipu hacia la barra de tareas: de ahí ya no se mueve.",
    tip_undo_title: "Se activó una expansión sin querer",
    tip_undo_body: "Presiona Retroceso una vez, justo después. La expansión se deshace y tu texto queda tal como lo escribiste.",
    tip_pause_title: "Pausa cuando estorbe",
    tip_pause_body: "Clic derecho en el icono de la bandeja: pausa diez minutos, o pausa hasta que tú digas. Sirve cuando escribes algo donde tus activadores estorbarían — una contraseña, un pedazo de código.",
    new_expansion: "Nueva expansión",
    search_label: "Buscar expansiones",
    empty_title: "Aún no tienes ninguna expansión de texto.",
    empty_hint: "Usa el botón redondo + de abajo para crear la primera.",
    no_matches: "Ninguna expansión coincide con tu búsqueda.",
    view_label: "Vista",
    view_comfortable: "Cómoda",
    view_compact: "Compacta",
    view_grid: "Cuadrícula",
    prefix_field_hint: "prefijo",
    word_field_hint: "palabra",
    made_by: "Creado por Alex Palacios",
    delete: "Eliminar",
    delete_tip: "Eliminar",
    cancel: "Cancelar",
    delete_selected: "Eliminar seleccionadas",

    see_more: "Ver {n} más",

    edit_title_new: "Nueva expansión",
    edit_title_existing: "Editar expansión",
    preset_date_only: "Solo la fecha (ISO 8601)",
    preset_datetime_utc: "Fecha y hora en UTC (ISO 8601)",
    preset_month_day_year: "Mes, día y año",
    preset_day_month_year: "Día, mes y año",
    month_language_label: "Idioma del mes",
    month_language_hint: "Manda sobre el idioma de Windows y sobre el de la aplicación: el mes se escribirá así en cualquier computadora.",
    preset_custom: "Personalizado",
    blocks_hint: "Arrastra los bloques de abajo para armar tu formato, o haz clic en uno para añadirlo al final.",
    blocks_empty: "Suelta aquí los bloques",
    blocks_fields: "Piezas de la fecha",
    blocks_separators: "Separadores (se pueden repetir)",
    blocks_remove_tip: "Quitar",
    blocks_advanced: "Este formato usa códigos que los bloques no pueden mostrar. Edítalo como texto abajo.",
    block_year: "Año",
    block_month_name: "Mes (nombre)",
    block_month_number: "Mes (número)",
    block_day: "Día",
    block_hour: "Hora (local)",
    block_hour_utc: "Hora (UTC)",
    blocks_utc_note: "Toda la fecha irá en UTC, no solo la hora — así la marca de tiempo es coherente.",
    block_minute: "Minutos",
    block_space: "espacio",
    format_label: "Formato (código strftime):",
    no_folder: "Sin carpeta",
    new_folder: "Nueva carpeta",
    save: "Guardar",

    back: "Volver",
    settings_title: "Ajustes",
    appearance_section: "Apariencia",
    theme_system: "Sistema",
    theme_light: "Tema claro",
    theme_dark: "Tema oscuro",
    theme_ultra_dark: "Ultra oscuro",
    theme_khipu: "I got chiiills",
    theme_hint: "Cada clic pasa al tema siguiente: sistema, claro, oscuro y ultra oscuro. \"Sistema\" sigue la configuración de claro/oscuro de Windows.",
    language_section: "Idioma",
    language_hint: "Cambia el idioma de esta ventana solamente, no el de tus expansiones.",
    transfer_section: "Exportar e importar",
    export_button: "Exportar mis expansiones",
    import_button: "Importar expansiones",
    transfer_file_kind: "Exportación de Khipu",
    export_filename_stem: "Expansiones de Khipu",
    export_done: "Exportadas: {n}.",
    export_error: "No se pudo escribir el archivo. {err}",
    import_done: "Añadidas: {n}.",
    import_done_skipped: "Añadidas: {n}. Omitidas: {k} — ese activador ya estaba en uso.",
    import_none_added: "No se añadió nada: todos los activadores de ese archivo ya están en uso.",
    import_blocked: "No se importó nada. El archivo original sigue intacto.",
    import_partial: "Quedan fuera",
    import_duplicate: "Activador en uso",
    import_bad_trigger: "Activador vacío o no válido",
    upgrade_review: "Expansiones por revisar",
    upgrade_details: "Estas entradas se conservan, pero sus activadores podrían no funcionar. Puedes volver a revisarlas en Ajustes.",
    upgrade_failed: "Khipu no pudo abrir tu biblioteca de forma segura. Los archivos originales siguen en su lugar. Revisa el acceso y el espacio disponible y vuelve a abrir Khipu.\n\n{err}",
    import_edge_space: "El activador empieza o termina con un espacio",
    import_command: "Comando externo",
    import_format: "Formato de texto, fecha o pregunta no compatible",
    import_not_ours: "Ese archivo no parece una exportación de Khipu.",
    import_error: "No se pudo leer el archivo. {err}",
    transfer_pick_export_title: "¿Qué carpetas quieres exportar?",
    transfer_pick_import_title: "¿Qué carpetas quieres importar?",
    transfer_pick_all: "Todas",
    transfer_pick_none: "Ninguna",
    transfer_pick_export_total: "Se exportará {n} expansión.|Se exportarán {n} expansiones.",
    transfer_pick_import_total: "Se añadirá {n} expansión.|Se añadirán {n} expansiones.",
    transfer_pick_export_go: "Exportar",
    transfer_pick_import_go: "Importar",
    prefix_section: "Prefijo",
    prefix_hint: "El prefijo es el texto que escribes antes de cada activador, por ejemplo \":\" en \":hola\". Al cambiarlo, Khipu te ofrece cambiarlo también en las expansiones que ya tienes.",

    banner_close_tip: "Cerrar",
    undo: "Deshacer",
    undone: "Deshecho",
    undone_what: "Deshecho: {what}",
    redone_what: "Rehecho: {what}",
    redo: "Rehacer",
    autostart_error: "No se pudo cambiar el inicio automático con Windows. {err}",
    autostart_vetoed: "Windows tiene apagado el inicio de esta app. Enciéndelo en Configuración › Aplicaciones › Inicio.",
    prefix_save_error: "No se pudo guardar el ajuste de prefijo. {err}",
    view_save_error: "No se pudo guardar el ajuste de vista. {err}",
    language_save_error: "No se pudo guardar el ajuste de idioma. {err}",
    theme_save_error: "No se pudo guardar el ajuste de tema. {err}",
    launcher_shortcut_section: "Atajo del buscador",
    launcher_shortcut_prompt: "Presiona el atajo",
    launcher_shortcut_reset_tip: "Volver a {keys}",
    launcher_shortcut_taken: "Otro programa ya usa {keys}.",
    launcher_shortcut_save_error: "No se pudo guardar el ajuste del atajo. {err}",
    prefix_already_applied: "Todas tus expansiones ya usan este prefijo.",
    prefix_collision: "No se aplicó el cambio: al menos dos expansiones terminarían con el mismo activador ({list}). Revísalas manualmente antes de cambiar el prefijo.",
    prefix_confirm_title: "¿Cambiar también tus expansiones?",
    prefix_confirm_body: "{n} activador pasaría al prefijo nuevo.|{n} activadores pasarían al prefijo nuevo.",
    prefix_applied: "Se actualizó el prefijo de {n} expansión.|Se actualizó el prefijo de {n} expansiones.",
    expansion_deleted: "Expansión eliminada.",
    trigger_empty: "El activador no puede estar vacío.",
    trigger_duplicate: "Ya existe otra expansión con el activador \"{name}\".",
    trigger_shadow: "\"{short}\" se activa apenas lo escribes, así que \"{long}\" nunca funcionaría.",
    expansion_saved: "Expansión guardada.",
    trigger_changed: "Activador cambiado.",
    folder_deleted: "Se eliminó la carpeta \"{name}\", que estaba vacía.|Se eliminó la carpeta \"{name}\" y su expansión.|Se eliminó la carpeta \"{name}\" y sus {n} expansiones.",
    selection_deleted: "Se eliminó {n} expansión.|Se eliminaron {n} expansiones.",
    folder_name_taken: "Ya existe una carpeta llamada \"{name}\".",
    folder_renamed: "Carpeta renombrada a \"{name}\".",
    moved_to_folder: "{n} expansión movida a \"{name}\".|{n} expansiones movidas a \"{name}\".",
    removed_from_folder: "{n} expansión quitada de su carpeta.|{n} expansiones quitadas de su carpeta.",
    turned_off: "{n} expansión apagada.|{n} expansiones apagadas.",
    turned_on: "{n} expansión encendida de nuevo.|{n} expansiones encendidas de nuevo.",

    preview_advanced_vars: "Avanzado (usa variables especiales) — edítalo en el archivo .yml",
    preview_advanced: "Avanzado — edítalo en el archivo .yml",

    err_read_file: "No se pudo leer el archivo de expansiones. {err}",
    err_parse_yaml: "El archivo de expansiones (base.yml) tiene un error de formato YAML y no se pudo leer:\n{err}\n\nLas expansiones no funcionarán hasta que se corrija. Puedes abrirlo con un editor de texto para corregirlo a mano.",
    err_self_check: "Khipu se equivocó al preparar el archivo, así que no guardó nada: tus expansiones están exactamente como estaban. Vuelve a intentar el cambio; si falla otra vez, avísanos. Detalle técnico: {err}",
    err_write_file: "No se pudo guardar el archivo de expansiones. {err}",
    save_backup_failed: "No se pudo hacer antes una copia de seguridad del archivo anterior. {err}\n\nEl cambio sí quedó guardado. Lo que falta es la copia en la carpeta de copias de seguridad que te permitiría volver atrás.",
    save_flush_failed: "Windows no confirmó que el archivo llegara al disco. {err}\n\nEl cambio está guardado y ya funciona. En una memoria USB o una unidad de red esto es habitual; si el equipo se apaga en los próximos segundos, el cambio podría perderse.",
    err_validation_empty: "El activador (trigger) no puede estar vacío.",
    err_validation_duplicate: "Ya existe una expansión que usa exactamente el activador \"{name}\".",
    err_espansod_missing: "Falta una parte de Khipu: el programa que escribe tus expansiones no está donde debería. Vuelve a instalar Khipu para recuperarlo.",
    err_espansod_timeout: "Las expansiones tardaron más de {n} segundos en responder. Vuelve a intentarlo en un momento; si sigue pasando, reinicia el equipo.",
    err_espanso_start: "No se pudieron activar las expansiones: Windows no dejó arrancar el programa que las escribe. Puede que un antivirus lo esté bloqueando. Reinicia el equipo; si sigue pasando, vuelve a instalar Khipu.",
    err_espanso_no_response: "Las expansiones no respondieron después de activarlas. Pausa y reanúdalas desde el ícono de Khipu junto al reloj; si no basta, reinicia el equipo.",
    err_restart_unconfirmed: "Se guardó el cambio, pero Khipu no pudo confirmar que las expansiones se hayan recargado. Es posible que necesites pausarlas y volver a activarlas.",
    err_espanso_action: "Khipu no pudo {verb}.\n\n{detail}",
    err_espanso_comm: "Khipu no pudo {verb}: las expansiones no responden. Espera un momento y vuelve a intentarlo; si sigue pasando, cierra Khipu desde su ícono y ábrelo de nuevo.",
    io_denied: "Windows no lo permitió: puede que otro programa tenga el archivo abierto. Ciérralo y vuelve a intentarlo.",
    io_in_use: "Otro programa, a menudo OneDrive o un antivirus, está usando el archivo. Espera unos segundos y vuelve a intentarlo.",
    io_not_found: "El archivo ya no está donde estaba. Comprueba que siga existiendo y vuelve a intentarlo.",
    io_disk_full: "El disco está lleno. Libera algo de espacio y vuelve a intentarlo.",
    io_write_protected: "La unidad no acepta cambios. Quita su bloqueo o usa otra unidad.",
    io_network: "No se pudo llegar a la unidad de red. Revisa tu conexión y vuelve a intentarlo.",
    io_other: "Windows dijo: «{detail}». Vuelve a intentarlo; si sigue pasando, reinicia el equipo.",
    verb_pause_timed: "pausar temporalmente",
    verb_pause: "pausar",
    verb_resume: "activar",
    verb_auto_resume: "reactivar automáticamente",

    tray_pause: "Pausar",
    tray_resume: "Activar",
    tray_pause_10: "Pausar 10 minutos",
    tray_quit: "Salir",
    tray_tooltip: "Khipu — clic para abrir, clic derecho para pausar",
    tray_tooltip_news: "Khipu — se actualizó y trae novedades: clic para verlas",

    already_running: "Khipu ya se está ejecutando. Búscalo en la bandeja del sistema, junto al reloj (puede estar oculto en la flecha de íconos ocultos).",
    instance_guard_warning: "Khipu no pudo comprobar si ya hay otra copia suya abierta. Pasa cuando una se abrió como administrador.\n\nKhipu se abrió de todas formas. Si ves dos íconos de Khipu junto al reloj, cierra uno.",
    settings_damaged: "El archivo de ajustes no se pudo leer como tal, así que Khipu arrancó con los valores por defecto: tus carpetas no están. El archivo anterior se guardó como {name}; no se ha borrado nada.",
    settings_damaged_lost: "El archivo de ajustes no se pudo leer como tal, así que Khipu arrancó con los valores por defecto: tus carpetas no están. Tampoco se pudo apartar el archivo anterior, así que el próximo cambio que guardes lo reemplazará.",
    settings_unreadable: "No se pudo abrir el archivo de ajustes. {err}\n\nKhipu arrancó con los valores por defecto, así que tus carpetas no aparecen. El archivo no se ha tocado: cierra lo que pueda estar reteniéndolo y vuelve a abrir la aplicación.",
    panic_title: "Khipu encontró un error inesperado",
    panic_body: "Khipu tuvo que cerrarse por un error interno inesperado.\n\nTus expansiones guardadas no se ven afectadas.\n\nDetalle técnico ({location}):\n{message}",
    tray_error: "Khipu no pudo poner su ícono junto al reloj ({err}).\n\nTus expansiones siguen funcionando, y espanso recuperó su propio ícono para que puedas pausarlas o cerrarlas desde ahí. Reiniciar el equipo suele resolverlo; si no, vuelve a instalar Khipu.",
    native_tray_error: "Khipu no pudo mostrar su ícono junto al reloj ({err}). Las expansiones están desactivadas. Vuelve a abrir Khipu.",
    startup_espanso_warning: "No se pudo confirmar que las expansiones estén activas. {err}\n\nKhipu seguirá abierto para que puedas revisar la configuración, pero es posible que las expansiones todavía no funcionen.",
    config_patch_warning: "No se pudo ajustar la configuración propia de espanso. {err}\n\nNada más se ve afectado: espanso solo podría seguir mostrando su propio ícono y avisos junto a los de Khipu.",
    hindi_font_missing: "Se seleccionó hindi, pero no se encontró en esta computadora ninguna fuente compatible con devanagari, así que el texto podría no verse bien. Elige otro idioma si ves cuadros vacíos.",
};

pub static FIL: Strings = Strings {
    settings_button: "Mga setting",
    tips_button_tip: "Mga tip",
    tip_search_body: "Pindutin ang {keys} sa kahit anong programa at lilitaw ang isang search box. I-type ang bahagi ng trigger, ng pangalan nito o ng teksto nito, pumili gamit ang mga arrow at Enter — o isang click — at isusulat ito kung nasaan ang cursor mo. Isinasara ito ng Esc.",
    onboarding_version: "Bersyon {version}",
    onboarding_welcome_tip: "Libre magpakailanman at pribado: walang account, walang internet, at nananatili ang lahat sa computer na ito.",
    onboarding_what_title: "Ano ang expansion?",
    onboarding_what_body: "Nagta-type ka ng maikling trigger at nagiging buong teksto ito na na-save mo — sa kahit anong programa: email, chat, dokumento, browser.",
    onboarding_what_tip: "Napakagaan ng Khipu: bukas man o nasa tray, hindi ito mararamdaman ng iyong computer.",
    onboarding_try_title: "Subukan mo",
    onboarding_try_body: "I-type ang {trigger} sa kahon sa ibaba — buo at walang espasyo.",
    onboarding_try_placeholder: "Subukan dito",
    onboarding_try_ok: "Ganoon lang iyon. Ganito rin ang gagawin nito sa iba pang programa.",
    onboarding_try_tip: "Mapapause mo ang mga expansion kahit kailan, mula sa app o sa pag-right-click sa tray icon.",
    onboarding_try_hint: "Walang nagbago? Burahin lahat at i-type ang {trigger} nang tuloy-tuloy: kapag nagtama ka sa gitna, minsan nawawala sa Khipu ang sinusundan nito.",
    onboarding_try_launcher_tip: "Nakalimutan ang trigger, o hindi gumana? Pindutin ang {keys} sa kahit anong programa at hanapin ito ayon sa teksto nito.",
    onboarding_close_title: "Kapag isinara mo ang Khipu",
    onboarding_autostart_note: "Nagsisimula ang Khipu kasama ng Windows. Para i-off ito, pumunta sa Windows Settings › Apps › Startup.",
    onboarding_autostart_off_note: "Para magsimula ang Khipu kasama ng Windows, i-on ito sa Windows Settings › Apps › Startup.",
    onboarding_where_body: "Patuloy itong gumagana sa system tray, katabi ng orasan. Itinatago ito ng Windows sa likod ng maliit na arrow ng mga nakatagong icon: i-drag ito sa taskbar para laging nakikita.",
    onboarding_quit_body: "Para tuluyan itong isara, i-right-click ang icon nito at piliin ang “{quit}”.",
    onboarding_next: "Susunod",
    onboarding_start: "Magsimula",
    search_window_hint: "Maghanap sa mga expansion mo",
    search_window_empty: "Walang tumutugma.",
    tip_where_title: "Saan napunta ang window?",
    tip_where_body: "Nasa system tray ito, katabi ng orasan. Isang click at babalik. Ang pagsasara gamit ang X ay hindi nagpapatay nito — itinatabi lang, para hindi humarang sa trabaho mo.",
    tip_pin_title: "Panatilihing nakikita ang icon",
    tip_pin_body: "Itinatago ng Windows ang mga bagong tray icon sa likod ng maliit na arrow. Buksan ito at i-drag ang icon ng Khipu pababa sa taskbar — doon na ito mananatili.",
    tip_undo_title: "Tumakbo ang expansion nang hindi mo sinasadya",
    tip_undo_body: "Pindutin ang Backspace, isang beses, agad pagkatapos. Mababawi ang expansion at mananatili ang teksto mo gaya ng pagkakasulat mo.",
    tip_pause_title: "I-pause kapag nakakaabala",
    tip_pause_body: "I-right-click ang tray icon: i-pause nang sampung minuto, o i-pause hanggang sabihin mo. Kapaki-pakinabang kapag may tinitipa kang makakasagabal sa mga trigger mo — isang password, isang piraso ng code.",
    new_expansion: "Bagong expansion",
    search_label: "Maghanap ng expansion",
    empty_title: "Wala ka pang anumang text expansion.",
    empty_hint: "Gamitin ang bilog na butones na + sa ibaba para gumawa ng una mo.",
    no_matches: "Walang expansion na tumutugma sa iyong paghahanap.",
    view_label: "View",
    view_comfortable: "Maluwag",
    view_compact: "Compact",
    view_grid: "Grid",
    prefix_field_hint: "prefix",
    word_field_hint: "salita",
    made_by: "Nilikha ni Alex Palacios",
    delete: "Burahin",
    delete_tip: "Burahin",
    cancel: "Kanselahin",
    delete_selected: "Burahin ang mga napili",

    see_more: "Ipakita ang {n} pa",

    edit_title_new: "Bagong expansion",
    edit_title_existing: "I-edit ang expansion",
    preset_date_only: "Petsa lamang (ISO 8601)",
    preset_datetime_utc: "Petsa at oras sa UTC (ISO 8601)",
    preset_month_day_year: "Buwan, araw at taon",
    preset_day_month_year: "Araw, buwan at taon",
    month_language_label: "Wika ng buwan",
    month_language_hint: "Nangingibabaw ito sa wika ng Windows at sa wika ng app: ganito isusulat ang buwan sa kahit anong kompyuter.",
    preset_custom: "Pasadya",
    blocks_hint: "I-drag ang mga bloke sa ibaba para buuin ang iyong format, o i-click ang isa para idagdag sa dulo.",
    blocks_empty: "Ihulog dito ang mga bloke",
    blocks_fields: "Mga bahagi ng petsa",
    blocks_separators: "Mga separator (paulit-ulit na magagamit)",
    blocks_remove_tip: "Alisin",
    blocks_advanced: "Gumagamit ang format na ito ng mga code na hindi maipapakita ng mga bloke. I-edit ito bilang teksto sa ibaba.",
    block_year: "Taon",
    block_month_name: "Buwan (pangalan)",
    block_month_number: "Buwan (numero)",
    block_day: "Araw",
    block_hour: "Oras (lokal)",
    block_hour_utc: "Oras (UTC)",
    blocks_utc_note: "Ang buong petsa ay nasa UTC, hindi lang ang oras — ganoon nagiging magkatugma ang timestamp.",
    block_minute: "Minuto",
    block_space: "espasyo",
    format_label: "Format (strftime code):",
    no_folder: "Walang folder",
    new_folder: "Bagong folder",
    save: "I-save",

    back: "Bumalik",
    settings_title: "Mga setting",
    appearance_section: "Hitsura",
    theme_system: "Sistema",
    theme_light: "Maliwanag na tema",
    theme_dark: "Madilim na tema",
    theme_ultra_dark: "Itim",
    theme_khipu: "I got chiiills",
    theme_hint: "Bawat click ay lilipat sa susunod na tema: sistema, maliwanag, madilim at itim. Ang \"Sistema\" ay sumusunod sa setting ng Windows na maliwanag/madilim.",
    language_section: "Wika",
    language_hint: "Binabago lamang nito ang wika ng window na ito, hindi ang iyong mga expansion.",
    transfer_section: "I-export at i-import",
    export_button: "I-export ang aking mga expansion",
    import_button: "Mag-import ng mga expansion",
    transfer_file_kind: "Export ng Khipu",
    export_filename_stem: "Mga expansion ng Khipu",
    export_done: "Na-export: {n}.",
    export_error: "Hindi maisulat ang file. {err}",
    import_done: "Naidagdag: {n}.",
    import_done_skipped: "Naidagdag: {n}. Nilaktawan: {k} — ginagamit na ang trigger na iyon.",
    import_none_added: "Walang naidagdag: ginagamit na ang lahat ng trigger sa file na iyon.",
    import_blocked: "Walang na-import. Hindi nabago ang orihinal na file.",
    import_partial: "Hindi kasama",
    import_duplicate: "Ginagamit na ang trigger",
    import_bad_trigger: "Wala o mali ang trigger",
    upgrade_review: "Mga expansion na susuriin",
    upgrade_details: "Napanatili ang mga ito pero maaaring hindi gumana ang mga trigger. Puwede mong tingnan ulit sa Mga Setting.",
    upgrade_failed: "Hindi mabuksan nang ligtas ang library mo. Nasa dating lugar ang mga orihinal na file. Suriin ang access at espasyo at buksan muli ang Khipu.\n\n{err}",
    import_edge_space: "May espasyo sa simula o dulo ng trigger",
    import_command: "Panlabas na utos",
    import_format: "Hindi suportado ang format ng teksto, petsa o tanong",
    import_not_ours: "Mukhang hindi ito isang export ng Khipu.",
    import_error: "Hindi mabasa ang file. {err}",
    transfer_pick_export_title: "Aling mga folder ang gusto mong i-export?",
    transfer_pick_import_title: "Aling mga folder ang gusto mong i-import?",
    transfer_pick_all: "Lahat",
    transfer_pick_none: "Wala",
    transfer_pick_export_total: "{n} expansion ang i-export.|{n} expansion ang i-export.",
    transfer_pick_import_total: "{n} expansion ang idadagdag.|{n} expansion ang idadagdag.",
    transfer_pick_export_go: "I-export",
    transfer_pick_import_go: "I-import",
    prefix_section: "Prefix",
    prefix_hint: "Ang prefix ang tine-type mo bago ang bawat trigger, halimbawa \":\" sa \":kumusta\". Kapag binago mo ito, iaalok ng Khipu na baguhin din ito sa mga expansion na mayroon ka na.",

    banner_close_tip: "Isara",
    undo: "I-undo",
    undone: "Na-undo",
    undone_what: "Na-undo: {what}",
    redone_what: "Na-redo: {what}",
    redo: "I-redo",
    autostart_error: "Hindi mabago ang setting ng pagsisimula sa Windows. {err}",
    autostart_vetoed: "Naka-off sa Windows ang pagsisimula ng app na ito. I-on ito sa Settings › Apps › Startup.",
    prefix_save_error: "Hindi ma-save ang setting ng prefix. {err}",
    view_save_error: "Hindi ma-save ang setting ng view. {err}",
    language_save_error: "Hindi ma-save ang setting ng wika. {err}",
    theme_save_error: "Hindi ma-save ang setting ng tema. {err}",
    launcher_shortcut_section: "Shortcut ng paghahanap",
    launcher_shortcut_prompt: "Pindutin ang shortcut",
    launcher_shortcut_reset_tip: "Ibalik sa {keys}",
    launcher_shortcut_taken: "May ibang program na gumagamit na ng {keys}.",
    launcher_shortcut_save_error: "Hindi ma-save ang setting ng shortcut. {err}",
    prefix_already_applied: "Ginagamit na ng lahat ng iyong expansion ang prefix na ito.",
    prefix_collision: "Hindi inilapat ang pagbabago: hindi bababa sa dalawang expansion ang magkakaroon ng parehong trigger ({list}). Pakisuri muna ang mga ito bago palitan ang prefix.",
    prefix_confirm_title: "Palitan din ang mga expansion mo?",
    prefix_confirm_body: "{n} trigger ang lilipat sa bagong prefix.|{n} trigger ang lilipat sa bagong prefix.",
    prefix_applied: "Na-update ang prefix ng {n} expansion.|Na-update ang prefix ng {n} expansion.",
    expansion_deleted: "Nabura ang expansion.",
    trigger_empty: "Hindi maaaring walang laman ang trigger.",
    trigger_duplicate: "May ibang expansion na gumagamit na ng trigger na \"{name}\".",
    trigger_shadow: "Agad tumatakbo ang \"{short}\" pagkatapos mong i-type, kaya hindi kailanman gagana ang \"{long}\".",
    expansion_saved: "Na-save ang expansion.",
    trigger_changed: "Napalitan ang trigger.",
    folder_deleted: "Nabura ang folder na \"{name}\", na walang laman.|Nabura ang folder na \"{name}\" at ang expansion nito.|Nabura ang folder na \"{name}\" at ang {n} expansion nito.",
    selection_deleted: "Nabura ang {n} expansion.|Nabura ang {n} expansion.",
    folder_name_taken: "May folder nang pinangalanang \"{name}\".",
    folder_renamed: "Pinalitan ang pangalan ng folder tungong \"{name}\".",
    moved_to_folder: "{n} expansion ang inilipat sa \"{name}\".|{n} expansion ang inilipat sa \"{name}\".",
    removed_from_folder: "{n} expansion ang inilabas sa folder nito.|{n} expansion ang inilabas sa kanilang folder.",
    turned_off: "Pinatay ang {n} expansion.|Pinatay ang {n} expansion.",
    turned_on: "Binuksan muli ang {n} expansion.|Binuksan muli ang {n} expansion.",

    preview_advanced_vars: "Advanced (gumagamit ng espesyal na variable) — i-edit ito sa .yml file",
    preview_advanced: "Advanced — i-edit ito sa .yml file",

    err_read_file: "Hindi mabasa ang file ng mga expansion. {err}",
    err_parse_yaml: "May maling YAML format ang file ng mga expansion (base.yml) kaya hindi ito mabasa:\n{err}\n\nHindi gagana ang mga expansion hangga't hindi ito naaayos. Maaari mo itong buksan sa isang text editor para ayusin nang manu-mano.",
    err_self_check: "Nagkamali ang Khipu habang inihahanda ang file, kaya walang na-save: ang mga expansion mo ay eksaktong gaya ng dati. Subukang muli ang pagbabago; kung pumalya ulit, pakisabi sa amin. Teknikal na detalye: {err}",
    err_write_file: "Hindi ma-save ang file ng mga expansion. {err}",
    save_backup_failed: "Hindi muna nakagawa ng backup na kopya ng dating file. {err}\n\nNa-save ang pagbabago. Ang kulang ay ang kopya sa folder ng mga backup na sana'y magpapabalik sa iyo.",
    save_flush_failed: "Hindi kinumpirma ng Windows na nakarating sa disk ang file. {err}\n\nNa-save ang pagbabago at gumagana na ito. Karaniwan ito sa USB stick o network drive; kung mawalan ng kuryente ang makina sa susunod na ilang segundo, maaaring mawala ang pagbabago.",
    err_validation_empty: "Hindi maaaring walang laman ang trigger.",
    err_validation_duplicate: "May expansion nang gumagamit ng eksaktong trigger na \"{name}\".",
    err_espansod_missing: "May nawawalang bahagi ng Khipu: wala sa dapat nitong lugar ang program na nagta-type ng mga expansion mo. I-install muli ang Khipu para maibalik ito.",
    err_espansod_timeout: "Mahigit {n} segundo bago sumagot ang mga expansion. Subukang muli maya-maya; kung paulit-ulit, i-restart ang computer.",
    err_espanso_start: "Hindi ma-on ang mga expansion: hindi pinayagan ng Windows na magsimula ang program na nagta-type ng mga ito. Maaaring hinaharangan ito ng isang antivirus. I-restart ang computer; kung paulit-ulit, i-install muli ang Khipu.",
    err_espanso_no_response: "Hindi sumagot ang mga expansion matapos i-on. I-pause at ituloy ang mga ito mula sa icon ng Khipu sa tabi ng orasan; kung hindi pa rin, i-restart ang computer.",
    err_restart_unconfirmed: "Na-save ang pagbabago, ngunit hindi makumpirma ng Khipu na nag-reload ang mga expansion. Maaaring kailanganin mong i-pause at ituloy muli ang mga ito.",
    err_espanso_action: "Hindi nagawa ng Khipu na {verb}.\n\n{detail}",
    err_espanso_comm: "Hindi nagawa ng Khipu na {verb}: hindi sumasagot ang mga expansion. Maghintay sandali at subukang muli; kung paulit-ulit, isara ang Khipu mula sa icon nito at buksan ulit.",
    io_denied: "Hinarangan ito ng Windows: maaaring bukas ang file sa ibang program. Isara ito at subukang muli.",
    io_in_use: "May ibang program, madalas ang OneDrive o isang antivirus, na gumagamit ng file. Maghintay ng ilang segundo at subukang muli.",
    io_not_found: "Wala na ang file sa dati nitong lugar. Tiyaking naroon pa ito at subukang muli.",
    io_disk_full: "Puno na ang disk. Magbakante ng espasyo at subukang muli.",
    io_write_protected: "Hindi tumatanggap ng pagbabago ang drive. Alisin ang lock nito o gumamit ng ibang drive.",
    io_network: "Hindi maabot ang network drive. Tingnan ang iyong koneksyon at subukang muli.",
    io_other: "Sabi ng Windows: «{detail}». Subukang muli; kung paulit-ulit, i-restart ang computer.",
    verb_pause_timed: "pansamantalang mag-pause",
    verb_pause: "mag-pause",
    verb_resume: "magpatuloy",
    verb_auto_resume: "awtomatikong magpatuloy",

    tray_pause: "I-pause",
    tray_resume: "Ipagpatuloy",
    tray_pause_10: "I-pause nang 10 minuto",
    tray_quit: "Lumabas",
    tray_tooltip: "Khipu — i-click para buksan, i-right-click para i-pause",
    tray_tooltip_news: "Khipu — na-update, may mga bago: i-click para makita",

    already_running: "Tumatakbo na ang Khipu. Hanapin ito sa system tray, katabi ng orasan (maaaring nakatago ito sa likod ng arrow para sa mga nakatagong icon).",
    instance_guard_warning: "Hindi masuri ng Khipu kung may iba pang kopya nito na nakabukas na. Nangyayari ito kapag binuksan ang isa bilang administrator.\n\nNagbukas pa rin ang Khipu. Kung may makita kang dalawang icon ng Khipu sa tabi ng orasan, isara ang isa.",
    settings_damaged: "Hindi mabasa bilang settings ang settings file mo, kaya nagsimula ang Khipu sa mga default — ibig sabihin, wala ang mga folder mo. Itinabi ang lumang file bilang {name}; walang binura.",
    settings_damaged_lost: "Hindi mabasa bilang settings ang settings file mo, kaya nagsimula ang Khipu sa mga default — ibig sabihin, wala ang mga folder mo. Hindi rin ito naitabi, kaya papalitan ito ng susunod mong i-save.",
    settings_unreadable: "Hindi mabuksan ang settings file mo. {err}\n\nNagsimula ang Khipu sa mga default, kaya hindi lumalabas ang mga folder mo. Hindi ginalaw ang file — isara ang anumang maaaring humahawak dito at buksang muli ang app.",
    panic_title: "Nakaranas ang Khipu ng hindi inaasahang error",
    panic_body: "Kinailangang isara ang Khipu dahil sa hindi inaasahang internal na error.\n\nHindi apektado ang iyong mga na-save na expansion.\n\nTeknikal na detalye ({location}):\n{message}",
    tray_error: "Hindi mailagay ng Khipu ang icon nito sa tabi ng orasan ({err}).\n\nGumagana pa rin ang mga expansion mo, at naibalik ang sariling icon ng espanso para ma-pause o maisara mo ang mga ito mula roon. Kadalasang naaayos ito ng pag-restart ng computer; kung hindi, i-install muli ang Khipu.",
    native_tray_error: "Hindi maipakita ng Khipu ang icon nito sa tabi ng orasan ({err}). Naka-off ang mga expansion. Buksan muli ang Khipu.",
    startup_espanso_warning: "Hindi makumpirma na aktibo ang mga expansion. {err}\n\nMananatiling bukas ang Khipu para masuri mo ang configuration, ngunit maaaring hindi pa gumagana ang mga expansion.",
    config_patch_warning: "Hindi naiayos ang sariling mga setting ng espanso. {err}\n\nWala nang ibang apektado: maaaring ipakita lang ng espanso ang sarili nitong icon at mga abiso katabi ng sa Khipu.",
    hindi_font_missing: "Napili ang Hindi, ngunit walang natagpuang font na sumusuporta sa Devanagari sa computer na ito, kaya maaaring hindi maipakita nang tama ang teksto. Pumili ng ibang wika kung may nakikita kang mga blangkong kahon.",
};

pub static HI: Strings = Strings {
    settings_button: "सेटिंग्स",
    tips_button_tip: "सुझाव",
    tip_search_body: "किसी भी प्रोग्राम में {keys} दबाएँ और एक खोज बॉक्स आ जाएगा। ट्रिगर का, उसके नाम का या उसके टेक्स्ट का कुछ हिस्सा लिखें, तीर कुंजियों और Enter से — या एक क्लिक से — एक चुनें, और वह वहीं लिख दिया जाएगा जहाँ आपका कर्सर था। Esc उसे बंद करता है।",
    onboarding_version: "संस्करण {version}",
    onboarding_welcome_tip: "हमेशा मुफ़्त और निजी: न कोई खाता, न इंटरनेट, और सब कुछ इसी कंप्यूटर पर रहता है।",
    onboarding_what_title: "विस्तार क्या है?",
    onboarding_what_body: "आप एक छोटा ट्रिगर लिखते हैं और वह आपके सहेजे हुए पूरे टेक्स्ट में बदल जाता है — किसी भी प्रोग्राम में: ईमेल, चैट, दस्तावेज़, ब्राउज़र।",
    onboarding_what_tip: "Khipu बेहद हल्का है: खुला हो या ट्रे में, आपके कंप्यूटर को इसका पता भी नहीं चलेगा।",
    onboarding_try_title: "ख़ुद आज़माएँ",
    onboarding_try_body: "नीचे के बॉक्स में {trigger} लिखें — पूरा, बिना जगह छोड़े।",
    onboarding_try_placeholder: "यहाँ आज़माएँ",
    onboarding_try_ok: "बस इतना ही। हर दूसरे प्रोग्राम में भी यह ऐसे ही काम करेगा।",
    onboarding_try_tip: "आप विस्तार कभी भी रोक सकते हैं, ऐप से या ट्रे आइकन पर राइट-क्लिक करके।",
    onboarding_try_hint: "कुछ नहीं बदला? सब मिटाकर {trigger} एक बार में लिखें: बीच में सुधारने पर कभी-कभी Khipu पहचान खो देता है।",
    onboarding_try_launcher_tip: "ट्रिगर भूल गए, या वह काम नहीं किया? किसी भी प्रोग्राम में {keys} दबाएँ और उसे उसके टेक्स्ट से खोजें।",
    onboarding_close_title: "Khipu बंद करने पर",
    onboarding_autostart_note: "Khipu Windows के साथ शुरू होता है। इसे बंद करने के लिए Windows सेटिंग्स › ऐप्स › स्टार्टअप में जाएँ।",
    onboarding_autostart_off_note: "Khipu को Windows के साथ शुरू करने के लिए, इसे Windows सेटिंग्स › ऐप्स › स्टार्टअप में चालू करें।",
    onboarding_where_body: "यह सिस्टम ट्रे में, घड़ी के पास, काम करता रहता है। Windows इसे छिपे आइकन वाले छोटे तीर के पीछे रखता है: इसे टास्कबार पर खींच लाएँ ताकि हमेशा दिखता रहे।",
    onboarding_quit_body: "इसे पूरी तरह बंद करने के लिए, इसके आइकन पर राइट-क्लिक करें और “{quit}” चुनें।",
    onboarding_next: "आगे",
    onboarding_start: "शुरू करें",
    search_window_hint: "अपने एक्सपैंशन खोजें",
    search_window_empty: "कुछ भी मेल नहीं खाता।",
    tip_where_title: "विंडो कहाँ चली गई?",
    tip_where_body: "यह सिस्टम ट्रे में रहती है, घड़ी के पास। एक क्लिक और वापस आ जाती है। X से बंद करने पर यह बंद नहीं होती — बस रख दी जाती है, ताकि काम करते समय बीच में न आए।",
    tip_pin_title: "आइकन को हमेशा दिखने दें",
    tip_pin_body: "Windows नए ट्रे आइकन को छोटे तीर के पीछे छिपा देता है। उसे खोलें और Khipu के आइकन को टास्कबार पर खींच लाएँ — फिर वह वहीं रहेगा।",
    tip_undo_title: "एक्सपैंशन बिना चाहे चल गया",
    tip_undo_body: "तुरंत बाद एक बार Backspace दबाएँ। एक्सपैंशन पलट जाएगा और आपका टेक्स्ट वैसा ही रहेगा जैसा आपने लिखा था।",
    tip_pause_title: "जब बाधा बने तो रोक दें",
    tip_pause_body: "ट्रे आइकन पर दायाँ क्लिक करें: दस मिनट के लिए रोकें, या जब तक आप न कहें तब तक रोकें। तब काम आता है जब आप कुछ ऐसा टाइप कर रहे हों जिसमें आपके ट्रिगर बाधा डालें — कोई पासवर्ड, कोई कोड।",
    new_expansion: "नया विस्तार",
    search_label: "एक्सपैंशन खोजें",
    empty_title: "आपके पास अभी कोई टेक्स्ट विस्तार नहीं है।",
    empty_hint: "पहला बनाने के लिए नीचे दिए गोल + बटन का उपयोग करें।",
    no_matches: "आपकी खोज से कोई विस्तार मेल नहीं खाता।",
    view_label: "दृश्य",
    view_comfortable: "आरामदायक",
    view_compact: "संक्षिप्त",
    view_grid: "ग्रिड",
    prefix_field_hint: "उपसर्ग",
    word_field_hint: "शब्द",
    made_by: "Alex Palacios द्वारा बनाया गया",
    delete: "हटाएँ",
    delete_tip: "हटाएँ",
    cancel: "रद्द करें",
    delete_selected: "चयनित हटाएँ",

    see_more: "{n} और दिखाएँ",

    edit_title_new: "नया विस्तार",
    edit_title_existing: "विस्तार संपादित करें",
    preset_date_only: "केवल दिनांक (ISO 8601)",
    preset_datetime_utc: "UTC में दिनांक और समय (ISO 8601)",
    preset_month_day_year: "महीना, दिन और वर्ष",
    preset_day_month_year: "दिन, महीना और वर्ष",
    month_language_label: "महीने की भाषा",
    month_language_hint: "यह Windows की भाषा और ऐप की भाषा, दोनों पर भारी पड़ती है: महीना किसी भी कंप्यूटर पर इसी भाषा में लिखा जाएगा।",
    preset_custom: "कस्टम",
    blocks_hint: "अपना प्रारूप बनाने के लिए नीचे के ब्लॉक खींचें, या किसी पर क्लिक करके उसे अंत में जोड़ें।",
    blocks_empty: "ब्लॉक यहाँ छोड़ें",
    blocks_fields: "दिनांक के हिस्से",
    blocks_separators: "विभाजक (बार-बार उपयोग करें)",
    blocks_remove_tip: "हटाएँ",
    blocks_advanced: "यह प्रारूप ऐसे कोड उपयोग करता है जो ब्लॉक नहीं दिखा सकते। इसे नीचे पाठ के रूप में संपादित करें।",
    block_year: "वर्ष",
    block_month_name: "महीना (नाम)",
    block_month_number: "महीना (संख्या)",
    block_day: "दिन",
    block_hour: "घंटा (स्थानीय)",
    block_hour_utc: "घंटा (UTC)",
    blocks_utc_note: "पूरी तारीख़ UTC में होगी, सिर्फ़ घंटा नहीं — इसी तरह टाइमस्टैम्प एक जैसा रहता है।",
    block_minute: "मिनट",
    block_space: "स्पेस",
    format_label: "प्रारूप (strftime कोड):",
    no_folder: "कोई फ़ोल्डर नहीं",
    new_folder: "नया फ़ोल्डर",
    save: "सहेजें",

    back: "वापस",
    settings_title: "सेटिंग्स",
    appearance_section: "रूप",
    theme_system: "सिस्टम",
    theme_light: "हल्की थीम",
    theme_dark: "गहरी थीम",
    theme_ultra_dark: "अति गहरी",
    theme_khipu: "I got chiiills",
    theme_hint: "हर क्लिक अगली थीम पर ले जाता है: सिस्टम, हल्की, गहरी और अति गहरी। \"सिस्टम\" आपकी Windows की हल्की/गहरी सेटिंग का अनुसरण करता है।",
    language_section: "भाषा",
    language_hint: "यह केवल इस विंडो की भाषा बदलता है, आपके विस्तारों की नहीं।",
    transfer_section: "निर्यात और आयात",
    export_button: "मेरे विस्तार निर्यात करें",
    import_button: "विस्तार आयात करें",
    transfer_file_kind: "Khipu निर्यात",
    export_filename_stem: "Khipu के विस्तार",
    export_done: "निर्यात किए गए: {n}।",
    export_error: "फ़ाइल नहीं लिखी जा सकी। {err}",
    import_done: "जोड़े गए: {n}।",
    import_done_skipped: "जोड़े गए: {n}। छोड़े गए: {k} — वह ट्रिगर पहले से उपयोग में था।",
    import_none_added: "कुछ नहीं जोड़ा गया: उस फ़ाइल के सभी ट्रिगर पहले से उपयोग में हैं।",
    import_blocked: "कुछ भी आयात नहीं हुआ। मूल फ़ाइल में कोई बदलाव नहीं हुआ।",
    import_partial: "शामिल नहीं होंगे",
    import_duplicate: "ट्रिगर पहले से उपयोग में है",
    import_bad_trigger: "ट्रिगर खाली या अमान्य है",
    upgrade_review: "जाँचने के लिए विस्तार",
    upgrade_details: "ये प्रविष्टियाँ सुरक्षित हैं, लेकिन इनके ट्रिगर शायद काम न करें। सेटिंग्स में इन्हें फिर देख सकते हैं।",
    upgrade_failed: "Khipu आपकी लाइब्रेरी सुरक्षित रूप से नहीं खोल सका। मूल फ़ाइलें वहीं हैं। पहुँच और खाली जगह जाँचकर Khipu फिर खोलें।\n\n{err}",
    import_edge_space: "ट्रिगर की शुरुआत या अंत में खाली जगह है",
    import_command: "बाहरी कमांड",
    import_format: "टेक्स्ट, तारीख या सवाल का प्रारूप समर्थित नहीं है",
    import_not_ours: "यह फ़ाइल Khipu का निर्यात नहीं लगती।",
    import_error: "फ़ाइल नहीं पढ़ी जा सकी। {err}",
    transfer_pick_export_title: "आप कौन-से फ़ोल्डर निर्यात करना चाहते हैं?",
    transfer_pick_import_title: "आप कौन-से फ़ोल्डर आयात करना चाहते हैं?",
    transfer_pick_all: "सभी",
    transfer_pick_none: "कोई नहीं",
    transfer_pick_export_total: "{n} विस्तार निर्यात किया जाएगा।|{n} विस्तार निर्यात किए जाएँगे।",
    transfer_pick_import_total: "{n} विस्तार जोड़ा जाएगा।|{n} विस्तार जोड़े जाएँगे।",
    transfer_pick_export_go: "निर्यात करें",
    transfer_pick_import_go: "आयात करें",
    prefix_section: "उपसर्ग",
    prefix_hint: "उपसर्ग वह है जो आप हर ट्रिगर से पहले टाइप करते हैं, जैसे \":नमस्ते\" में \":\"। इसे बदलने पर Khipu आपके मौजूदा विस्तारों में भी इसे बदलने की पेशकश करता है।",

    banner_close_tip: "बंद करें",
    undo: "पूर्ववत करें",
    undone: "पूर्ववत किया गया",
    undone_what: "पूर्ववत किया गया: {what}",
    redone_what: "फिर से किया गया: {what}",
    redo: "फिर से करें",
    autostart_error: "Windows स्टार्ट-अप सेटिंग नहीं बदली जा सकी। {err}",
    autostart_vetoed: "Windows ने इस ऐप का स्टार्ट-अप बंद कर रखा है। इसे सेटिंग्स › ऐप्स › स्टार्टअप में चालू करें।",
    prefix_save_error: "उपसर्ग सेटिंग सहेजी नहीं जा सकी। {err}",
    view_save_error: "दृश्य सेटिंग सहेजी नहीं जा सकी। {err}",
    language_save_error: "भाषा सेटिंग सहेजी नहीं जा सकी। {err}",
    theme_save_error: "थीम सेटिंग सहेजी नहीं जा सकी। {err}",
    launcher_shortcut_section: "खोज का शॉर्टकट",
    launcher_shortcut_prompt: "शॉर्टकट दबाएँ",
    launcher_shortcut_reset_tip: "{keys} पर वापस जाएँ",
    launcher_shortcut_taken: "{keys} पहले से किसी दूसरे प्रोग्राम में इस्तेमाल हो रहा है।",
    launcher_shortcut_save_error: "शॉर्टकट सेटिंग सहेजी नहीं जा सकी। {err}",
    prefix_already_applied: "आपके सभी विस्तार पहले से ही इस उपसर्ग का उपयोग करते हैं।",
    prefix_collision: "परिवर्तन लागू नहीं किया गया: कम से कम दो विस्तारों का ट्रिगर एक जैसा हो जाएगा ({list})। उपसर्ग बदलने से पहले कृपया उनकी समीक्षा करें।",
    prefix_confirm_title: "अपने विस्तार भी बदलें?",
    prefix_confirm_body: "{n} ट्रिगर नए उपसर्ग पर चला जाएगा।|{n} ट्रिगर नए उपसर्ग पर चले जाएँगे।",
    prefix_applied: "{n} विस्तार का उपसर्ग अपडेट किया गया।|{n} विस्तारों के उपसर्ग अपडेट किए गए।",
    expansion_deleted: "विस्तार हटा दिया गया।",
    trigger_empty: "ट्रिगर खाली नहीं हो सकता।",
    trigger_duplicate: "ट्रिगर \"{name}\" का उपयोग पहले से ही कोई अन्य विस्तार कर रहा है।",
    trigger_shadow: "\"{short}\" टाइप करते ही चल जाता है, इसलिए \"{long}\" कभी काम नहीं करेगा।",
    expansion_saved: "विस्तार सहेजा गया।",
    trigger_changed: "ट्रिगर बदला गया।",
    folder_deleted: "फ़ोल्डर \"{name}\" हटा दिया गया, वह ख़ाली था।|फ़ोल्डर \"{name}\" और उसका विस्तार हटा दिया गया।|फ़ोल्डर \"{name}\" और उसके {n} विस्तार हटा दिए गए।",
    selection_deleted: "{n} विस्तार हटा दिया गया।|{n} विस्तार हटा दिए गए।",
    folder_name_taken: "\"{name}\" नाम का फ़ोल्डर पहले से मौजूद है।",
    folder_renamed: "फ़ोल्डर का नाम बदलकर \"{name}\" कर दिया गया।",
    moved_to_folder: "{n} विस्तार \"{name}\" में ले जाया गया।|{n} विस्तार \"{name}\" में ले जाए गए।",
    removed_from_folder: "{n} विस्तार अपने फ़ोल्डर से बाहर निकाला गया।|{n} विस्तार अपने फ़ोल्डर से बाहर निकाले गए।",
    turned_off: "{n} विस्तार बंद किया गया।|{n} विस्तार बंद किए गए।",
    turned_on: "{n} विस्तार फिर से चालू किया गया।|{n} विस्तार फिर से चालू किए गए।",

    preview_advanced_vars: "उन्नत (विशेष वेरिएबल का उपयोग करता है) — इसे .yml फ़ाइल में संपादित करें",
    preview_advanced: "उन्नत — इसे .yml फ़ाइल में संपादित करें",

    err_read_file: "विस्तार फ़ाइल पढ़ी नहीं जा सकी। {err}",
    err_parse_yaml: "विस्तार फ़ाइल (base.yml) में YAML प्रारूप त्रुटि है और इसे पढ़ा नहीं जा सका:\n{err}\n\nजब तक इसे ठीक नहीं किया जाता, विस्तार काम नहीं करेंगे। आप इसे टेक्स्ट एडिटर में खोलकर स्वयं ठीक कर सकते हैं।",
    err_self_check: "फ़ाइल तैयार करते समय Khipu से गलती हुई, इसलिए कुछ भी सहेजा नहीं गया: आपके विस्तार बिल्कुल पहले जैसे हैं। बदलाव फिर से करें; अगर फिर विफल हो, तो हमें बताएँ। तकनीकी विवरण: {err}",
    err_write_file: "विस्तार फ़ाइल सहेजी नहीं जा सकी। {err}",
    save_backup_failed: "पहले पिछली फ़ाइल की बैकअप प्रति नहीं बनाई जा सकी। {err}\n\nबदलाव सहेजा जा चुका है। जो नहीं है वह बैकअप फ़ोल्डर की वह प्रति है जिससे आप पीछे लौट सकते थे।",
    save_flush_failed: "Windows ने पुष्टि नहीं की कि फ़ाइल डिस्क तक पहुँची। {err}\n\nबदलाव सहेजा जा चुका है और काम कर रहा है। USB ड्राइव या नेटवर्क ड्राइव पर यह आम है; अगर अगले कुछ सेकंड में मशीन बंद हो जाए तो बदलाव खो सकता है।",
    err_validation_empty: "ट्रिगर खाली नहीं हो सकता।",
    err_validation_duplicate: "ठीक \"{name}\" ट्रिगर का उपयोग करने वाला एक विस्तार पहले से मौजूद है।",
    err_espansod_missing: "Khipu का एक हिस्सा गायब है: आपके विस्तार टाइप करने वाला प्रोग्राम अपनी जगह पर नहीं है। उसे वापस लाने के लिए Khipu दोबारा इंस्टॉल करें।",
    err_espansod_timeout: "विस्तारों ने जवाब देने में {n} सेकंड से ज़्यादा लगाए। थोड़ी देर में फिर से कोशिश करें; अगर ऐसा होता रहे, तो कंप्यूटर रीस्टार्ट करें।",
    err_espanso_start: "विस्तार चालू नहीं किए जा सके: Windows ने उन्हें टाइप करने वाला प्रोग्राम शुरू नहीं होने दिया। हो सकता है कोई एंटीवायरस उसे रोक रहा हो। कंप्यूटर रीस्टार्ट करें; अगर ऐसा होता रहे, तो Khipu दोबारा इंस्टॉल करें।",
    err_espanso_no_response: "चालू करने के बाद विस्तारों ने जवाब नहीं दिया। घड़ी के पास वाले Khipu आइकन से उन्हें रोकें और फिर चालू करें; अगर इससे न हो, तो कंप्यूटर रीस्टार्ट करें।",
    err_restart_unconfirmed: "परिवर्तन सहेजा गया, लेकिन Khipu पुष्टि नहीं कर सका कि विस्तार फिर से लोड हुए। आपको उन्हें रोककर फिर से चालू करना पड़ सकता है।",
    err_espanso_action: "Khipu {verb} नहीं कर सका।\n\n{detail}",
    err_espanso_comm: "Khipu {verb} नहीं कर सका: विस्तार जवाब नहीं दे रहे। थोड़ा रुककर फिर से कोशिश करें; अगर ऐसा होता रहे, तो Khipu को उसके आइकन से बंद करके फिर खोलें।",
    io_denied: "Windows ने इसे रोक दिया: हो सकता है फ़ाइल किसी दूसरे प्रोग्राम में खुली हो। उसे बंद करें और फिर से कोशिश करें।",
    io_in_use: "कोई दूसरा प्रोग्राम, अक्सर OneDrive या कोई एंटीवायरस, फ़ाइल इस्तेमाल कर रहा है। कुछ सेकंड रुकें और फिर से कोशिश करें।",
    io_not_found: "फ़ाइल अब वहाँ नहीं है जहाँ थी। जाँचें कि वह अब भी मौजूद है और फिर से कोशिश करें।",
    io_disk_full: "डिस्क भर गई है। थोड़ी जगह खाली करें और फिर से कोशिश करें।",
    io_write_protected: "ड्राइव बदलाव स्वीकार नहीं करती। उसका लॉक हटाएँ या कोई दूसरी ड्राइव इस्तेमाल करें।",
    io_network: "नेटवर्क ड्राइव तक नहीं पहुँचा जा सका। अपना कनेक्शन जाँचें और फिर से कोशिश करें।",
    io_other: "Windows ने कहा: «{detail}»। फिर से कोशिश करें; अगर ऐसा होता रहे, तो कंप्यूटर रीस्टार्ट करें।",
    verb_pause_timed: "अस्थायी रूप से रोकना",
    verb_pause: "रोकना",
    verb_resume: "सक्रिय करना",
    verb_auto_resume: "स्वचालित रूप से फिर से सक्रिय करना",

    tray_pause: "रोकें",
    tray_resume: "सक्रिय करें",
    tray_pause_10: "10 मिनट के लिए रोकें",
    tray_quit: "बाहर निकलें",
    tray_tooltip: "Khipu — खोलने के लिए क्लिक करें, रोकने के लिए दायाँ क्लिक करें",
    tray_tooltip_news: "Khipu — अपडेट हुआ, कुछ नया है: देखने के लिए क्लिक करें",

    already_running: "Khipu पहले से चल रहा है। इसे सिस्टम ट्रे में, घड़ी के पास देखें (यह छिपे हुए आइकनों वाले तीर के पीछे हो सकता है)।",
    instance_guard_warning: "Khipu यह जाँच नहीं सका कि उसकी कोई दूसरी प्रति पहले से खुली है या नहीं। ऐसा तब होता है जब कोई प्रति व्यवस्थापक के रूप में खोली गई हो।\n\nKhipu फिर भी खुल गया। अगर घड़ी के पास Khipu के दो आइकन दिखें, तो एक बंद कर दें।",
    settings_damaged: "आपकी सेटिंग्स फ़ाइल सेटिंग्स के रूप में नहीं पढ़ी जा सकी, इसलिए Khipu डिफ़ॉल्ट मानों के साथ शुरू हुआ — यानी आपके फ़ोल्डर मौजूद नहीं हैं। पुरानी फ़ाइल {name} के नाम से रख दी गई है; कुछ भी मिटाया नहीं गया।",
    settings_damaged_lost: "आपकी सेटिंग्स फ़ाइल सेटिंग्स के रूप में नहीं पढ़ी जा सकी, इसलिए Khipu डिफ़ॉल्ट मानों के साथ शुरू हुआ — यानी आपके फ़ोल्डर मौजूद नहीं हैं। पुरानी फ़ाइल हटाकर सुरक्षित भी नहीं की जा सकी, इसलिए अगली बार सहेजने पर वह बदल जाएगी।",
    settings_unreadable: "आपकी सेटिंग्स फ़ाइल खोली नहीं जा सकी। {err}\n\nKhipu डिफ़ॉल्ट मानों के साथ शुरू हुआ, इसलिए आपके फ़ोल्डर नहीं दिख रहे। फ़ाइल को छुआ नहीं गया है — जो कुछ भी उसे रोक रहा हो उसे बंद करें और ऐप दोबारा खोलें।",
    panic_title: "Khipu में एक अप्रत्याशित त्रुटि हुई",
    panic_body: "एक अप्रत्याशित आंतरिक त्रुटि के कारण Khipu को बंद करना पड़ा।\n\nआपके सहेजे गए विस्तार प्रभावित नहीं हुए हैं।\n\nतकनीकी विवरण ({location}):\n{message}",
    tray_error: "Khipu घड़ी के पास अपना आइकन नहीं लगा सका ({err})।\n\nआपके विस्तार अब भी काम करते हैं, और espanso का अपना आइकन वापस आ गया है ताकि आप वहीं से उन्हें रोक या बंद कर सकें। कंप्यूटर रीस्टार्ट करने से अक्सर यह ठीक हो जाता है; अगर न हो, तो Khipu दोबारा इंस्टॉल करें।",
    native_tray_error: "Khipu घड़ी के पास अपना आइकन नहीं दिखा सका ({err})। विस्तार बंद हैं। Khipu फिर से खोलें।",
    startup_espanso_warning: "पुष्टि नहीं हो सकी कि विस्तार सक्रिय हैं। {err}\n\nKhipu खुला रहेगा ताकि आप कॉन्फ़िगरेशन देख सकें, लेकिन हो सकता है कि विस्तार अभी काम न करें।",
    config_patch_warning: "espanso की अपनी सेटिंग्स नहीं बदली जा सकीं। {err}\n\nऔर कुछ प्रभावित नहीं है: espanso बस Khipu के साथ अपना आइकन और सूचनाएँ दिखाता रह सकता है।",
    hindi_font_missing: "हिन्दी चुनी गई, लेकिन इस कंप्यूटर पर देवनागरी का समर्थन करने वाला कोई फ़ॉन्ट नहीं मिला, इसलिए टेक्स्ट सही ढंग से नहीं दिख सकता। यदि आपको खाली बॉक्स दिखें तो कोई दूसरी भाषा चुनें।",
};

impl Strings {
    /// Suggests a filename, not a path. The folder remains in its original language and only
    /// characters that Windows forbids in filenames are replaced. The exported data is untouched.
    pub fn export_filename(&self, folder: Option<&str>) -> String {
        let mut name = self.export_filename_stem.to_owned();
        const EXTENSION: &str = ".yml";
        if let Some(folder) = folder.filter(|folder| !folder.is_empty()) {
            const SEPARATOR: &str = " - ";
            // A Windows filename component can hold 255 UTF-16 code units, including its extension.
            let fixed_length = name.encode_utf16().count() + SEPARATOR.len() + EXTENSION.len();
            let mut remaining = 255 - fixed_length;
            name.push_str(SEPARATOR);
            for ch in folder.chars() {
                let ch = if ch <= '\u{001f}'
                    || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
                {
                    '_'
                } else {
                    ch
                };
                if ch.len_utf16() > remaining {
                    break;
                }
                name.push(ch);
                remaining -= ch.len_utf16();
            }
        }
        name.push_str(EXTENSION);
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This very file, read at compile time. Only in the test build, so the release binary does
    /// not carry a copy of its own source.
    const SOURCE: &str = include_str!("lib.rs");

    #[test]
    fn export_filename_tracks_the_app_language_but_not_the_folder_language() {
        for (lang, expected) in [
            (Lang::En, "Khipu expansions"),
            (Lang::Es, "Expansiones de Khipu"),
            (Lang::Fil, "Mga expansion ng Khipu"),
            (Lang::Hi, "Khipu के विस्तार"),
        ] {
            assert_eq!(
                lang.strings().export_filename(None),
                format!("{expected}.yml")
            );
            assert_eq!(
                lang.strings().export_filename(Some("Niñez 仕事 🧵")),
                format!("{expected} - Niñez 仕事 🧵.yml")
            );
        }
    }

    #[test]
    fn export_filename_keeps_the_folder_inside_one_windows_filename() {
        let t = Lang::Es.strings();
        assert_eq!(
            t.export_filename(Some("Compras: día/noche?")),
            "Expansiones de Khipu - Compras_ día_noche_.yml"
        );
        let long_name = t.export_filename(Some(&"🧵".repeat(255)));
        assert!(long_name.encode_utf16().count() <= 255);
        assert!(long_name.ends_with("🧵.yml"));
    }

    #[test]
    fn windows_language_is_read_by_its_primary_part() {
        assert_eq!(Lang::from_langid(0x080a), Lang::Es, "Spanish (Mexico)");
        assert_eq!(Lang::from_langid(0x0c0a), Lang::Es, "Spanish (Spain)");
        assert_eq!(Lang::from_langid(0x0464), Lang::Fil);
        assert_eq!(Lang::from_langid(0x0439), Lang::Hi);
        assert_eq!(Lang::from_langid(0x0409), Lang::En);
        assert_eq!(Lang::from_langid(0x040c), Lang::En, "French falls back to English");
    }

    #[test]
    fn a_substituted_value_is_never_scanned_again() {
        // The real shape of the bug: the folder name goes in first, and the old implementation
        // then went looking for `{n}` in the string it had just built.
        assert_eq!(
            fill(
                "Deleted \"{name}\" and its {n} expansions",
                &[("name", "{n}"), ("n", "3")]
            ),
            "Deleted \"{n}\" and its 3 expansions"
        );
    }

    /// Argument order must not matter any more. Same arguments, opposite order, same answer.
    #[test]
    fn the_order_of_the_arguments_does_not_change_the_result() {
        let template = "{a} then {b}";
        let forwards = fill(template, &[("a", "{b}"), ("b", "second")]);
        let backwards = fill(template, &[("b", "second"), ("a", "{b}")]);
        assert_eq!(forwards, backwards);
        assert_eq!(forwards, "{b} then second");
    }

    /// The causes an ordinary machine produces are explained in words, never by number; anything
    /// else keeps Windows' own words, but not the number Rust adds to them.
    #[test]
    fn file_errors_say_what_to_do_and_carry_no_code() {
        use std::io::{Error, ErrorKind};
        let denied = Error::from_raw_os_error(5);
        assert_eq!(explain_io(&ES, &denied), ES.io_denied);
        assert_eq!(explain_io(&ES, &Error::from_raw_os_error(32)), ES.io_in_use);
        assert_eq!(explain_io(&EN, &Error::from_raw_os_error(112)), EN.io_disk_full);
        assert_eq!(explain_io(&EN, &Error::from(ErrorKind::NotFound)), EN.io_not_found);
        // Only Windows has words for this code; elsewhere the OS answers «Unknown error 1117».
        if cfg!(windows) {
            let odd = explain_io(&ES, &Error::from_raw_os_error(1117));
            assert!(!odd.contains("os error") && !odd.contains("1117"), "{odd}");
        }
        assert_eq!(without_code("Acceso denegado. (os error 5)"), "Acceso denegado");
    }

    /// A placeholder nobody supplied stays visible. It used to disappear, taking the value with
    /// it — an error message with no error in it, in one language only.
    #[test]
    fn a_placeholder_with_no_argument_is_left_where_it_is() {
        assert_eq!(fill("failed: {err}", &[]), "failed: {err}");
        assert_eq!(fill("{a} and {b}", &[("a", "one")]), "one and {b}");
    }

    /// Braces that are not placeholders are text like any other, including in scripts where a
    /// byte index is not a character index.
    #[test]
    fn a_count_picks_its_own_form() {
        let two = "{n} expansión movida a {name}.|{n} expansiones movidas a {name}.";
        assert_eq!(fill_count(two, 1, &[("name", "A")]), "1 expansión movida a A.");
        assert_eq!(fill_count(two, 3, &[("name", "A")]), "3 expansiones movidas a A.");
        assert_eq!(fill_count(two, 0, &[("name", "A")]), "0 expansiones movidas a A.");
        let three = "vacía|y su expansión|y sus {n} expansiones";
        assert_eq!(fill_count(three, 0, &[]), "vacía");
        assert_eq!(fill_count(three, 1, &[]), "y su expansión");
        assert_eq!(fill_count(three, 7, &[]), "y sus 7 expansiones");
        assert_eq!(fill_count("Añadidas: {n}.", 1, &[]), "Añadidas: 1.");
    }

    #[test]
    fn stray_braces_pass_through_untouched() {
        assert_eq!(fill("100% {sure", &[("sure", "x")]), "100% {sure");
        assert_eq!(fill("saldo }{ raro", &[]), "saldo }{ raro");
        assert_eq!(fill("ñandú {n} पूर्ण", &[("n", "2")]), "ñandú 2 पूर्ण");
    }

    /// The `{token}`s in one line, sorted, ignoring anything that is not shaped like a placeholder
    /// — plus one `|` per form separator, so a language that dropped a plural form is caught too.
    fn placeholders(line: &'static str) -> Vec<&'static str> {
        let mut found: Vec<&'static str> = line.matches('|').collect();
        let mut rest = line;
        while let Some(open) = rest.find('{') {
            let after = &rest[open + 1..];
            match after.find('}') {
                Some(close) => {
                    let key = &after[..close];
                    if !key.is_empty() && key.chars().all(|c| c.is_ascii_alphabetic() || c == '_') {
                        found.push(key);
                    }
                    rest = &after[close + 1..];
                }
                None => rest = after,
            }
        }
        found.sort_unstable();
        found
    }

    /// The `key: "value",` of a table line, or `None` for anything else.
    fn field_key(line: &'static str) -> Option<&'static str> {
        let (key, rest) = line.strip_prefix("    ")?.split_once(':')?;
        let looks_like_a_field = !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        (looks_like_a_field && rest.starts_with(" \"")).then_some(key)
    }

    /// Every field of one language table, paired with the placeholders in its value, by key.
    fn table(lang: &str) -> Vec<(&'static str, Vec<&'static str>)> {
        let opening = format!("pub static {lang}: Strings = Strings {{");
        let mut rows = Vec::new();
        let mut inside = false;
        for line in SOURCE.lines() {
            if line.starts_with(&opening) {
                inside = true;
            } else if inside {
                if line.starts_with("};") {
                    break;
                }
                if let Some(key) = field_key(line) {
                    rows.push((key, placeholders(line)));
                }
            }
        }
        rows.sort_by_key(|(key, _)| *key);
        rows
    }

    fn struct_field_count() -> usize {
        let mut count = 0;
        let mut inside = false;
        for line in SOURCE.lines() {
            if line.starts_with("pub struct Strings {") {
                inside = true;
            } else if inside {
                if line.starts_with('}') {
                    break;
                }
                if line.starts_with("    pub ") {
                    count += 1;
                }
            }
        }
        count
    }

    /// The struct guarantees that every language *has* every string. It cannot say anything about
    /// what is inside them, and that is where the damage lives: `{nombre}` written where English
    /// has `{name}`, or `{err}` dropped from a failure message, breaks one language only and no
    /// compiler will ever mention it.
    ///
    /// Read out of this file's own source rather than off the structs, because 190 named fields
    /// cannot be walked without a macro rewrite of a thousand lines of working translation.
    ///
    /// The count is checked against the struct first, and that check is the important one: it is
    /// what stops this test from quietly becoming a test of nothing if the tables are ever
    /// reformatted so the parser stops recognising them.
    #[test]
    fn placeholders_agree_across_languages() {
        let fields = struct_field_count();
        assert!(
            fields > 100,
            "the parser found only {fields} fields in `Strings` — it has stopped understanding \
             this file, and everything below it is checking nothing"
        );

        let en = table("EN");
        assert_eq!(en.len(), fields, "EN does not have one line per struct field");

        for lang in ["ES", "FIL", "HI"] {
            let other = table(lang);
            assert_eq!(
                other.len(),
                fields,
                "{lang} does not have one line per struct field"
            );
            for ((en_key, en_ph), (key, ph)) in en.iter().zip(other.iter()) {
                assert_eq!(en_key, key, "{lang} is missing `{en_key}`");
                assert_eq!(
                    en_ph, ph,
                    "{lang}'s `{key}` uses {ph:?} where English uses {en_ph:?}"
                );
            }
        }
    }
}
