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
    Controls::{EM_REPLACESEL, EM_SETSEL},
    Input::KeyboardAndMouse::SetFocus,
    WindowsAndMessaging::*,
};
use windows::core::w;

const TRIGGER: &str = ";khipuqa";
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
            WS_CHILD | WS_VISIBLE,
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
            let mut buf = vec![0; 32768];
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
        let deadline = Instant::now() + Duration::from_secs(25);
        while Instant::now() < deadline {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            match rx.try_recv() {
                Ok(op) => {
                    match op.as_str() {
                        "reset" => {
                            focus(parent, first);
                            SendMessageW(first, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                            put(first, "");
                        }
                        "add" => put(first, TRIGGER),
                        "field" => focus(parent, second),
                        "window" => focus(other, third),
                        "classic" => focus(other, classic),
                        "private" => focus(other, private),
                        "back" => focus(parent, first),
                        "move" => {
                            SendMessageW(first, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(0)));
                        }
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

#[test]
#[ignore = "Needs an interactive Windows desktop"]
fn desktop_round_trip() {
    let mut fixture = Fixture::start();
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
        "cancel", "field", "window", "move", "replace", "pause", "insert", "long",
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
        let mut seen = baseline(&uia, &library);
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
            "replace" => "changed",
            _ => "original",
        });
        assert_eq!(before, unsafe { GetClipboardSequenceNumber() });
    }
}
