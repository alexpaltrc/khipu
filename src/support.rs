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

//! The logs file: what someone sends when something went wrong on a machine nobody else can look
//! at. Ajustes › Ayuda writes it, only when asked, to a file the person picks.
//!
//! Dev reports only versions, totals and engine state. No history, paths or library content.
//! Legacy builds use one plain-text file: which Khipu and which
//! Windows, the last error espanso hit while writing an expansion (kept across restarts by
//! [`crate::espanso_log`]), espanso's own log, its settings, the helper a form runs, and the
//! expansions that work something out as they are typed.
//!
//! What does **not** go in: expansions that are plain text. Nothing in them is worked out, so
//! nothing in them can fail, and they are the part of anyone's library most likely to be personal.
//! Nor Khipu's own settings — folders and favourites change nothing espanso does.

use crate::yaml::model::{MatchEntry, MatchFile};
use std::path::Path;

/// How much of espanso's log goes in, from its end. A day of ordinary use is a few kilobytes.
const LOG_TAIL: usize = 256 * 1024;

/// Where everything is read from.
pub struct Sources<'a> {
    /// Espanso's config folder, the one holding `config/`, `match/` and the form helper.
    pub espanso_config: &'a Path,
    /// Espanso's runtime folder, the one holding its log.
    pub runtime: &'a Path,
    pub match_file: &'a MatchFile,
    pub espanso_version: Option<&'a str>,
    pub packaged: bool,
}

/// No paths or runtime files are needed by the native report.
pub fn native_report(file: &MatchFile, paused: bool, exclusions: usize) -> String {
    let total = file.entries.len();
    let disabled = file.entries.iter().filter(|e| file.is_off(e.trigger_str())).count();
    let unsupported = file.entries.iter().filter(|e| !crate::typing_watch::supported(e)).count();
    format!(
        "{}\n{}\nEngine: Khipu\nPaused: {paused}\nExclusions: {exclusions}\nExpansions: {total}\nDisabled: {disabled}\nUnsupported: {unsupported}\n",
        crate::install::version_label(), windows_version()
    )
}

