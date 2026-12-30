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

//! Replacing a file whole or not at all. Every file of the user's that Khipu writes over goes
//! through [`replace`]: the library, its settings and an export.
//!
//! `fs::write` empties the live file first and fills it afterwards, so a crash or the power going
//! leaves an empty one behind. Here the new contents are written beside it, flushed, and renamed
//! over the top, so there is only ever the old file or the new one. The rename makes it safe
//! against whatever opens the file mid-write (an editor, a sync client, an antivirus); the flush,
//! against the power, since NTFS journals the directory entry and not the contents.

use std::io::{Error, ErrorKind, Result, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Puts `contents` in `path`, replacing what was there.
///
/// `Ok(Some(_))` is a file written whose flush Windows refused, which happens on USB sticks and
/// network shares where the write itself was fine: not a reason to throw the change away, and the
/// caller decides whether it is worth saying. When anything else fails, a full disk included, the
/// file is as it was and nothing stays beside it.
pub fn replace(path: &Path, contents: &[u8]) -> Result<Option<Error>> {
    // A neighbour called "export.yml.tmp" may belong to the user. Reserve our own
    // short name beside the destination, even for two simultaneous saves.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    for _ in 0..64 {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let beside = path.with_file_name(format!(".khipu-{}-{id}.tmp", std::process::id()));
        if beside.as_os_str().eq_ignore_ascii_case(path.as_os_str()) {
            continue;
        }
        let mut file = match std::fs::File::create_new(&beside) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let written = (|| {
            file.write_all(contents)?;
            Ok(file.sync_all().err())
        })();
        drop(file);
        let done = written.and_then(|unflushed| rename(&beside, path).map(|()| unflushed));
        if done.is_err() {
            let _ = std::fs::remove_file(&beside);
        }
        return done;
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// Renames, waiting out whatever holds the file for a moment.
///
/// A scanner, an indexer or a sync client opens what has just been written, and while it does
/// Windows refuses to rename the file, or the folder it is in. That is over in milliseconds, so a
/// few more tries, a third of a second in all, tell it from a file that really cannot be replaced.
pub fn rename(from: &Path, to: &Path) -> Result<()> {
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
    let mut wait = 10;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if wait <= 160
                && [ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION]
                    .iter().any(|code| e.raw_os_error() == Some(code.0 as i32)) =>
            {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                wait *= 2;
            }
            done => return done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_write_leaves_the_file_and_nothing_beside_it() {
        let dir = std::env::temp_dir().join("khipu-test-disk");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("library.yml");
        let neighbour = dir.join("library.yml.tmp");
        std::fs::write(&neighbour, b"unrelated").unwrap();
        assert!(replace(&path, b"one").unwrap().is_none());
        assert!(replace(&path, b"two").unwrap().is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"two");

        // Held open by a program that lets nobody replace it.
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
        assert!(replace(&path, b"three").is_err());
        drop(held);
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        assert_eq!(std::fs::read(&neighbour).unwrap(), b"unrelated");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_held_for_a_moment_is_waited_for() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("khipu-test-disk-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("new")).unwrap();
        let path = dir.join("library.yml");
        std::fs::write(&path, b"one").unwrap();
        std::fs::write(dir.join("new").join("copy.yml"), b"copy").unwrap();
        // What a scanner or an indexer does to a file it has just seen written.
        let hold = |path: std::path::PathBuf| {
            let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(path).unwrap();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(60));
                drop(held);
            })
        };
        let scanner = hold(path.clone());
        let replaced = replace(&path, b"two");
        scanner.join().unwrap();
        let scanner = hold(dir.join("new").join("copy.yml"));
        let renamed = rename(&dir.join("new"), &dir.join("published"));
        scanner.join().unwrap();
        assert!(replaced.is_ok() && renamed.is_ok(), "{replaced:?} {renamed:?}");
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        assert_eq!(std::fs::read(dir.join("published").join("copy.yml")).unwrap(), b"copy");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
