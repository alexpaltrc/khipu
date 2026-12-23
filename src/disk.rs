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

use std::io::{Error, Result, Write};
use std::path::Path;

/// Puts `contents` in `path`, replacing what was there.
///
/// `Ok(Some(_))` is a file written whose flush Windows refused, which happens on USB sticks and
/// network shares where the write itself was fine: not a reason to throw the change away, and the
/// caller decides whether it is worth saying. When anything else fails, a full disk included, the
/// file is as it was and nothing stays beside it.
pub fn replace(path: &Path, contents: &[u8]) -> Result<Option<Error>> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    let beside = path.with_file_name(name);
    let done = std::fs::File::create(&beside)
        .and_then(|mut file| {
            file.write_all(contents)?;
            Ok(file.sync_all().err())
        }) // Closed here: renaming a file still open can fail with a sharing violation.
        .and_then(|unflushed| std::fs::rename(&beside, path).map(|()| unflushed));
    if done.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    done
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
        assert!(replace(&path, b"one").unwrap().is_none());
        assert!(replace(&path, b"two").unwrap().is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"two");

        // Held open by a program that lets nobody replace it.
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
        assert!(replace(&path, b"three").is_err());
        drop(held);
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
