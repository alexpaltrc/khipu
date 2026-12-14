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

//! Where everything lives: beside the executable, or in the app's own corner of the user profile.
//!
//! One binary, two ways of being on a machine. **Portable**: unzipped anywhere, and everything the
//! user owns sits in the folder beside the executable. **Installed**, as an MSIX package (the
//! Microsoft Store, or Khipu Dev): Windows puts the executable in a folder nobody may write to,
//! replaces that folder whole on every update, and deletes it on uninstall. So the user's files go
//! to the package's `LocalState` folder instead, which Windows keeps across updates.
//!
//! The invariant: **every path in the program comes from [`Layout`]**, and the two layouts differ
//! only in where `data` is. Below `data` the shape is the same in both.
//!
//! Everything Khipu owns is under `.khipu/`: the library in `library/` (`expansions.yml`, and
//! `expansions-off.yml` for the ones switched off), `settings.json`, `backups/`.
//!
//! ## Coming from 0.0.11
//!
//! Until 0.0.11 Khipu shipped a separate expansion engine, and the library lived in that engine's
//! folder, `.espanso/match/` (`base.yml`, `_disabled.yml`). On its first start this version
//! [`prepare`](Layout::prepare)s two things, in this order, and starts only once both are whole:
//!
//! 1. A byte-for-byte copy of those two files and `settings.json` in `.khipu/before-native-v1`,
//!    outside the rotation of ordinary backups.
//! 2. The library moved in: the two files copied into `.khipu/library/`, checked, and published
//!    all at once by renaming a finished folder, so a half-moved library never exists.
//!
//! `.espanso/` itself is not touched — not read again, not changed, not deleted — so 0.0.11 still
//! opens it as it was the moment the library moved. Those paths are named only here
//! ([`LEGACY_ROOT`]); nothing else in the program knows them.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::core::PWSTR;
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;

/// The portable copy's subfolder for everything that is not the executable, named the way Windows
/// names such a folder, so a person who has never seen this program reads it as "not for me".
pub const RESOURCES_DIR: &str = "Program Files";

/// Where 0.0.11 kept the library, read once to move it in. See the module notes.
const LEGACY_ROOT: &str = ".espanso";
const LEGACY_BASE: &str = "base.yml";
const LEGACY_OFF: &str = "_disabled.yml";

/// The library's own folder inside `.khipu`, and its file.
const LIBRARY_DIR: &str = "library";
const LIBRARY_FILE: &str = "expansions.yml";

/// Where the untouched copy taken before the first run of this engine goes, inside `.khipu`.
pub const BEFORE_NATIVE: &str = "before-native-v1";

pub struct Layout {
    /// Where `.khipu` is (and `.espanso`, on a copy that was 0.0.11). Always writable.
    pub data: PathBuf,
    /// Set when running from an MSIX package.
    pub packaged: bool,
}

impl Layout {
    /// `expansions.yml`, the user's expansions.
    pub fn library(&self) -> PathBuf {
        self.library_dir().join(LIBRARY_FILE)
    }

    /// The folder the library lives in.
    pub fn library_dir(&self) -> PathBuf {
        self.manager_dir().join(LIBRARY_DIR)
    }

    /// The folder 0.0.11 kept its library in, which may hold other expansion files it loaded.
    pub fn legacy_library_dir(&self) -> PathBuf {
        self.data.join(LEGACY_ROOT).join("match")
    }

    pub fn manager_dir(&self) -> PathBuf {
        self.data.join(".khipu")
    }

