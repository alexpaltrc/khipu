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
//! It holds versions, totals and the engine's state: never a trigger, a text, a path or anything
//! typed, because a library is the most personal thing on the machine and none of it is needed
//! to tell what went wrong.

use crate::yaml::model::MatchFile;

/// The whole report, plain text.
pub fn report(file: &MatchFile, paused: bool, exclusions: usize) -> String {
    let total = file.entries.len();
    let disabled = file.entries.iter().filter(|e| file.is_off(e.trigger_str())).count();
    let unsupported = file.entries.iter().filter(|e| !crate::typing_watch::supported(e)).count();
    let edition = if crate::install::is_packaged() { "installed" } else { "portable" };
    format!(
        "{} ({edition})\n{}\nWritten {}\nPaused: {paused}\nExclusions: {exclusions}\nExpansions: {total}\nDisabled: {disabled}\nUnsupported: {unsupported}\n{}\n",
        crate::install::version_label(), windows_version(), stamp(" "), crate::typing_watch::report()
    )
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

    #[test]
    fn diagnostics_do_not_contain_user_data() {
        let file = MatchFile::from_str(
            "matches:\n- trigger: PRIVATE_TRIGGER\n  label: PRIVATE_NAME\n  replace: PRIVATE_BODY\n- trigger: PRIVATE_ADVANCED\n  markdown: PRIVATE_VALUE\n"
        ).unwrap();
        let report = report(&file, true, 2);
        assert!(report.contains("Paused: true\nExclusions: 2\nExpansions: 2\nDisabled: 0\nUnsupported: 1\nTyping: matched "));
        assert!(!report.contains("PRIVATE") && !report.to_lowercase().contains("espanso"));
    }
}