/// The legacy report.
pub fn report(src: &Sources) -> String {
    let mut out = String::new();
    let edition = if src.packaged { "installed" } else { "portable" };
    out.push_str(&format!("Khipu {} ({edition})\n", env!("CARGO_PKG_VERSION")));
    out.push_str(&format!("Espanso {}\n", src.espanso_version.unwrap_or("?")));
    out.push_str(&format!("{}\n", windows_version()));
    out.push_str(&format!("Written {}\n", stamp(" ")));

    section(&mut out, "Last rendering error", read(&src.runtime.join(crate::espanso_log::SNAPSHOT)));
    section(&mut out, "espanso.log", read(&src.runtime.join("espanso.log")).map(|log| tail(&log, LOG_TAIL)));
    let mut configs: Vec<_> = std::fs::read_dir(src.espanso_config.join("config"))
        .map(|dir| dir.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    configs.sort();
    for path in configs.iter().filter(|p| p.extension().is_some_and(|e| e == "yml" || e == "yaml")) {
        let name = format!("config/{}", path.file_name().unwrap_or_default().to_string_lossy());
        section(&mut out, &name, read(path));
    }
    section(&mut out, crate::yaml::form::HELPER, read(&src.espanso_config.join(crate::yaml::form::HELPER)));

    let worked_out: Vec<MatchEntry> = src
        .match_file
        .entries
        .iter()
        .filter(|entry| match entry {
            MatchEntry::Simple(m) => !m.vars.is_empty(),
            MatchEntry::Advanced(_) => true,
        })
        .cloned()
        .collect();
    let heading = format!(
        "Expansions that work something out ({} of {})",
        worked_out.len(),
        src.match_file.entries.len()
    );
    let file = MatchFile { entries: worked_out, ..Default::default() };
    section(&mut out, &heading, file.to_string_with_banner().ok());
    out
}

/// The name the file is offered under: the word for logs in the person's language, and when.
pub fn suggested_filename(word: &str) -> String {
    format!("Khipu {word} {}.txt", stamp("_"))
}

/// Today and now, `2026-12-02` and `20.41`, joined by `sep`. A colon cannot be in a file name.
fn stamp(sep: &str) -> String {
    let now = crate::datefmt::Now::local();
    format!(
        "{:04}-{:02}-{:02}{sep}{:02}.{:02}",
        now.year, now.month, now.day, now.hour, now.minute
    )
}

fn section(out: &mut String, title: &str, body: Option<String>) {
    out.push_str(&format!("\n===== {title} =====\n"));
    match body {
        Some(body) if !body.trim().is_empty() => {
            out.push_str(body.trim_end());
            out.push('\n');
        }
        Some(_) => out.push_str("(empty)\n"),
        None => out.push_str("(none)\n"),
    }
}

fn read(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The last `limit` bytes of `text`, starting on a whole line.
fn tail(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut start = text.len() - limit;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let rest = &text[start..];
    rest.split_once('\n').map_or(rest, |(_, whole)| whole).to_string()
}

/// "Windows 11 Pro 25H2 (26200.7171)", from where Windows keeps it.
fn windows_version() -> String {
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion")
    else {
        return "Windows ?".to_string();
    };
    let text = |name: &str| key.get_value::<String, _>(name).unwrap_or_default();
    let build = text("CurrentBuild");
    let ubr = key.get_value::<u32, _>("UBR").map(|n| format!(".{n}")).unwrap_or_default();
    // The product name still says "Windows 10" on Windows 11; the build number is what tells.
    let product = text("ProductName");
    let product = if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        product.replace("Windows 10", "Windows 11")
    } else {
        product
    };
    format!("{product} {} ({build}{ubr})", text("DisplayVersion"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::model::SimpleMatch;

    #[test]
    fn native_diagnostics_do_not_contain_user_data() {
        let file = MatchFile::from_str(
            "matches:\n- trigger: PRIVATE_TRIGGER\n  label: PRIVATE_NAME\n  replace: PRIVATE_BODY\n- trigger: PRIVATE_ADVANCED\n  markdown: PRIVATE_VALUE\n"
        ).unwrap();
        let report = native_report(&file, true, 2);
        assert!(report.contains("Paused: true\nExclusions: 2\nExpansions: 2\nDisabled: 0\nUnsupported: 1"));
        assert!(!report.contains("PRIVATE") && !report.contains("espanso"));
    }

    /// Plain texts stay out; anything worked out as it is typed goes in, with espanso's log, the
    /// last error and the settings beside it.
    #[test]
    fn the_report_holds_what_can_fail_and_nothing_plain() {
        let dir = std::env::temp_dir().join(format!("khipu-support-{}", std::process::id()));
        let (config, runtime) = (dir.join("config-root"), dir.join("runtime"));
        std::fs::create_dir_all(config.join("config")).unwrap();
        std::fs::create_dir_all(&runtime).unwrap();
        std::fs::write(config.join("config").join("default.yml"), "show_icon: false\n").unwrap();
        std::fs::write(runtime.join("espanso.log"), "08:32:00 [worker(1)] [INFO] started\n").unwrap();
        std::fs::write(runtime.join(crate::espanso_log::SNAPSHOT), "error during rendering\n").unwrap();

        let mut file = MatchFile::default();
        file.entries.push(MatchEntry::Simple(SimpleMatch {
            trigger: ";secreto".into(),
            replace: "texto personal".into(),
            vars: Vec::new(),
            label: None,
        }));
        file.entries.push(MatchEntry::Simple(SimpleMatch {
            trigger: ";fecha".into(),
            replace: "{{fecha}}".into(),
            vars: vec![crate::yaml::presets::DatePreset::IsoDateOnly.build_var("fecha", crate::i18n::Lang::Es)],
            label: None,
        }));
        let text = report(&Sources {
            espanso_config: &config,
            runtime: &runtime,
            match_file: &file,
            espanso_version: Some("2.4.1"),
            packaged: true,
        });
        let _ = std::fs::remove_dir_all(&dir);

        assert!(text.contains("Espanso 2.4.1"), "{text}");
        assert!(text.contains("error during rendering"), "{text}");
        assert!(text.contains("[INFO] started"), "{text}");
        assert!(text.contains("show_icon: false"), "{text}");
        assert!(text.contains(";fecha"), "{text}");
        assert!(text.contains("(1 of 2)"), "{text}");
        assert!(!text.contains("texto personal"), "{text}");
        assert!(!text.contains(";secreto"), "{text}");
    }

    #[test]
    fn a_long_log_keeps_its_end_from_a_whole_line() {
        let log = "uno\ndós\ntres\n";
        assert_eq!(tail(log, 100), log);
        assert_eq!(tail(log, 7), "tres\n");
        assert_eq!(tail(log, 10), "tres\n");
    }
}