    /// Expansion files in 0.0.11's library folder that were not moved in, as paths relative to that
    /// folder, sorted.
    ///
    /// The engine before 0.0.12 loaded every `.yml` in that folder and below it, so a file someone
    /// added there by hand expanded even though the list never showed it. Only `base.yml` and its
    /// switched-off file are moved in; the rest are left exactly as they are and named once, so
    /// nobody loses an expansion without being told. A name starting with an underscore was never
    /// loaded by anyone and is not counted.
    pub fn unread_libraries(&self) -> Vec<String> {
        fn walk(dir: &Path, root: &Path, found: &mut Vec<String>) {
            let Ok(entries) = std::fs::read_dir(dir) else { return };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('_') {
                    continue;
                }
                if path.is_dir() {
                    walk(&path, root, found);
                } else {
                    let yaml = name.ends_with(".yml") || name.ends_with(".yaml");
                    let library = path.parent() == Some(root) && name == LEGACY_BASE;
                    if yaml && !library && let Ok(relative) = path.strip_prefix(root) {
                        found.push(relative.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
        let root = self.legacy_library_dir();
        let mut found = Vec::new();
        walk(&root, &root, &mut found);
        found.sort();
        found
    }

    /// Keeps a copy of 0.0.11's library as it was left, moves the library in, then makes sure
    /// there is a library to open. Runs on every start, before settings are read; doing nothing
    /// when both are already done.
    ///
    /// A library that has gone missing since the copy was taken is an error rather than a fresh
    /// start: an empty list saved over it would read as if every expansion had been deleted, and
    /// the copy is right there to recover them from.
    pub fn prepare(&self) -> std::io::Result<()> {
        use std::io::{ErrorKind, Write};
        let manager = self.manager_dir();
        let snapshot = manager.join(BEFORE_NATIVE);
        let legacy = self.legacy_library_dir();
        let (old_base, old_off) = (legacy.join(LEGACY_BASE), legacy.join(LEGACY_OFF));
        preserve_originals(&snapshot, &[
            (&old_base, LEGACY_BASE), (&old_off, LEGACY_OFF), (&manager.join("settings.json"), "settings.json"),
        ])?;
        let vanished = |has_base: bool, has_off: bool| -> std::io::Result<bool> {
            Ok(!has_base && (snapshot.join(LEGACY_BASE).try_exists()?
                || (!has_off && snapshot.join(LEGACY_OFF).try_exists()?)))
        };
        let folder = self.library_dir();
        if !folder.try_exists()? {
            if vanished(old_base.try_exists()?, old_off.try_exists()?)? {
                return Err(ErrorKind::NotFound.into());
            }
            publish_set(&folder, &[
                (&old_base, LIBRARY_FILE), (&old_off, crate::yaml::model::OFF_FILE),
            ], false)?;
        }
        let base = self.library();
        let has_base = base.try_exists()?;
        let has_disabled = crate::yaml::io::off_path(&base).try_exists()?;
        if vanished(has_base, has_disabled)? {
            return Err(ErrorKind::NotFound.into());
        }
        if has_base || has_disabled {
            return Ok(());
        }
        match std::fs::File::create_new(&base) {
            Ok(mut file) => {
                file.write_all(b"matches: []\n")?;
                file.sync_all()
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// The recovery copy: published once, with a `complete` marker, and never touched again.
fn preserve_originals(destination: &Path, inputs: &[(&Path, &str)]) -> std::io::Result<()> {
    if destination.join("complete").is_file() {
        return Ok(());
    }
    if destination.try_exists()? {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    publish_set(destination, inputs, true)
}

/// Copies each existing input under its new name into a sibling folder, checks every byte against
/// the source, and publishes the folder by renaming it into place. No serialization, no command
/// execution, and no partial copy is ever accepted as complete.
fn publish_set(destination: &Path, inputs: &[(&Path, &str)], marker: bool) -> std::io::Result<()> {
    use std::fs;
    use std::io::{Error, Write};
    let manager = destination.parent().ok_or_else(|| Error::other("Missing settings directory"))?;
    fs::create_dir_all(manager)?;
    let staging = manager.join(format!(".upgrade-{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    fs::create_dir(&staging)?;
    let publish = || -> std::io::Result<()> {
        for &(path, name) in inputs {
            if !path.try_exists()? {
                continue;
            }
            let copy = staging.join(name);
            let original = fs::read(path)?;
            let mut out = fs::File::create_new(&copy)?;
            out.write_all(&original)?;
            out.sync_all()?;
            drop(out);
        }
        // The originals must still agree as a set, including missing files.
        for &(path, name) in inputs {
            let copy = staging.join(name);
            if copy.try_exists()? != path.try_exists()? || (copy.try_exists()? && fs::read(copy)? != fs::read(path)?) {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
        }
        if marker {
            fs::File::create_new(staging.join("complete"))?.sync_all()?;
        }
        fs::rename(&staging, destination)
    };
    let result = publish();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

/// The folder every other path in this program is derived from, in the portable layout.
///
/// Three shapes have to work. The tidy one keeps everything except the executable inside
/// [`RESOURCES_DIR`], so unzipping produces exactly one thing to double-click. The old one — still
/// on other people's machines — has the executable sitting beside `.espanso` and `.khipu`, and the
/// documented way to update it is "replace only `Khipu.exe`". A new binary dropped there has to
/// find the library beside itself. And a fresh folder, with nothing yet, gets the tidy shape.
///
/// The old flat shape wins whenever its library is there, because being wrong does not fail
/// loudly: it would open a subfolder with no expansions in it and offer to start an empty list.
fn resolve_base_dir(exe_dir: PathBuf) -> PathBuf {
    let nested = exe_dir.join(RESOURCES_DIR);
    let holds_library = |dir: &Path| dir.join(LEGACY_ROOT).is_dir() || dir.join(".khipu").is_dir();
    if holds_library(&nested) {
        nested
    } else if holds_library(&exe_dir) {
        exe_dir
    } else {
        nested
    }
}

pub fn resolve(exe_path: &Path) -> Layout {
    match package_family_name() {
        Some(family) => Layout { data: local_state(family), packaged: true },
        None => {
            let exe_dir = exe_path
                .parent()
                .expect("the executable should have a containing folder")
                .to_path_buf();
            Layout { data: resolve_base_dir(exe_dir), packaged: false }
        }
    }
}

/// The package family this copy was installed as, if it was.
pub fn package_family() -> Option<&'static str> {
    package_family_name()
}

/// Whether this process was started from an MSIX package. Asked once; it cannot change.
pub fn is_packaged() -> bool {
    package_family_name().is_some()
}

/// Whether this is Khipu Dev, the package every change reaches before a release. It wears «Dev»
/// on its icon and in its title so it is never taken for the Store's copy.
pub fn is_dev() -> bool {
    package_family_name().is_some_and(|family| family.starts_with("AlexPalacios.Khipu.Dev_"))
}

/// The name on this copy's windows and dialogs.
pub fn app_name() -> &'static str {
    if is_dev() { "Khipu Dev" } else { "Khipu" }
}

pub fn version_label() -> &'static str {
    static LABEL: OnceLock<String> = OnceLock::new();
    LABEL.get_or_init(|| {
        if is_dev() {
            if let Ok(v) = windows::ApplicationModel::Package::Current()
                .and_then(|package| package.Id()).and_then(|id| id.Version())
            {
                return format!("Khipu Dev {}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision);
            }
        }
        format!("{} {}", app_name(), env!("CARGO_PKG_VERSION"))
    })
}

fn package_family_name() -> Option<&'static str> {
    static FAMILY: OnceLock<Option<String>> = OnceLock::new();
    FAMILY
        .get_or_init(|| {
            // Two calls, the usual way: the first asks how long the name is. An unpackaged process
            // gets APPMODEL_ERROR_NO_PACKAGE instead, which is the answer "portable".
            let mut len = 0u32;
            if unsafe { GetCurrentPackageFamilyName(&mut len, None) } != ERROR_INSUFFICIENT_BUFFER {
                return None;
            }
            let mut buf = vec![0u16; len as usize];
            if unsafe { GetCurrentPackageFamilyName(&mut len, Some(PWSTR(buf.as_mut_ptr()))) }
                != ERROR_SUCCESS
            {
                return None;
            }
            // `len` counts the terminating zero.
            Some(String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1)]))
        })
        .as_deref()
}

/// `%LOCALAPPDATA%\Packages\<family>\LocalState`: the folder Windows gives every package for its
/// own files, kept across updates and removed on uninstall. Not `%APPDATA%`: a packaged process
/// writing there is silently redirected into a private copy, so the path would lie about where the
/// files really are.
fn local_state(family: &str) -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| {
        let profile = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
        profile.join("AppData").join("Local")
    });
    local.join("Packages").join(family).join("LocalState")
}

/// Was this run started by Windows at login, through the package's startup task?
///
/// The portable copy learns this from `--tray`, which it writes into its own Run entry. A startup
/// task cannot carry arguments, so the installed copy has to ask how it was activated.
pub fn launched_at_login() -> bool {
    if !is_packaged() {
        return false;
    }
    use windows::ApplicationModel::Activation::ActivationKind;
    windows::ApplicationModel::AppInstance::GetActivatedEventArgs()
        .and_then(|args| args.Kind())
        .is_ok_and(|kind| kind == ActivationKind::StartupTask)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("khipu-basedir-test-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn upgrade_keeps_the_actual_library_and_recovery_set_across_backup_rotation() {
        use crate::{settings::SettingsStore, yaml::{io, model::MatchEntry}};
        use std::fs;
        let layout = Layout { data: scratch("upgrade-v1"), packaged: false };
        let folder = layout.legacy_library_dir();
        let manager = layout.manager_dir();
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(&manager).unwrap();
        let path = folder.join("base.yml");
        let base = r#"# original
matches:
- trigger: ';a'
  replace: "Línea uno\r\n\r\nLínea dos"
- trigger: ';b'
  replace: '{{khipu}}'
  label: Demo
  vars:
  - name: khipu
    type: script
    params:
      args: ['%CONFIG%\khipu-form.cmd', '3b62']
      trim: false
      template: '{{day}} [[name]] [[size]]'
      date: {name: day, format: '%Y-%m-%d'}
      fields:
        name: {type: text, multiline: true}
        size: {type: choice, values: [Small, Large], default: Small}
- trigger: ';x'
  replace: '{{x}}'
  vars: [{name: x, type: shell, params: {cmd: 'never-run'}}]
- trigger: ';y'
  markdown: '**demo**'
"#;
        let disabled = r#"matches:
- trigger: ';c'
  replace: '{{day}}'
  vars: [{name: day, type: date, params: {format: '%Y-%m-%d'}}]
"#;
        let settings = r#"{"folders":["Empty"],"folder_by_trigger":{";b":"Demo",";c":"Demo"},"favorites":[";b",";c"]}"#;
        let originals = [(path.clone(), base), (folder.join("_disabled.yml"), disabled),
            (manager.join("settings.json"), settings)];
        for (file, contents) in &originals { fs::write(file, contents).unwrap(); }
        layout.prepare().unwrap();
        for (file, contents) in &originals { assert_eq!(fs::read(file).unwrap(), contents.as_bytes()); }
        // Moved in byte for byte; the old folder is left as 0.0.11 will want it.
        let path = layout.library();
        assert_eq!(fs::read(&path).unwrap(), base.as_bytes());
        assert_eq!(fs::read(io::off_path(&path)).unwrap(), disabled.as_bytes());
        let mut library = io::load(&path).unwrap();
        let store = SettingsStore::new(&manager);
        let (mut preferences, issue) = store.load();
        assert!(issue.is_none());
        assert_eq!(library.entries.len(), 5);
        assert!(library.is_off(";c"));
        use crate::transfer::{ImportIssue, library_issues};
        let issues = library_issues(&library);
        assert_eq!(issues, [
            (3, ";x".into(), ImportIssue::Command),
            (4, ";y".into(), ImportIssue::Format),
        ]);
        let MatchEntry::Simple(q) = &library.entries[1] else { panic!() };
        let spec = crate::native_insert::form(q).unwrap();
        let MatchEntry::Simple(a) = &library.entries[0] else { panic!() };
        assert_eq!(a.literal_text().as_deref(), Some("Línea uno\n\nLínea dos"));
        preferences.set_favorite(";a", true);
        store.save(&preferences).unwrap();
        for n in 0..23 {
            let MatchEntry::Simple(a) = &mut library.entries[0] else { panic!() };
            a.replace = format!("Edit {n}");
            io::save(&path, &library, &manager.join("backups")).unwrap();
        }
        layout.prepare().unwrap();
        let reopened = io::load(&path).unwrap();
        assert_eq!(library_issues(&reopened), issues);
        let MatchEntry::Simple(q) = &reopened.entries[1] else { panic!() };
        assert_eq!(crate::native_insert::form(q), Some(spec));
        assert_eq!(q.label.as_deref(), Some("Demo"));
        let MatchEntry::Simple(day) = &reopened.entries[4] else { panic!() };
        assert!(reopened.is_off(";c") && day.literal_text().is_some());
        let (saved, issue) = store.load();
        assert!(issue.is_none() && saved.folders.contains("Empty"));
        for trigger in [";b", ";c"] {
            assert!(saved.is_favorite(trigger));
            assert_eq!(saved.folder_of(trigger), Some("Demo"));
        }
        assert!(saved.is_favorite(";a"));
        let snapshot = manager.join("before-native-v1");
        for (file, contents) in originals {
            assert_eq!(fs::read(snapshot.join(file.file_name().unwrap())).unwrap(), contents.as_bytes());
            // Not one byte of 0.0.11's folder changed through all those saves.
            assert_eq!(fs::read(&file).unwrap_or_default() == contents.as_bytes(), !file.ends_with("settings.json"));
        }
        assert_eq!(fs::read_dir(manager.join("backups")).unwrap().count(), 20);
        fs::remove_dir_all(layout.data).unwrap();
    }

    /// A library and preferences as 0.0.11 wrote them, frozen here rather than produced by today's
    /// writer: every shape it could save is typed after the upgrade, and every preference survives.
    #[test]
    fn every_shape_0_0_11_wrote_is_typed_after_the_upgrade() {
        use crate::{settings::SettingsStore, typing_watch::supported, yaml::{io, model::MatchEntry}};
        use std::fs;
        let layout = Layout { data: scratch("upgrade-0011"), packaged: true };
        let folder = layout.legacy_library_dir();
        let manager = layout.manager_dir();
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(&manager).unwrap();
        let mut base = String::from(r#"# Managed by Khipu — you can still edit this file by hand;
# Khipu preserves any match it cannot show in its interface.

matches:
- trigger: ;hola
  replace: Hola, ¿cómo estás?
- trigger: ;café☕
  replace: "¡Listo! 👋 ñandú\r\n\r\nSegunda línea"
  label: Saludo largo
- trigger: ;iso
  replace: '{{fecha}}'
  vars: [{name: fecha, type: date, params: {format: '%Y-%m-%d'}}]
- trigger: ;utc
  replace: '{{fecha}}'
  vars: [{name: fecha, type: date, params: {format: '%Y-%m-%dT%H:%M:%SZ', tz: UTC}}]
- trigger: ;en
  replace: 'Today is {{fecha}}.'
  vars: [{name: fecha, type: date, params: {format: '%B %-d, %Y', locale: en-US}}]
- trigger: ;es
  replace: 'Lima, {{fecha}}'
  vars: [{name: fecha, type: date, params: {format: '%-d %B %Y', locale: es-ES}}]
- trigger: ;fil
  replace: '{{fecha}}'
  vars: [{name: fecha, type: date, params: {format: '%-d %B %Y', locale: fil-PH}}]
- trigger: ;hi
  replace: '{{fecha}}'
  vars: [{name: fecha, type: date, params: {format: '%-d %B %Y', locale: hi-IN}}]
- trigger: ;hora
  replace: '{{fecha}}'
  vars: [{name: fecha, type: date, params: {format: '%d/%m/%Y %H:%M'}}]
- trigger: ;pedido
  replace: '{{khipu}}'
  label: Pedido
  vars:
  - name: khipu
    type: script
    params:
      args: ['%CONFIG%\khipu-form.cmd', '3b70656469646f']
      trim: false
      template: "{{day}}\nCliente: [[cliente]]\nTalla: [[talla]]"
      date: {name: day, format: '%-d %B %Y', locale: es-ES}
      fields:
        cliente: {type: text, multiline: true}
        talla: {type: choice, values: [S, M, L], default: M}
"#);
        // A large library: everything above, and three thousand plain ones.
        for n in 0..3000 {
            base.push_str(&format!("- trigger: ;n{n}\n  replace: 'Texto número {n}'\n"));
        }
        let disabled = "matches:\n- trigger: ;apagada\n  replace: Sigue guardada\n";
        let settings = r#"{"prefix":";","folder_by_trigger":{";pedido":"Ventas",";hola":"Saludos"},
"folders":["Ventas","Saludos","Vacía"],"compact_view":true,"grid_view":false,"lang":"Es",
"theme_mode":"Light","khipu_theme":true,"khipu_theme_found":true,"ultra_dark":false,
"onboarding_done":true,"launcher_shortcut":"Ctrl+Shift+Space","favorites":[";café☕",";apagada"],
"whats_new_seen":"0.0.11","excluded_apps":[{"exe":"KeePass.exe","name":"KeePass"}]}"#;
        fs::write(folder.join("base.yml"), &base).unwrap();
        fs::write(folder.join("_disabled.yml"), disabled).unwrap();
        fs::write(manager.join("settings.json"), settings).unwrap();

        layout.prepare().unwrap();
        let path = layout.library();
        let mut library = io::load(&path).unwrap();
        let before = crate::native_insert::form(match &library.entries[9] {
            MatchEntry::Simple(m) => m,
            _ => panic!(),
        });
        // What main does on start: the old questions become data, with the same blanks.
        assert_eq!(crate::yaml::form::upgrade_questions(&mut library), 1);
        assert_eq!(library.entries.len(), 10 + 3000 + 1);
        assert!(crate::transfer::library_issues(&library).is_empty());
        for entry in &library.entries {
            assert!(supported(entry), "{} would stop expanding", entry.trigger_str());
        }
        let simple = |trigger: &str| match library.entries.iter().find(|e| e.trigger_str() == trigger) {
            Some(MatchEntry::Simple(m)) => m.clone(),
            _ => panic!("{trigger} is missing"),
        };
        assert_eq!(simple(";café☕").literal_text().as_deref(), Some("¡Listo! 👋 ñandú\n\nSegunda línea"));
        assert_eq!(simple(";café☕").label.as_deref(), Some("Saludo largo"));
        for trigger in [";iso", ";utc", ";en", ";es", ";fil", ";hi", ";hora"] {
            let text = simple(trigger).literal_text().unwrap_or_else(|| panic!("{trigger}"));
            assert!(!text.contains('{') && !text.contains('%'), "{trigger}: {text}");
        }
        let order = crate::native_insert::form(&simple(";pedido")).expect("the questions survive");
        assert!(simple(";pedido").is_native_form());
        assert_eq!(Some(order.clone()), before);
        assert_eq!(order.fields.len(), 2);
        assert!(library.is_off(";apagada"));

        let (prefs, issue) = SettingsStore::new(&manager).load();
        assert!(issue.is_none());
        assert_eq!(prefs.prefix, ";");
        assert_eq!(prefs.folder_of(";pedido"), Some("Ventas"));
        assert!(prefs.folders.contains("Vacía"));
        assert!(prefs.is_favorite(";café☕") && prefs.is_favorite(";apagada"));
        assert_eq!(prefs.launcher_shortcut.as_deref(), Some("Ctrl+Shift+Space"));
        assert_eq!(prefs.excluded_apps.len(), 1);
        assert_eq!(prefs.excluded_apps[0].exe, "KeePass.exe");
        assert_eq!(prefs.lang, crate::i18n::Lang::Es);

        // Saving changes nothing anyone typed, and the copy from before stays as it was.
        io::save(&path, &library, &manager.join("backups")).unwrap();
        let reopened = io::load(&path).unwrap();
        assert_eq!(reopened.entries.len(), library.entries.len());
        assert_eq!(crate::native_insert::form(&match &reopened.entries[9] {
            MatchEntry::Simple(m) => m.clone(),
            _ => panic!(),
        }), Some(order));
        assert_eq!(fs::read_to_string(manager.join(BEFORE_NATIVE).join("base.yml")).unwrap(), base);
        fs::remove_dir_all(layout.data).unwrap();
    }

    #[test]
    fn failed_upgrade_never_replaces_a_source_or_publishes_half_a_copy() {
        use std::fs;
        let layout = Layout { data: scratch("upgrade-failure"), packaged: true };
        let folder = layout.legacy_library_dir();
        let snapshot = layout.manager_dir().join("before-native-v1");
        let path = folder.join("base.yml");
        let off = folder.join("_disabled.yml");
        fs::create_dir_all(&off).unwrap();
        fs::write(&path, "matches: [").unwrap();
        assert!(layout.prepare().is_err());
        assert!(!snapshot.exists() && !layout.library_dir().exists());
        assert_eq!(fs::read_to_string(&path).unwrap(), "matches: [");
        fs::remove_dir(&off).unwrap();
        layout.prepare().unwrap();
        // Moved as it was, unreadable or not: fixing it is the person's call, not ours.
        assert!(crate::yaml::io::load(&layout.library()).is_err());
        assert_eq!(fs::read_to_string(snapshot.join("base.yml")).unwrap(), "matches: [");
        assert_eq!(fs::read_to_string(layout.library()).unwrap(), "matches: [");
        // Gone after the move: an error, never an empty list written in its place.
        fs::remove_file(layout.library()).unwrap();
        assert!(layout.prepare().is_err());
        assert!(!layout.library().exists());
        fs::remove_dir_all(layout.data).unwrap();
    }

    /// A library that vanished between the recovery copy and the move is not replaced by an empty
    /// one either, and nothing is moved in.
    #[test]
    fn a_library_gone_before_the_move_stops_the_start() {
        use std::fs;
        let layout = Layout { data: scratch("vanished-before-move"), packaged: true };
        let folder = layout.legacy_library_dir();
        let snapshot = layout.manager_dir().join(BEFORE_NATIVE);
        fs::create_dir_all(&snapshot).unwrap();
        fs::write(snapshot.join("base.yml"), "matches: []\n").unwrap();
        fs::write(snapshot.join("complete"), "").unwrap();
        fs::create_dir_all(&folder).unwrap();
        assert!(layout.prepare().is_err());
        assert!(!layout.library_dir().exists());
        fs::remove_dir_all(layout.data).unwrap();
    }

    /// Once moved, the library is Khipu's: 0.0.11's folder is never read again, whatever it holds.
    #[test]
    fn the_library_moves_in_once() {
        use std::fs;
        let layout = Layout { data: scratch("moves-once"), packaged: false };
        let folder = layout.legacy_library_dir();
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("base.yml"), "matches:\n- trigger: ;a\n  replace: A\n").unwrap();
        layout.prepare().unwrap();
        fs::write(layout.library(), "matches:\n- trigger: ;b\n  replace: B\n").unwrap();
        fs::write(folder.join("base.yml"), "matches:\n- trigger: ;old\n  replace: Old\n").unwrap();
        layout.prepare().unwrap();
        assert_eq!(fs::read_to_string(layout.library()).unwrap(), "matches:\n- trigger: ;b\n  replace: B\n");
        assert!(!crate::yaml::io::off_path(&layout.library()).exists());
        fs::remove_dir_all(layout.data).unwrap();
    }

    #[test]
    fn a_new_library_starts_empty_and_an_existing_one_is_never_overwritten() {
        let root = scratch("fresh");
        let layout = Layout { data: root.join("data"), packaged: true };
        layout.prepare().unwrap();
        let path = layout.library();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(crate::yaml::model::MatchFile::from_str(&text).unwrap().entries.is_empty());
        // Nothing of the old engine's is created for a new library.
        assert!(!layout.data.join(".espanso-runtime").exists());
        assert!(!layout.data.join(".espanso").exists());
        std::fs::write(&path, b"existing data").unwrap();
        layout.prepare().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"existing data");
    }

    /// The files the old engine kept beside the library are neither read nor removed, so going
    /// back to 0.0.11 finds them as it left them.
    #[test]
    fn the_old_engines_own_files_are_left_exactly_as_they_were() {
        let layout = Layout { data: scratch("legacy-files"), packaged: false };
        let config = layout.data.join(".espanso").join("config");
        let runtime = layout.data.join(".espanso-runtime");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::create_dir_all(layout.legacy_library_dir()).unwrap();
        std::fs::create_dir_all(&runtime).unwrap();
        std::fs::write(config.join("default.yml"), "show_icon: false\n").unwrap();
        std::fs::write(config.join("00-khipu-excluded-apps.yml"), "enable: false\n").unwrap();
        std::fs::write(runtime.join("espanso.log"), "log\n").unwrap();
        std::fs::write(layout.legacy_library_dir().join("base.yml"), "matches: []\n").unwrap();
        layout.prepare().unwrap();
        layout.prepare().unwrap();
        assert_eq!(std::fs::read_to_string(layout.legacy_library_dir().join("base.yml")).unwrap(), "matches: []\n");
        assert_eq!(std::fs::read_to_string(config.join("default.yml")).unwrap(), "show_icon: false\n");
        assert_eq!(std::fs::read_to_string(config.join("00-khipu-excluded-apps.yml")).unwrap(), "enable: false\n");
        assert_eq!(std::fs::read_to_string(runtime.join("espanso.log")).unwrap(), "log\n");
        std::fs::remove_dir_all(layout.data).unwrap();
    }

    #[test]
    fn an_old_flat_folder_stays_on_the_executables_own_directory() {
        let dir = scratch("old-layout");
        std::fs::create_dir_all(dir.join(".espanso").join("match")).unwrap();
        assert_eq!(resolve_base_dir(dir.clone()), dir);
    }

    #[test]
    fn a_tidied_folder_resolves_into_the_subfolder() {
        let dir = scratch("tidy-layout");
        let nested = dir.join(RESOURCES_DIR);
        std::fs::create_dir_all(nested.join(".espanso")).unwrap();
        assert_eq!(resolve_base_dir(dir), nested);
    }

    /// An empty directory of the same name must not capture the lookup when the library is beside
    /// the executable: that would open a folder with no expansions in it, silently.
    #[test]
    fn a_folder_that_only_shares_the_name_is_not_mistaken_for_ours() {
        let dir = scratch("name-clash");
        std::fs::create_dir_all(dir.join(RESOURCES_DIR)).unwrap();
        std::fs::create_dir_all(dir.join(".khipu")).unwrap();
        assert_eq!(resolve_base_dir(dir.clone()), dir);
    }

    /// A new portable folder holds nothing yet, and gets the tidy shape.
    #[test]
    fn a_fresh_folder_keeps_its_files_in_the_subfolder() {
        let dir = scratch("fresh-portable");
        assert_eq!(resolve_base_dir(dir.clone()), dir.join(RESOURCES_DIR));
    }

    /// Every other expansion file the old engine would have loaded is named, and nothing else.
    #[test]
    fn expansion_files_beside_the_library_are_named_and_left_alone() {
        let layout = Layout { data: scratch("unread"), packaged: false };
        let root = layout.legacy_library_dir();
        std::fs::create_dir_all(root.join("packages").join("emoji")).unwrap();
        std::fs::create_dir_all(root.join("_archive")).unwrap();
        for file in ["base.yml", "_disabled.yml", "work.yml", "base.yml.tmp", "notes.txt", "x.yaml",
            "packages/emoji/package.yml", "_archive/old.yml", "_hidden.yml"]
        {
            std::fs::write(root.join(file), "matches: []\n").unwrap();
        }
        assert!(Layout { data: scratch("unread-empty"), packaged: false }.unread_libraries().is_empty());
        assert_eq!(layout.unread_libraries(), ["packages/emoji/package.yml", "work.yml", "x.yaml"]);
        assert_eq!(std::fs::read_to_string(root.join("work.yml")).unwrap(), "matches: []\n");
    }
    /// `cargo test` runs unpackaged, so this is the portable answer.
    #[test]
    fn a_test_run_is_portable() {
        let dir = scratch("portable-resolve");
        let layout = resolve(&dir.join("Khipu.exe"));
        assert!(!layout.packaged);
        assert_eq!(layout.data, dir.join(RESOURCES_DIR));
    }
}