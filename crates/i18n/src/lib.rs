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
//! Translations live in one `Strings` struct per language, each in its own file (`en.rs`, `es.rs`, `fil.rs`,
//! `hi.rs`), rather than a runtime lookup table on purpose: adding a new string is a compile error until
//! *every* language provides it, so a half-translated release is impossible. Lookups are plain field
//! accesses on a `&'static` struct, so translation costs nothing at runtime.
//!
//! Strings that embed a value use named placeholders (`{n}`, `{name}`, ...) filled by [`fill`],
//! never positional ones, so a translator is free to reorder them to suit their grammar.

mod en;
mod es;
mod fil;
mod hi;

use serde::{Deserialize, Serialize};

pub use en::EN;
pub use es::ES;
pub use fil::FIL;
pub use hi::HI;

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
    pub window_failed: &'static str,
    pub import_edge_space: &'static str,
    pub import_command: &'static str,
    pub import_format: &'static str,
    pub import_not_ours: &'static str,
    pub import_error: &'static str,
    pub import_too_large: &'static str,
    pub text_too_long: &'static str,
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
    pub settings_save_error: &'static str,
    pub launcher_shortcut_section: &'static str,
    pub launcher_shortcut_prompt: &'static str,
    pub launcher_shortcut_reset_tip: &'static str,
    pub launcher_shortcut_taken: &'static str,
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
    pub preview_advanced: &'static str,

    // --- file / process errors -----------------------------------------------------------
    pub err_read_file: &'static str,
    /// `{folder}`: where the damaged file is.
    pub err_library_damaged: &'static str,
    /// `{date}`: when the backup that was put back was taken.
    pub library_restored: &'static str,
    pub err_self_check: &'static str,
    pub err_write_file: &'static str,
    /// The save went through but Windows would not confirm the bytes reached the disk.
    pub save_flush_failed: &'static str,
    pub err_validation_empty: &'static str,
    pub err_validation_duplicate: &'static str,
    pub io_denied: &'static str,
    pub io_in_use: &'static str,
    pub io_not_found: &'static str,
    pub io_disk_full: &'static str,
    pub io_write_protected: &'static str,
    pub io_network: &'static str,
    pub io_other: &'static str,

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
    /// The settings file would not parse. Its contents were kept under another name, the only
    /// place the folder assignments still exist.
    pub settings_damaged: &'static str,
    /// The same, but the damaged file could not even be moved out of the way.
    pub settings_damaged_lost: &'static str,
    pub panic_title: &'static str,
    pub panic_body: &'static str,
    pub native_tray_error: &'static str,
    /// Expansion files beside the library that this version does not read: `{files}` and the
    /// `{folder}` they are in.
    pub unread_libraries: &'static str,
}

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

    /// These very files, read at compile time. Only in the test build, so the release binary does
    /// not carry a copy of its own source.
    const SOURCE: &str =
        concat!(include_str!("lib.rs"), include_str!("en.rs"), include_str!("es.rs"), include_str!("fil.rs"), include_str!("hi.rs"));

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
