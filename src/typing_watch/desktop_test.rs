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

//! Opt-in desktop checks. A separate test process owns every edit, so Target
//! runs its usual cross-process checks. No keyboard hook, hotkey or SendInput.
//! Run with cargo test -p khipu desktop_round_trip -- --ignored --test-threads=1.

use super::*;
use super::field::Way;
use super::pick::guarded_pick;
use super::questions::put_answer;
use crate::yaml::{
    form::{FormField, FormSpec},
    model::{MatchEntry, MatchFile, SimpleMatch},
    presets::DatePreset,
};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows::Win32::UI::{
    Controls::{EM_REPLACESEL, EM_SETLIMITTEXT, EM_SETSEL},
    Input::KeyboardAndMouse::SetFocus,
    WindowsAndMessaging::*,
};
use windows::core::w;

const TRIGGER: &str = ";khipuqa";
const UNICODE_TRIGGER: &str = ";cafe\u{301}🌙";
fn sample() -> FormSpec {
    FormSpec {
        template: "Cita [[nombre]]\n\n{{fecha}}".into(),
        fields: vec![FormField {
            name: "nombre".into(),
            ..Default::default()
        }],
        date: Some(DatePreset::IsoDateOnly.build_var("fecha", crate::i18n::Lang::Es)),
    }
}

/// The place where `typed` stands right before the caret.
fn found(uia: &IUIAutomation, typed: &str) -> Option<field::Place> {
    field::find(uia, Clue { typed, ..Clue::default() }, &|_| true, &|| true)
}

fn write(place: &field::Place, uia: &IUIAutomation, value: &str, revision: usize) -> Written {
    place.write(uia, value, &|| still_active(revision), &|| ())
}

fn answer(spec: &FormSpec) -> String {
    spec.answered(&["Ana 🦜".into()])
}

