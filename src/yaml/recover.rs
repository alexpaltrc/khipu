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

//! Opening the library at startup, and going back to the last healthy backup when a file of it is
//! damaged: cut short, emptied, or not YAML any more.
//!
//! Only damage is repaired. A file that is missing, or that another program holds, is very probably
//! fine, and is reported as [`super::io::load`] reports it.
//!
//! A backup is the whole library as it was, so it is put back whole: mixing one file of today with
//! another of yesterday could lose an expansion that was between the two. What was there is copied
//! beside it first, under another name that no rotation knows.
//!
//! **Not here:** taking the backups and rotating them (`io.rs`).

use super::io::{self, Empty, LoadError};
use super::model::{LIBRARY_FILE, MatchFile, OFF_FILE};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The library, and the moment of the backup it came from if its own files were damaged.
#[derive(Debug)]
pub struct Opened {
    pub library: MatchFile,
    pub restored: Option<SystemTime>,
}

/// Loads the library at `path`, from the newest healthy backup if it is damaged. Without one,
/// nothing is touched and the damage is reported.
pub fn open(path: &Path, backups_dir: &Path) -> Result<Opened, LoadError> {
    match io::load(path) {
        Ok(library) => Ok(Opened { library, restored: None }),
        Err(LoadError::Damaged) => match newest_healthy(backups_dir) {
            Some((copy, library)) => {
                put_back(path, &copy).map_err(LoadError::Io)?;
                Ok(Opened { library, restored: Some(copy.taken) })
            }
            None => io::load_files(path, Some(&io::off_path(path)), Empty::IsNoExpansions).map(|library| Opened { library, restored: None }),
        },
        Err(other) => Err(other),
    }
}

struct Copy {
    taken: SystemTime,
    base: PathBuf,
    off: Option<PathBuf>,
}

/// By the moment in its name and not by its date on disk, which carrying the folder to another
/// computer changes.
fn newest_healthy(backups_dir: &Path) -> Option<(Copy, MatchFile)> {
    let mut found: Vec<_> = std::fs::read_dir(backups_dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let files = io::backup_contents(&entry)?;
            let name = entry.file_name().into_string().ok()?;
            let (stamp, turn) = name.split_once('-').unwrap_or((&name, "1"));
            let order = (stamp.parse::<u64>().ok()?, turn.parse::<u64>().ok()?);
            // The second name of each is the one it had until 0.0.11.
            let named = |names: [&str; 2]| files.iter().find(|file| names.iter().any(|name| file.ends_with(name))).cloned();
            let taken = UNIX_EPOCH.checked_add(Duration::from_secs(order.0))?;
            Some((order, Copy { taken, base: named([LIBRARY_FILE, "base.yml"])?, off: named([OFF_FILE, "_disabled.yml"]) }))
        })
        .collect();
    found.sort_by_key(|(order, _)| std::cmp::Reverse(*order));
    found.into_iter().find_map(|(_, copy)| {
        let library = io::load_files(&copy.base, copy.off.as_deref(), Empty::IsDamage).ok()?;
        Some((copy, library))
    })
}

/// Copies what is there aside, then replaces it. The damaged file goes last: cut off halfway, the
/// next start finds the damage again and starts over.
fn put_back(path: &Path, copy: &Copy) -> std::io::Result<()> {
    let off_path = io::off_path(path);
    let mut files = [(path, Some(copy.base.as_path())), (off_path.as_path(), copy.off.as_deref())];
    let mut contents = Vec::new();
    for (_, source) in &files {
        contents.push(source.map(std::fs::read).transpose()?);
    }
    set_aside(&files.map(|(live, _)| live))?;
    if matches!(io::read(path, Empty::IsDamage), Err(LoadError::Damaged)) {
        files.reverse();
        contents.reverse();
    }
    for ((live, _), contents) in files.iter().zip(contents) {
        match contents {
            Some(contents) => {
                crate::disk::replace(live, &contents)?;
            }
            None => match std::fs::remove_file(live) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
                _ => {}
            },
        }
    }
    Ok(())
}

