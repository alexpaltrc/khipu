//! Opt-in desktop checks. A separate test process owns every edit, so Target
//! runs its usual cross-process checks. No keyboard hook, hotkey or SendInput.
//! Run with cargo test -p khipu desktop_round_trip -- --ignored --test-threads=1.

use super::*;
use crate::yaml::{
    form::{FormField, FormSpec},
    model::{MatchEntry, MatchFile, SimpleMatch},
    presets::DatePreset,
};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows::Win32::UI::{
    Controls::{EM_REPLACESEL, EM_SETLIMITTEXT, EM_SETSEL},
    Input::KeyboardAndMouse::{SetFocus, VkKeyScanW},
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

fn answer(spec: &FormSpec) -> String {
    crate::ui::form_view::filled(spec, &["Ana 🦜".into()])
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
                            assert!(!failed());
                            start_worker("test-exit", &egui::Context::default(), || {});
                            let until = Instant::now() + Duration::from_secs(2);
                            while !failed() {
                                assert!(Instant::now() < until);
                                std::thread::sleep(Duration::from_millis(5));
                            }
                            set_paused(true);
                            assert!(launcher_revision(None).is_none());
                            set_paused(false);
                            assert!(failed() && launcher_revision(None).is_some());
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
    let uia: IUIAutomation = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap()
    };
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
    let library = Library::new(&file, &[]);
    publish(&file, &[]);
    let before = unsafe { GetClipboardSequenceNumber() };
    fixture.step("classic");
    let classic = Target::capture().unwrap();
    assert_eq!(classic.pid(), fixture.0.id());
    // Without a text pattern an existing abbreviation must never be inferred.
    let mut initial = None;
    assert!(matches!(
        look(&uia, &library, &mut Run::default(), &mut initial, 1),
        Look::Nothing
    ));
    fixture.step("large");
    let mut large = baseline(&uia, &library);
    assert!(large.is_some(), "No caret in large native edit");
    fixture.step("large-add");
    std::thread::sleep(SETTLE);
    let Look::Fire { original, .. } = look(&uia, &library, &mut Run::default(), &mut large, TRIGGER.len()) else {
        panic!("Trigger missed in large native edit")
    };
    let source = large.as_ref().unwrap();
    let revision = REVISION.active().unwrap();
    let Editor::Classic(pos) = source.editor else {
        panic!("Expected an EDIT control")
    };
    let bookmark = pos.bookmark(classic).unwrap();
    fixture.step("window");
    assert!(!source.current(&uia, revision));
    fixture.step("classic");
    assert!(bookmark.restore(classic).is_some());
    fire(&uia, &"z".repeat(1001), &original, source, revision);
    fixture.step("large-original");
    fire(&uia, "OK", &original, source, revision);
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
    let mut unicode = Library::new(&file, &[]);
    unicode.triggers = Triggers::new([(0, ";café🌙")]);
    let mut seen = baseline(&uia, &unicode);
    fixture.step("unicode");
    std::thread::sleep(SETTLE);
    let Look::Fire { original, .. } = look(
        &uia, &unicode, &mut Run::default(), &mut seen, UNICODE_TRIGGER.chars().count(),
    ) else {
        panic!("Unicode shortcut was not recognized")
    };
    assert!(original == UNICODE_TRIGGER);
    fire(&uia, "después", &original, seen.as_ref().unwrap(), fresh);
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
        let mut excluded = Library::new(&file, &[]);
        excluded
            .excluded
            .push(exe_name(target.pid()).unwrap().to_lowercase());
        assert!(baseline(&uia, &excluded).is_none());
        // Match the worker's one retry while Rich Edit initializes its provider.
        let mut seen = baseline(&uia, &library).or_else(|| {
            std::thread::sleep(SETTLE);
            baseline(&uia, &library)
        });
        assert_eq!(seen.as_ref().unwrap().target, target);
        fixture.step("add");
        std::thread::sleep(SETTLE);
        assert_eq!(Target::capture(), Some(target));
        let Look::Fire { rule, original, .. } = look(
            &uia,
            &library,
            &mut Run::default(),
            &mut seen,
            TRIGGER.len(),
        ) else {
            panic!("Trigger not recognized at {action}")
        };
        assert!(rule == 0 && original == TRIGGER);
        let source = seen.as_ref().unwrap();
        assert_eq!(source.target, target);
        assert_eq!(target.edit_pid(), fixture.0.id());
        if action == "insert" {
            let Editor::Automation(editor) = &source.editor else {
                panic!("Expected a Rich Edit text provider")
            };
            let start = TextPatternRangeEndpoint_Start;
            let end = TextPatternRangeEndpoint_End;
            let caret = &editor.caret;
            let previous = unsafe {
                let range = caret.Clone().unwrap();
                range.MoveEndpointByUnit(start, TextUnit_Character, -(TRIGGER.len() as i32)).unwrap();
                range.MoveEndpointByRange(end, &range, start).unwrap();
                range
            };
            assert!(gap_from_caret(&previous, caret, TRIGGER.len() - 1).is_none());
            assert!(gap_from_caret(&previous, caret, TRIGGER.len()).as_deref() == Some(TRIGGER));
            assert!(gap_from_caret(caret, caret, 1).is_none());
        }
        let revision = REVISION.active().unwrap();
        if action == "long" {
            fire(&uia, &"á🌙".repeat(4000), &original, source, revision);
            fixture.step("long");
            assert_eq!(before, unsafe { GetClipboardSequenceNumber() });
            continue;
        }
        let (send, receive) = channel::<Questions>();
        let prompts = Prompts {
            ctx: egui::Context::default(),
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
            if let Some(value) = prompts.resolve(&entry, revision, source, &uia) {
                fire(&uia, &value, &original, source, revision);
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
    let uia: IUIAutomation = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap()
    };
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
    let (keys, input) = channel();
    let (send_question, _questions) = channel();
    let worker = std::thread::spawn(move || {
        watch(
            input,
            Prompts {
                ctx: egui::Context::default(),
                send: send_question,
            },
        )
    });
    // Listen only to this test's child. Forward the real focus notifications
    // as they arrive, including any sent while the shell populates the name.
    let (tx, events) = sync_channel(64);
    KEYS.set(tx).unwrap();
    let hook = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_FOCUS,
            EVENT_OBJECT_FOCUS,
            None,
            Some(focus_changed),
            fixture.0.id(),
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    assert!(!hook.is_invalid());
    let pump = || {
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        for key in events.try_iter() {
            keys.send(key).unwrap();
        }
    };
    fixture.step("save");
    let deadline = Instant::now() + Duration::from_secs(5);
    let (window, edit) = loop {
        assert!(Instant::now() < deadline, "Missing filename edit");
        pump();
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
    let ready = Instant::now() + Duration::from_millis(180);
    while Instant::now() < ready {
        pump();
        std::thread::sleep(Duration::from_millis(2));
    }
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
    // Exercise the production worker with the shell's actual initial selection,
    // including a burst of input, without enabling injected keystrokes in Dev.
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
        assert_eq!(Target::capture(), Some(target));
        pump();
        let vk = unsafe { VkKeyScanW(*c as u16) };
        assert_ne!(vk, -1);
        let key = classify(
            VIRTUAL_KEY(vk as u16 & 255),
            vk & 512 != 0,
            vk & 1024 != 0,
            false,
        );
        keys.send(key.unwrap()).unwrap();
        send(WM_CHAR, *c as usize, 1);
        if *c == b';' || *c == b'd' {
            std::thread::sleep(Duration::from_millis(65));
        }
    }
    pump();
    assert!(unsafe { windows::Win32::UI::Accessibility::UnhookWinEvent(hook) }.as_bool());
    drop(keys);
    let until = Instant::now() + Duration::from_secs(4);
    while !worker.is_finished() {
        assert!(Instant::now() < until, "Save As worker stalled");
        assert_eq!(Target::capture(), Some(target));
        std::thread::sleep(Duration::from_millis(10));
    }
    worker.join().unwrap();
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
        let library = Library::new(&file, &[]);
        publish(&file, &[]);
        let revision = REVISION.active().unwrap();
        send(WM_SETTEXT, 0, w!("QA.jpg").as_ptr() as isize);
        send(EM_SETSEL, 0, 2);
        let mut seen = baseline(uia, &library);
        assert!(seen.is_some(), "Filename baseline unavailable at {kind}");
        let mut run = Run::default();
        let mut result = Look::Nothing;
        for c in TRIGGER.bytes() {
            send(WM_CHAR, c as usize, 1);
            std::thread::sleep(SETTLE);
            result = look(uia, &library, &mut run, &mut seen, 1);
        }
        assert!(matches(&format!("{TRIGGER}.jpg")));
        let Look::Fire { original, .. } = result else {
            panic!("Filename trigger missed at {kind}")
        };
        let source = seen.as_ref().unwrap();
        if kind == "suffix" {
            let Editor::Classic(pos) = source.editor else {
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
            ctx: egui::Context::default(),
            send: tx,
        };
        let value = std::thread::scope(|scope| {
            if !entry.vars.is_empty() && entry.as_form().is_some() {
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
            }
            prompts.resolve(&entry, revision, source, uia)
        });
        if kind == "redirect" {
            assert!(value.is_none());
            crate::display::bring_to_front(window);
            std::thread::sleep(Duration::from_millis(80));
            assert!(matches(&format!("{TRIGGER}.jpg")));
        } else if kind == "cancel" {
            assert!(value.is_none() && matches(&format!("{TRIGGER}.jpg")));
        } else if kind == "changed" {
            send(WM_SETTEXT, 0, w!(";another.jpg").as_ptr() as isize);
            send(EM_SETSEL, TRIGGER.len(), TRIGGER.len() as isize);
            fire(uia, &value.unwrap(), &original, source, revision);
            assert!(matches(";another.jpg"));
        } else {
            let value = value.unwrap();
            assert!(!value.is_empty() && !value.contains("{{"));
            fire(uia, &value, &original, source, revision);
            assert!(matches(&format!("{value}.jpg")), "Wrong filename at {kind}");
        }
    }
    unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
}