#[test]
#[ignore = "Child fixture of desktop_round_trip"]
fn fixture() {
    if std::env::var_os("KHIPU_TEST_EDITS").is_none() {
        return;
    }
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    unsafe {
        let window = |x| {
            CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("Khipu Dev · QA"),
                WS_POPUP | WS_CAPTION | WS_VISIBLE,
                x,
                100,
                320,
                180,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        };
        let parent = window(80);
        let other = window(430);
        windows::Win32::System::LibraryLoader::LoadLibraryW(w!("Msftedit.dll")).unwrap();
        let field = |host, y| {
            CreateWindowExW(
                Default::default(),
                w!("RICHEDIT50W"),
                w!(""),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_MULTILINE as u32),
                8,
                y,
                298,
                62,
                Some(host),
                None,
                None,
                None,
            )
            .unwrap()
        };
        let first = field(parent, 4);
        let second = field(parent, 74);
        let third = field(other, 4);
        let classic = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL) as u32),
            8,
            74,
            298,
            25,
            Some(other),
            None,
            None,
            None,
        )
        .unwrap();
        let private = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_PASSWORD as u32),
            8,
            104,
            298,
            25,
            Some(other),
            None,
            None,
            None,
        )
        .unwrap();
        let content = |edit| {
            let mut buf = vec![0; 72_000];
            let len = GetWindowTextW(edit, &mut buf) as usize;
            String::from_utf16_lossy(&buf[..len])
        };
        let put = |edit, value: &str| {
            let wide: Vec<_> = value.encode_utf16().chain([0]).collect();
            SendMessageW(
                edit,
                EM_REPLACESEL,
                Some(WPARAM(1)),
                Some(LPARAM(wide.as_ptr() as isize)),
            );
        };
        let focus = |host, edit| {
            crate::display::bring_to_front(host);
            let _ = SetFocus(Some(edit));
        };
        put(second, TRIGGER);
        put(third, TRIGGER);
        let mut msg = MSG::default();
        let deadline = Instant::now() + Duration::from_secs(90);
        while Instant::now() < deadline {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            match rx.try_recv() {
                Ok(op) => {
                    match op.as_str() {
                        "worker-exit" => {
                            // Isolate the process-lifetime failure flag in this child.
                            assert!(!health().failed);
                            start_worker("test-exit", &Wake::default(), || {});
                            let until = Instant::now() + Duration::from_secs(2);
                            while !health().failed {
                                assert!(Instant::now() < until);
                                std::thread::sleep(Duration::from_millis(5));
                            }
                            set_paused(true);
                            assert!(launcher_revision(None).is_none());
                            set_paused(false);
                            assert!(health().failed && launcher_revision(None).is_some());
                        }
                        "save" => {
                            std::thread::spawn(|| {
                                let _ = rfd::FileDialog::new()
                                    .set_title("Khipu Dev QA - Save")
                                    .add_filter("JPEG", &["jpg"])
                                    .set_file_name("QA.jpg")
                                    .save_file();
                            });
                        }
                        "reset" => {
                            focus(parent, first);
                            SendMessageW(first, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                            put(first, "");
                        }
                        "add" => put(first, TRIGGER),
                        "prefix" => put(first, "Antes "),
                        "unicode" => put(first, UNICODE_TRIGGER),
                        "unicode-result" => assert!(content(first) == "Antes después"),
                        "field" => focus(parent, second),
                        "window" => focus(other, third),
                        "classic" => focus(other, classic),
                        "large" => {
                            SendMessageW(classic, EM_SETLIMITTEXT, Some(WPARAM(71_000)), None);
                            put(classic, &"x".repeat(70_000));
                            assert_eq!(GetWindowTextLengthW(classic), 70_000);
                        }
                        "large-add" => put(classic, TRIGGER),
                        "live-large" => {
                            SetWindowTextW(other, w!("Khipu Dev QA 70000")).unwrap();
                            SetWindowPos(other, Some(HWND_TOPMOST), 0, 0, 0, 0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW).unwrap();
                            focus(other, classic);
                        }
                        "live-check" => {
                            let value = content(classic);
                            let suffix = value.strip_prefix(&"x".repeat(70_000)).expect("Prefix changed");
                            assert!(suffix.len() == 10 && suffix.bytes().enumerate().all(|(i, b)| {
                                if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() }
                            }), "ISO date missing; literal trigger retained: {}", suffix == ";date");
                        }
                        "large-original" => assert!(content(classic) == "x".repeat(70_000) + TRIGGER),
                        "large-result" => assert!(content(classic) == "x".repeat(70_000) + "OK"),
                        "private" => focus(other, private),
                        "back" => focus(parent, first),
                        "move" => {
                            SendMessageW(first, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(0)));
                        }
                        "repeat" => put(first, &format!(" {TRIGGER}")),
                        "repeated" => assert!(content(first) == format!("{TRIGGER} {TRIGGER}")),
                        "replace" => {
                            SendMessageW(first, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                            put(first, ";another");
                        }
                        "original" => assert!(content(first) == TRIGGER),
                        "changed" => assert!(content(first) == ";another"),
                        "result" => {
                            assert!(content(first) == answer(&sample()).replace('\n', "\r\n"))
                        }
                        "long" => assert!(content(first) == "á🌙".repeat(4000)),
                        _ => panic!("Unknown fixture action"),
                    }
                    assert!(content(second) == TRIGGER && content(third) == TRIGGER);
                    println!("QA-OK");
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                Err(_) => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        DestroyWindow(other).unwrap();
        DestroyWindow(parent).unwrap();
    }
}

struct Fixture(Child, std::io::Lines<BufReader<std::process::ChildStdout>>);
impl Fixture {
    fn start() -> Self {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "typing_watch::desktop_test::fixture",
                "--exact",
                "--ignored",
                "--nocapture",
            ])
            .env("KHIPU_TEST_EDITS", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        Self(child, lines)
    }

    fn step(&mut self, op: &str) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{op}").unwrap();
        assert!(
            self.1
                .by_ref()
                .any(|line| line.is_ok_and(|s| s.ends_with("QA-OK"))),
            "Fixture failed at {op}"
        );
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.0.stdin.take();
        let _ = self.0.wait();
    }
}

/// Optional end-to-end check with the installed Dev and its ISO date rule.
/// Type ;date at the end of the focused QA edit within one minute.
#[test]
#[ignore = "Requires installed Dev and keyboard input in the large QA field"]
fn live_large_edit() {
    let mut fixture = Fixture::start();
    fixture.step("classic");
    fixture.step("large");
    fixture.step("live-large");
    std::thread::sleep(Duration::from_secs(60));
    fixture.step("live-check");
}