/// All of `files` or none of them. Never over another one set aside before.
fn set_aside(files: &[&Path]) -> std::io::Result<()> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut made: Vec<PathBuf> = Vec::new();
    let copied = files.iter().try_for_each(|live| {
        let contents = match std::fs::read(live) {
            Ok(contents) => contents,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        let mut stamp = now;
        let (mut file, name) = loop {
            let name = live.with_extension(format!("yml.{stamp}.bad"));
            match std::fs::File::create_new(&name) {
                Ok(file) => break (file, name),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => stamp += 1,
                Err(e) => return Err(e),
            }
        };
        made.push(name);
        file.write_all(&contents)?;
        // Refused on some USB sticks and network shares, where the copy is fine.
        let _ = file.sync_all();
        Ok(())
    });
    if copied.is_err() {
        for copy in made {
            let _ = std::fs::remove_file(copy);
        }
    }
    copied
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAMAGED: &str = "matches:\n- trigger: ';a\n  repl";

    fn library(trigger: &str) -> String {
        format!("matches:\n- trigger: '{trigger}'\n  replace: hola\n")
    }

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("khipu-test-recover-{name}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("backups")).unwrap();
            std::fs::create_dir_all(dir.join("library")).unwrap();
            Self(dir)
        }

        fn live(&self, file: &str) -> PathBuf {
            self.0.join("library").join(file)
        }

        fn backup(&self, stamp: &str, files: &[(&str, &str)]) {
            let dir = self.0.join("backups").join(stamp);
            std::fs::create_dir_all(&dir).unwrap();
            for (name, text) in files {
                std::fs::write(dir.join(name), text).unwrap();
            }
        }

        fn open(&self) -> Result<Opened, LoadError> {
            open(&self.live(LIBRARY_FILE), &self.0.join("backups"))
        }

        /// What was set aside, by the file it was.
        fn aside(&self) -> Vec<(String, Vec<u8>)> {
            let mut kept: Vec<_> = std::fs::read_dir(self.0.join("library"))
                .unwrap()
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|ext| ext == "bad"))
                .map(|e| (e.file_name().to_string_lossy().split('.').next().unwrap().to_owned(), std::fs::read(e.path()).unwrap()))
                .collect();
            kept.sort();
            kept
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn triggers(opened: &Opened) -> Vec<&str> {
        opened.library.entries.iter().map(|e| e.trigger_str()).collect()
    }

    fn at(seconds: u64) -> Option<SystemTime> {
        Some(UNIX_EPOCH + Duration::from_secs(seconds))
    }

    #[test]
    fn a_damaged_library_goes_back_to_its_newest_backup() {
        // Cut short, emptied, filled with nothing by the power going, and not text at all.
        for (n, damage) in [DAMAGED.as_bytes(), b"", b"\0\0\0\0", b"matches:\n- \xFF\xFE"].into_iter().enumerate() {
            let home = Home::new(&format!("damage-{n}"));
            std::fs::write(home.live(LIBRARY_FILE), damage).unwrap();
            // Two in one second, and numbers that text would order the other way round.
            home.backup("900", &[(LIBRARY_FILE, &library(";older"))]);
            home.backup("1000", &[(LIBRARY_FILE, &library(";old"))]);
            home.backup("1000-2", &[(LIBRARY_FILE, &library(";last"))]);
            let opened = home.open().unwrap();
            assert_eq!((triggers(&opened), opened.restored), (vec![";last"], at(1000)), "{n}");
            assert_eq!(home.aside(), [("expansions".to_owned(), damage.to_vec())], "{n}");
            // From here on it is an ordinary library.
            let again = home.open().unwrap();
            assert_eq!((triggers(&again), again.restored), (vec![";last"], None), "{n}");
        }
    }

    #[test]
    fn a_damaged_backup_is_passed_over() {
        let home = Home::new("backup-damaged");
        std::fs::write(home.live(LIBRARY_FILE), DAMAGED).unwrap();
        home.backup("100", &[("base.yml", &library(";old"))]);
        home.backup("200", &[(LIBRARY_FILE, &library(";half")), (OFF_FILE, DAMAGED)]);
        home.backup("300", &[(LIBRARY_FILE, "")]);
        home.backup("400", &[(LIBRARY_FILE, DAMAGED)]);
        home.backup("500.partial", &[(LIBRARY_FILE, &library(";unfinished"))]);
        let opened = home.open().unwrap();
        assert_eq!((triggers(&opened), opened.restored), (vec![";old"], at(100)));
    }

    /// The file of what is switched off counts the same, and the library comes back as one.
    #[test]
    fn a_damaged_file_of_switched_off_expansions_brings_the_library_back_whole() {
        let home = Home::new("off");
        std::fs::write(home.live(LIBRARY_FILE), library(";today")).unwrap();
        std::fs::write(home.live(OFF_FILE), DAMAGED).unwrap();
        home.backup("100", &[(LIBRARY_FILE, &library(";on")), (OFF_FILE, &library(";off"))]);
        let opened = home.open().unwrap();
        assert_eq!(triggers(&opened), [";on", ";off"]);
        assert!(opened.library.off.contains(";off"));
        let kept = [("expansions".to_owned(), library(";today").into_bytes()), ("expansions-off".to_owned(), DAMAGED.into())];
        assert_eq!(home.aside(), kept);

        // A backup from before anything was switched off leaves nothing switched off.
        std::fs::write(home.live(OFF_FILE), DAMAGED).unwrap();
        home.backup("200", &[(LIBRARY_FILE, &library(";alone"))]);
        assert_eq!(triggers(&home.open().unwrap()), [";alone"]);
        assert!(!home.live(OFF_FILE).exists());
        assert_eq!(home.aside().len(), 4, "what was set aside before is still there");
    }

    #[test]
    fn without_a_healthy_backup_nothing_is_touched() {
        let home = Home::new("no-backups");
        std::fs::write(home.live(LIBRARY_FILE), DAMAGED).unwrap();
        assert!(matches!(home.open(), Err(LoadError::Damaged)));
        home.backup("100", &[(LIBRARY_FILE, DAMAGED)]);
        assert!(matches!(home.open(), Err(LoadError::Damaged)));
        assert_eq!(std::fs::read(home.live(LIBRARY_FILE)).unwrap(), DAMAGED.as_bytes());
        assert!(home.aside().is_empty());

        // Empty, there is nothing to protect.
        std::fs::write(home.live(LIBRARY_FILE), "").unwrap();
        assert!(home.open().unwrap().library.entries.is_empty());
        std::fs::write(home.live(OFF_FILE), DAMAGED).unwrap();
        assert!(matches!(home.open(), Err(LoadError::Damaged)));
    }

    /// Missing or in use is not damaged, and a library that cannot be replaced stays as it is.
    #[test]
    fn a_file_that_is_held_is_left_alone() {
        use std::os::windows::fs::OpenOptionsExt;
        let home = Home::new("held");
        home.backup("100", &[(LIBRARY_FILE, &library(";old"))]);
        assert!(matches!(home.open(), Err(LoadError::Io(e)) if e.kind() == ErrorKind::NotFound));

        let hold = |sharing| std::fs::OpenOptions::new().read(true).share_mode(sharing).open(home.live(LIBRARY_FILE)).unwrap();
        std::fs::write(home.live(LIBRARY_FILE), library(";today")).unwrap();
        let held = hold(0);
        assert!(matches!(home.open(), Err(LoadError::Io(_))));
        drop(held);
        assert_eq!(triggers(&home.open().unwrap()), [";today"]);

        std::fs::write(home.live(LIBRARY_FILE), DAMAGED).unwrap();
        let held = hold(1);
        assert!(matches!(home.open(), Err(LoadError::Io(_))));
        drop(held);
        assert_eq!(std::fs::read(home.live(LIBRARY_FILE)).unwrap(), DAMAGED.as_bytes());
        assert_eq!(triggers(&home.open().unwrap()), [";old"]);
    }

    /// The rotation of twenty backups does not know the names of what was set aside.
    #[test]
    fn saving_many_times_keeps_what_was_set_aside() {
        let home = Home::new("rotation");
        std::fs::write(home.live(LIBRARY_FILE), DAMAGED).unwrap();
        home.backup("100", &[(LIBRARY_FILE, &library(";old"))]);
        let opened = home.open().unwrap();
        for _ in 0..25 {
            io::save(&home.live(LIBRARY_FILE), &opened.library, &home.0.join("backups")).unwrap();
        }
        assert_eq!(home.aside(), [("expansions".to_owned(), DAMAGED.into())]);
    }
}
