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

use crate::yaml::model::LIBRARY_FILE;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::core::PWSTR;
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;

/// The portable copy's subfolder for everything that is not the executable, named the way Windows
/// names such a folder, so a person who has never seen this program reads it as "not for me".
pub const RESOURCES_DIR: &str = "Program Files";

/// The library's own folder inside `.khipu`, and its file.
const LIBRARY_DIR: &str = "library";

pub struct Layout {
    /// Where `.khipu` is. Always writable.
    pub data: PathBuf,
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

    pub fn manager_dir(&self) -> PathBuf {
        self.data.join(".khipu")
    }

    /// Makes sure there is a library to open. Runs on every start, before settings are read; doing
    /// nothing when there is one.
    ///
    /// A library that has gone missing after being saved is an error rather than a fresh start: an
    /// empty list in its place would read as if every expansion had been deleted, and the backups
    /// are right there to recover them from.
    pub fn prepare(&self) -> std::io::Result<()> {
        use std::io::{ErrorKind, Write};
        let library = self.library();
        if library.try_exists()? || crate::yaml::io::off_path(&library).try_exists()? {
            return Ok(());
        }
        match std::fs::read_dir(self.manager_dir().join("backups")) {
            Ok(mut backups) => {
                if backups.next().is_some() {
                    return Err(ErrorKind::NotFound.into());
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        std::fs::create_dir_all(self.library_dir())?;
        match std::fs::File::create_new(&library) {
            Ok(mut file) => {
                file.write_all(b"matches: []\n")?;
                file.sync_all()
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// The folder every other path in this program is derived from, in the portable layout.
///
/// Three shapes have to work. The tidy one keeps everything except the executable inside
/// [`RESOURCES_DIR`], so unzipping produces exactly one thing to double-click. The flat one has
/// `.khipu` beside the executable, and has to find the library there. And a fresh folder, with
/// nothing yet, gets the tidy shape.
///
/// The flat shape wins whenever its library is there, because being wrong does not fail loudly: it
/// would open a subfolder with no expansions in it and offer to start an empty list.
fn resolve_base_dir(exe_dir: PathBuf) -> PathBuf {
    let nested = exe_dir.join(RESOURCES_DIR);
    let holds_library = |dir: &Path| dir.join(".khipu").is_dir();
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
        Some(family) => Layout { data: local_state(family) },
        None => {
            let exe_dir = exe_path.parent().map(Path::to_path_buf).unwrap_or_default();
            Layout { data: resolve_base_dir(exe_dir) }
        }
    }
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
        if is_dev()
            && let Ok(v) = windows::ApplicationModel::Package::Current()
                .and_then(|package| package.Id()).and_then(|id| id.Version())
        {
            return format!("Khipu Dev {}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision);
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

    /// A library with one of everything, frozen here rather than produced by today's writer: what
    /// can be typed still is and what cannot is named, through more saves than there are backups.
    #[test]
    fn a_library_and_its_preferences_survive_saves_and_backup_rotation() {
        use crate::{settings::SettingsStore, transfer::{ImportIssue, library_issues}};
        use crate::yaml::{io, model::MatchEntry};
        use std::fs;
        let layout = Layout { data: scratch("rotation") };
        let (manager, path) = (layout.manager_dir(), layout.library());
        fs::create_dir_all(layout.library_dir()).unwrap();
        let base = r#"# original
matches:
- trigger: ';a'
  replace: "Línea uno\r\n\r\nLínea dos"
- trigger: ';b'
  replace: '{{khipu}}'
  label: Demo
  vars:
  - name: khipu
    type: khipu.questions
    params:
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
        let off = r#"matches:
- trigger: ';c'
  replace: '{{day}}'
  vars: [{name: day, type: date, params: {format: '%Y-%m-%d'}}]
"#;
        let settings = r#"{"folders":["Empty"],"folder_by_trigger":{";b":"Demo",";c":"Demo"},"favorites":[";b",";c"]}"#;
        let originals = [(path.clone(), base), (io::off_path(&path), off), (manager.join("settings.json"), settings)];
        for (file, contents) in &originals { fs::write(file, contents).unwrap(); }
        layout.prepare().unwrap();
        for (file, contents) in &originals { assert_eq!(fs::read(file).unwrap(), contents.as_bytes()); }
        let mut library = io::load(&path).unwrap();
        let store = SettingsStore::new(&manager);
        let (mut preferences, issue) = store.load();
        assert!(issue.is_none());
        assert_eq!(library.entries.len(), 5);
        assert!(library.is_off(";c"));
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
        assert_eq!(fs::read_dir(manager.join("backups")).unwrap().count(), 20);
        fs::remove_dir_all(layout.data).unwrap();
    }

    /// A large library with every kind of date, its text in more than one alphabet, and all its
    /// preferences: every expansion is typed, and saving changes none of them.
    #[test]
    fn every_kind_of_expansion_in_a_large_library_is_typed() {
        use crate::{settings::SettingsStore, typing_watch::supported, yaml::{io, model::MatchEntry}};
        use std::fs;
        let layout = Layout { data: scratch("large") };
        let (manager, path) = (layout.manager_dir(), layout.library());
        fs::create_dir_all(layout.library_dir()).unwrap();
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
    type: khipu.questions
    params:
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
        let off = "matches:\n- trigger: ;apagada\n  replace: Sigue guardada\n";
        let settings = r#"{"prefix":";","folder_by_trigger":{";pedido":"Ventas",";hola":"Saludos"},
"folders":["Ventas","Saludos","Vacía"],"compact_view":true,"grid_view":false,"lang":"Es",
"theme_mode":"Light","khipu_theme":true,"khipu_theme_found":true,"ultra_dark":false,
"onboarding_done":true,"launcher_shortcut":"Ctrl+Shift+Space","favorites":[";café☕",";apagada"],
"whats_new_seen":"0.0.14","excluded_apps":[{"exe":"KeePass.exe","name":"KeePass"}]}"#;
        fs::write(&path, &base).unwrap();
        fs::write(io::off_path(&path), off).unwrap();
        fs::write(manager.join("settings.json"), settings).unwrap();

        layout.prepare().unwrap();
        let library = io::load(&path).unwrap();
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

        // Saving changes nothing anyone typed.
        io::save(&path, &library, &manager.join("backups")).unwrap();
        let reopened = io::load(&path).unwrap();
        assert_eq!(reopened.entries.len(), library.entries.len());
        assert_eq!(crate::native_insert::form(&match &reopened.entries[9] {
            MatchEntry::Simple(m) => m.clone(),
            _ => panic!(),
        }), Some(order));
        fs::remove_dir_all(layout.data).unwrap();
    }

    /// A library that vanished after being saved is never replaced by an empty one, while a first
    /// start cut off before its library was written simply goes on.
    #[test]
    fn a_vanished_library_stops_the_start_and_an_unfinished_one_does_not() {
        use std::fs;
        let layout = Layout { data: scratch("vanished") };
        let backups = layout.manager_dir().join("backups");
        fs::create_dir_all(&backups).unwrap();
        layout.prepare().unwrap();
        fs::remove_file(layout.library()).unwrap();
        layout.prepare().unwrap();
        assert!(layout.library().exists());

        let library = crate::yaml::io::load(&layout.library()).unwrap();
        crate::yaml::io::save(&layout.library(), &library, &backups).unwrap();
        fs::remove_file(layout.library()).unwrap();
        assert!(layout.prepare().is_err());
        assert!(!layout.library().exists());
        fs::remove_dir_all(layout.data).unwrap();
    }

    #[test]
    fn a_new_library_starts_empty_and_an_existing_one_is_never_overwritten() {
        let root = scratch("fresh");
        let layout = Layout { data: root.join("data") };
        layout.prepare().unwrap();
        let path = layout.library();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(crate::yaml::model::MatchFile::from_str(&text).unwrap().entries.is_empty());
        std::fs::write(&path, b"existing data").unwrap();
        layout.prepare().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"existing data");
    }

    #[test]
    fn a_flat_folder_stays_on_the_executables_own_directory() {
        let dir = scratch("flat-layout");
        std::fs::create_dir_all(dir.join(".khipu")).unwrap();
        assert_eq!(resolve_base_dir(dir.clone()), dir);
    }

    #[test]
    fn a_tidied_folder_resolves_into_the_subfolder() {
        let dir = scratch("tidy-layout");
        let nested = dir.join(RESOURCES_DIR);
        std::fs::create_dir_all(nested.join(".khipu")).unwrap();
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

    /// `cargo test` runs unpackaged, so this is the portable answer.
    #[test]
    fn a_test_run_is_portable() {
        let dir = scratch("portable-resolve");
        let layout = resolve(&dir.join("Khipu.exe"));
        assert!(!is_packaged());
        assert_eq!(layout.data, dir.join(RESOURCES_DIR));
    }
}