#[test]
#[ignore = "Needs an interactive Windows desktop"]
fn desktop_round_trip() {
    let mut fixture = Fixture::start();
    fixture.step("worker-exit");
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
    let uia = field::automation().unwrap();
    let entry = SimpleMatch {
        trigger: TRIGGER.into(),
        replace: "{{khipu}}".into(),
        vars: vec![sample().to_var(TRIGGER)],
        label: None,
    };
    let file = MatchFile {
        entries: vec![MatchEntry::Simple(entry.clone())],
        ..Default::default()
    };
    publish(&file, &[]);
    let before = unsafe { GetClipboardSequenceNumber() };
    fixture.step("classic");
    let classic = Target::capture().unwrap();
    assert_eq!(classic.pid(), fixture.0.id());
    // Nothing typed, nothing found.
    assert!(found(&uia, TRIGGER).is_none());
    fixture.step("large");
    fixture.step("large-add");
    let large = found(&uia, TRIGGER).expect("Trigger missed in large native edit");
    let revision = REVISION.active().unwrap();
    let Way::Classic(pos, _) = &large.way else {
        panic!("Expected an EDIT control")
    };
    let bookmark = pos.bookmark(classic).unwrap();
    fixture.step("window");
    assert!(!large.current(&uia));
    fixture.step("classic");
    assert!(bookmark.restore(classic).is_some());
    assert_eq!(write(&large, &uia, &"z".repeat(1001), revision), Written::No);
    fixture.step("large-original");
    assert_eq!(write(&large, &uia, "OK", revision), Written::Selected);
    fixture.step("large-result");
    assert_eq!(before, unsafe { GetClipboardSequenceNumber() });
    fixture.step("private");
    assert!(Target::capture().is_none());
    fixture.step("reset");
    let original_target = Target::capture().unwrap();
    assert_eq!(original_target.pid(), fixture.0.id());
    let old = launcher_revision(Some(original_target)).unwrap();
    set_paused(true);
    assert!(launcher_revision(Some(original_target)).is_none());
    set_paused(false);
    original_target.insert_after_launcher(0, "stale", old);
    let resumed = launcher_revision(Some(original_target)).unwrap();
    publish(
        &file,
        &[crate::exclusions::ExcludedApp {
            name: "Fixture".into(),
            exe: exe_name(fixture.0.id()).unwrap(),
        }],
    );
    assert!(launcher_revision(Some(original_target)).is_none());
    original_target.insert_after_launcher(0, "stale", resumed);
    publish(&file, &[]);
    let fresh = launcher_revision(Some(original_target)).unwrap();
    // A nonempty prefix exposes providers that count characters differently
    // from UTF-16 code units. Never select even one extra leading character.
    fixture.step("prefix");
    fixture.step("unicode");
    let place = found(&uia, ";café🌙").expect("Unicode shortcut was not recognized");
    let Way::Select { text, .. } = &place.way else {
        panic!("Expected a Rich Edit text provider")
    };
    assert!(text == UNICODE_TRIGGER);
    assert_eq!(write(&place, &uia, "después", fresh), Written::Selected);
    fixture.step("unicode-result");
    fixture.step("reset");
    fixture.step("field");
    original_target.insert_after_launcher(0, "redirected", fresh);
    fixture.step("back");
    original_target.insert_after_launcher(0, &answer(&sample()), fresh);
    fixture.step("result");
    // Use the element-bound path even on a dedicated HWND. Joining the
    // worker makes cancellation deterministic, without a timer or a clipboard.
    for action in ["cancel", "field", "same"] {
        fixture.step("reset");
        assert_eq!(Target::capture(), Some(original_target));
        let (ready, acknowledged) = channel();
        let (reply, pick) = channel();
        let worker = std::thread::spawn(move || unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let result = guarded_pick(original_target, fresh, ready, pick);
            windows::Win32::System::Com::CoUninitialize();
            result
        });
        acknowledged.recv_timeout(Duration::from_secs(2)).unwrap();
        if action == "field" {
            fixture.step("field");
        }
        if action != "cancel" {
            reply.send((answer(&sample()), 0)).unwrap();
        }
        drop(reply);
        worker.join().unwrap();
        if action == "same" {
            fixture.step("result");
        } else {
            fixture.step("add");
            fixture.step("original");
        }
    }
    for action in [
        "cancel", "field", "window", "move", "repeat", "replace", "pause", "insert", "long",
    ] {
        fixture.step("reset");
        std::thread::sleep(Duration::from_millis(80));
        let target = Target::capture().expect("No foreground fixture");
        assert_eq!(target.pid(), fixture.0.id());
        let excluded = [exe_name(target.pid()).unwrap().to_lowercase()];
        assert!(!allowed(target.pid(), target.edit_pid(), &excluded, exe_name));
        fixture.step("add");
        assert_eq!(Target::capture(), Some(target));
        let place = found(&uia, TRIGGER).unwrap_or_else(|| panic!("Trigger not recognized at {action}"));
        assert_eq!(place.target, target);
        assert_eq!(target.edit_pid(), fixture.0.id());
        assert!(matches!(place.way, Way::Select { .. }), "Expected a Rich Edit text provider");
        let revision = REVISION.active().unwrap();
        if action == "long" {
            assert_eq!(write(&place, &uia, &"á🌙".repeat(4000), revision), Written::Selected);
            fixture.step("long");
            assert_eq!(before, unsafe { GetClipboardSequenceNumber() });
            continue;
        }
        let (send, receive) = channel::<Questions>();
        let prompts = Prompts {
            wake: Wake::default(),
            send,
        };
        std::thread::scope(|scope| {
            let f = &mut fixture;
            scope.spawn(move || {
                let q = receive.recv_timeout(Duration::from_secs(3)).unwrap();
                assert_eq!(q.target, target);
                match action {
                    "cancel" => return,
                    "pause" => {
                        set_paused(true);
                        set_paused(false);
                    }
                    "insert" => {
                        f.step("window");
                        f.step("back");
                    }
                    _ => f.step(action),
                }
                q.reply.send((answer(&q.spec), 0)).unwrap();
            });
            if let Some((value, place)) = prompts.resolve(&entry, revision, place, &uia, Hold::begin(0)) {
                put_answer(&uia, &value, place, revision);
            }
        });
        fixture.step(match action {
            "insert" => "result",
            "repeat" => "repeated",
            "replace" => "changed",
            _ => "original",
        });
        assert_eq!(before, unsafe { GetClipboardSequenceNumber() });
    }
}

