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

//! Preserve one rendering error across Khipu-initiated daemon restarts. Espanso clears its log
//! when a new daemon starts. Keep only the last error and its cause, not a copy of the session log.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

const TAIL_LIMIT: u64 = 64 * 1024;
const ENTRY_LIMIT: usize = 4 * 1024;
pub const SNAPSHOT: &str = "last-render-error.log";
const RENDER_ERROR: &str = "[ERROR] error during rendering:";

/// Espanso 2.4.1 logs each entry as HH:MM:SS [subcommand(pid)] [LEVEL] message.
fn log_message(line: &str) -> Option<&str> {
    let time = line.as_bytes().get(..9)?;
    if time[2] != b':'
        || time[5] != b':'
        || time[8] != b' '
        || ![0, 1, 3, 4, 6, 7]
            .into_iter()
            .all(|i| time[i].is_ascii_digit())
    {
        return None;
    }
    line.get(9..)?
        .strip_prefix('[')?
        .split_once(")] ")
        .map(|(_, entry)| entry)
}

fn latest_render_error(tail: &str) -> Option<String> {
    let mut error = String::new();
    let mut collecting = false;
    for line in tail.lines() {
        if let Some(message) = log_message(line) {
            collecting = message.starts_with(RENDER_ERROR);
            if collecting {
                error.clear();
            }
        }
        if collecting {
            let remaining = ENTRY_LIMIT.saturating_sub(error.len() + 1);
            let mut end = remaining.min(line.len());
            while !line.is_char_boundary(end) {
                end -= 1;
            }
            if remaining > 0 {
                error.push_str(&line[..end]);
                error.push('\n');
            }
        }
    }
    (!error.is_empty()).then_some(error)
}

pub fn preserve_render_error(runtime: &Path) -> io::Result<()> {
    let mut log = match File::open(runtime.join("espanso.log")) {
        Ok(log) => log,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };
    let offset = log.metadata()?.len().saturating_sub(TAIL_LIMIT);
    log.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    log.take(TAIL_LIMIT).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    // A seek into the tail can land in the middle of a record.
    let tail = if offset == 0 {
        &text
    } else {
        text.split_once('\n').map_or("", |(_, rest)| rest)
    };
    if let Some(error) = latest_render_error(tail) {
        let snapshot = runtime.join(SNAPSHOT);
        let temporary = snapshot.with_extension("log.tmp");
        fs::write(&temporary, error)?;
        fs::rename(temporary, snapshot)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_latest_render_error_and_its_cause() {
        let log = concat!(
            "08:30:00 [worker(1)] [ERROR] error during rendering: older\n",
            "08:31:00 [worker(1)] [INFO] text unrelated to the failure\n",
            "08:32:00 [worker(1)] [ERROR] error during rendering: rendering error\n\n",
            "Caused by:\n    clipboard provider returned error\n",
            "08:33:00 [daemon(2)] [INFO] unrelated\n",
        );
        let error = latest_render_error(log).unwrap();
        assert_eq!(
            error,
            "08:32:00 [worker(1)] [ERROR] error during rendering: rendering error\n\nCaused by:\n    clipboard provider returned error\n"
        );
    }

    #[test]
    fn ordinary_log_entries_do_not_create_a_snapshot() {
        assert_eq!(
            latest_render_error("08:32:00 [worker(1)] [INFO] error during rendering: sample"),
            None
        );
    }

    #[test]
    fn caps_the_snapshot_without_splitting_a_character() {
        let error = latest_render_error(&format!(
            "08:32:00 [worker(1)] [ERROR] error during rendering: {}",
            "ñ".repeat(ENTRY_LIMIT),
        ))
        .unwrap();
        assert!(error.len() <= ENTRY_LIMIT);
        assert!(error.ends_with("ñ\n"));
    }

    #[test]
    fn healthy_restarts_do_not_erase_the_last_snapshot() {
        let runtime =
            std::env::temp_dir().join(format!("khipu-render-log-test-{}", std::process::id()));
        fs::create_dir_all(&runtime).unwrap();
        let log = runtime.join("espanso.log");
        let snapshot = runtime.join(SNAPSHOT);
        let failure = "08:32:00 [worker(1)] [ERROR] error during rendering: failed\n";
        fs::write(
            &log,
            format!("{}\n{failure}", "x".repeat(TAIL_LIMIT as usize)),
        )
        .unwrap();
        preserve_render_error(&runtime).unwrap();
        assert_eq!(fs::read_to_string(&snapshot).unwrap(), failure);
        fs::write(&log, "08:33:00 [worker(2)] [INFO] ready\n").unwrap();
        preserve_render_error(&runtime).unwrap();
        assert_eq!(fs::read_to_string(&snapshot).unwrap(), failure);
        let later = "08:34:00 [worker(2)] [ERROR] error during rendering: another failure\n";
        fs::write(&log, later).unwrap();
        preserve_render_error(&runtime).unwrap();
        assert_eq!(fs::read_to_string(&snapshot).unwrap(), later);
        fs::remove_dir_all(runtime).unwrap();
    }
}