// Only address the filename edit of our own disposable dialog. Never click
// Save, access the folder listing, or send input to the system keyboard queue.
#[test]
#[ignore = "Needs an interactive Windows desktop"]
fn desktop_round_trip_save_as() {
    let mut fixture = Fixture::start();
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
    let uia = field::automation().unwrap();
    let before = unsafe { GetClipboardSequenceNumber() };
    save_as(&mut fixture, &uia);
    assert_eq!(before, unsafe { GetClipboardSequenceNumber() });
}

fn save_as(fixture: &mut Fixture, uia: &IUIAutomation) {
    // Start observing after the fixture has finished creating its other windows.
    fixture.step("classic");
    assert_eq!(Target::capture().unwrap().pid(), fixture.0.id());
    let file = MatchFile {
        entries: vec![MatchEntry::Simple(SimpleMatch {
            trigger: ";date".into(),
            replace: "{{fecha}}".into(),
            vars: vec![DatePreset::IsoDateOnly.build_var("fecha", crate::i18n::Lang::Es)],
            label: None,
        })],
        ..Default::default()
    };
    publish(&file, &[]);
    fixture.step("save");
    let deadline = Instant::now() + Duration::from_secs(5);
    let (window, edit) = loop {
        assert!(Instant::now() < deadline, "Missing filename edit");
        std::thread::sleep(Duration::from_millis(5));
        unsafe {
            let Ok(window) = FindWindowW(w!("#32770"), w!("Khipu Dev QA - Save")) else {
                continue;
            };
            let mut pid = 0;
            let tid = GetWindowThreadProcessId(window, Some(&mut pid));
            assert_eq!(pid, fixture.0.id());
            if GetForegroundWindow() != window {
                crate::display::bring_to_front(window);
                continue;
            }
            let mut info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            GetGUIThreadInfo(tid, &mut info).unwrap();
            let edit = info.hwndFocus;
            let mut name = [0; 32];
            let n = GetClassNameW(edit, &mut name);
            if String::from_utf16_lossy(&name[..n as usize]).eq_ignore_ascii_case("edit")
                && GetWindowThreadProcessId(edit, None) == tid
                && GetAncestor(edit, GA_ROOT) == window
            {
                break (window, edit);
            }
        }
    };
    std::thread::sleep(Duration::from_millis(180));
    let target = Target::capture().unwrap();
    assert_eq!(target.window(), window);
    assert_eq!(target.edit_pid(), fixture.0.id());
    let send = |msg, w, l| {
        assert_eq!(Target::capture(), Some(target));
        unsafe { SendMessageW(edit, msg, Some(WPARAM(w)), Some(LPARAM(l))).0 }
    };
    let matches = |expected: &str| {
        let mut buf = [0u16; 128];
        let n = send(WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize);
        buf[..n as usize]
            .iter()
            .copied()
            .eq(expected.encode_utf16())
    };
    assert!(matches("QA.jpg") || matches("QA"));
    assert_eq!(target.classic_edit(), Some(edit));
    // The shell's actual initial selection, and a burst of input.
    let selected = send(windows::Win32::UI::Controls::EM_GETSEL, 0, 0);
    assert_eq!(selected & 0xffff, 0);
    let suffix = if matches("QA.jpg") && selected >> 16 == 2 {
        ".jpg"
    } else {
        ""
    };
    let MatchEntry::Simple(date) = &file.entries[0] else {
        unreachable!()
    };
    let expected = format!("{}{suffix}", date.literal_text().unwrap());
    for c in b";date" {
        send(WM_CHAR, *c as usize, 1);
    }
    let place = found(uia, ";date").expect("Filename trigger missed over the suggested name");
    let revision = REVISION.active().unwrap();
    assert_eq!(write(&place, uia, &date.literal_text().unwrap(), revision), Written::Selected);
    assert!(matches(&expected), "Date failed over suggested name");
    send(WM_UNDO, 0, 0);
    assert!(
        matches(&format!(";date{suffix}")),
        "Undo changed the suffix"
    );
    let mut spec = sample();
    spec.template = "Cita [[nombre]] {{fecha}}".into();
    let lang = crate::i18n::Lang::Es;
    for kind in [
        "plain",
        "date",
        "time",
        "cancel",
        "changed",
        "suffix",
        "redirect",
        "questions",
    ] {
        let (replace, vars) = match kind {
            "plain" => ("Árbol 🦜", vec![]),
            "date" => (
                "{{fecha}}",
                vec![DatePreset::IsoDateOnly.build_var("fecha", lang)],
            ),
            "time" => (
                "{{fecha}}",
                vec![crate::yaml::presets::build_custom_date_var(
                    "fecha", "%H-%M", None, lang,
                )],
            ),
            _ => ("{{khipu}}", vec![spec.to_var(TRIGGER)]),
        };
        let entry = SimpleMatch {
            trigger: TRIGGER.into(),
            replace: replace.into(),
            vars,
            label: None,
        };
        let file = MatchFile {
            entries: vec![MatchEntry::Simple(entry.clone())],
            ..Default::default()
        };
        publish(&file, &[]);
        let revision = REVISION.active().unwrap();
        send(WM_SETTEXT, 0, w!("QA.jpg").as_ptr() as isize);
        send(EM_SETSEL, 0, 2);
        for c in TRIGGER.bytes() {
            send(WM_CHAR, c as usize, 1);
            std::thread::sleep(SETTLE);
        }
        let place = found(uia, TRIGGER);
        assert!(matches(&format!("{TRIGGER}.jpg")));
        let place = place.unwrap_or_else(|| panic!("Filename trigger missed at {kind}"));
        if kind == "suffix" {
            let Way::Classic(pos, _) = &place.way else {
                unreachable!()
            };
            let bookmark = pos.bookmark(target).unwrap();
            send(WM_SETTEXT, 0, w!(";khipuqa.png").as_ptr() as isize);
            send(EM_SETSEL, 0, -1);
            assert!(bookmark.restore(target).is_none());
            assert!(matches(";khipuqa.png"));
            continue;
        }
        let (tx, rx) = channel::<Questions>();
        let prompts = Prompts {
            wake: Wake::default(),
            send: tx,
        };
        if entry.as_form().is_none() {
            let value = entry.literal_text().unwrap();
            assert!(!value.is_empty() && !value.contains("{{"));
            put_answer(uia, &value, place, revision);
            assert!(matches(&format!("{value}.jpg")), "Wrong filename at {kind}");
            continue;
        }
        let answered = std::thread::scope(|scope| {
            let child = &mut *fixture;
            scope.spawn(move || {
                let q = rx.recv_timeout(Duration::from_secs(2)).unwrap();
                if matches!(kind, "redirect" | "questions") {
                    child.step("window");
                    assert_ne!(Target::capture(), Some(target));
                    if kind == "questions" {
                        crate::display::bring_to_front(target.window());
                        std::thread::sleep(Duration::from_millis(80));
                    }
                }
                if kind != "cancel" {
                    q.reply.send((answer(&q.spec), 0)).unwrap();
                }
            });
            prompts.resolve(&entry, revision, place, uia, Hold::begin(0))
        });
        if kind == "redirect" {
            assert!(answered.is_none());
            crate::display::bring_to_front(window);
            std::thread::sleep(Duration::from_millis(80));
            assert!(matches(&format!("{TRIGGER}.jpg")));
        } else if kind == "cancel" {
            assert!(answered.is_none() && matches(&format!("{TRIGGER}.jpg")));
        } else if kind == "changed" {
            let (value, place) = answered.unwrap();
            send(WM_SETTEXT, 0, w!(";another.jpg").as_ptr() as isize);
            send(EM_SETSEL, TRIGGER.len(), TRIGGER.len() as isize);
            put_answer(uia, &value, place, revision);
            assert!(matches(";another.jpg"));
        } else {
            let (value, place) = answered.unwrap();
            write(&place, uia, &value, revision);
            assert!(matches(&format!("{value}.jpg")), "Wrong filename at {kind}");
        }
    }
    unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
}
