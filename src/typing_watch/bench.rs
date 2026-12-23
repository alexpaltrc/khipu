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

//! The compatibility bench: the whole engine, from real key events to the text on screen, against
//! one program of each *kind* there is. Programs do not differ in name but in how they take text,
//! and there are few ways: a control Windows can read, one that draws its own text, one that does
//! not paste, one that is slow, a terminal, a web page. A program that fails is a kind missing
//! here.
//!
//! It types with the keyboard of the computer it runs on, into windows of its own, and stops the
//! moment any other window is in front. Run it with nobody at the keyboard:
//!
//! `cargo test --release bench::bench -- --ignored --nocapture --test-threads=1`
//!
//! `.github/workflows/bench.yml` runs it on a computer nobody is using, except for Office.

use super::*;
use crate::yaml::model::{MatchEntry, MatchFile, SimpleMatch};
use crate::yaml::form::{FormField, FormSpec};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const LONG: &str = "Primera línea con acentos: áéíóú ñ.\nSegunda, con un emoji 🦜 y símbolos «» €.\n\nCuarta, \
    tras un renglón vacío, bastante más larga que las demás para que el texto entero pase de los \
    doscientos caracteres que alguien espera ver llegar completos.";

/// The kinds of window this file makes itself.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Edit,
    Rich,
    Password,
    ReadOnly,
    /// Draws its own text and tells nobody: Java, Qt, games, most code editors.
    Drawn,
    /// The same, and it does not paste.
    KeysOnly,
    /// The same, and it takes its time with every key.
    Slow,
    /// The same, and it freezes for a while on its way to pasting.
    Stuck,
}

const KINDS: [(&str, Kind); 8] = [
    ("edit", Kind::Edit), ("rich", Kind::Rich), ("password", Kind::Password), ("readonly", Kind::ReadOnly),
    ("drawn", Kind::Drawn), ("keys-only", Kind::KeysOnly), ("slow", Kind::Slow),
    ("stuck", Kind::Stuck),
];

// ---- The other process ------------------------------------------------------------------------

thread_local! {
    static DRAWN: std::cell::RefCell<(String, Option<Kind>)> = const { std::cell::RefCell::new((String::new(), None)) };
}

fn pasted() -> String {
    unsafe {
        for _ in 0..50 {
            if OpenClipboard(None).is_ok() {
                let text = GetClipboardData(13).ok().map(|handle| {
                    let memory = windows::Win32::Foundation::HGLOBAL(handle.0);
                    let data = windows::Win32::System::Memory::GlobalLock(memory) as *const u16;
                    let text = PCWSTR(data).to_string().unwrap_or_default();
                    let _ = windows::Win32::System::Memory::GlobalUnlock(memory);
                    text
                });
                let _ = CloseClipboard();
                return text.unwrap_or_default();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        String::new()
    }
}

unsafe extern "system" fn drawn(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let kind = DRAWN.with_borrow(|d| d.1);
    match message {
        WM_KEYDOWN => {
            if kind == Some(Kind::Slow) {
                std::thread::sleep(Duration::from_millis(60));
            }
            let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
            if ctrl && w.0 as u16 == VK_V.0 && kind != Some(Kind::KeysOnly) {
                if kind == Some(Kind::Stuck) {
                    std::thread::sleep(Duration::from_millis(1800));
                }
                let text = pasted();
                DRAWN.with_borrow_mut(|d| d.0.push_str(&text));
            }
        }
        WM_CHAR => DRAWN.with_borrow_mut(|d| match w.0 as u16 {
            8 => { d.0.pop(); }
            13 => d.0.push_str("\r\n"),
            c if c < 32 => {}
            c => {
                // Halves of an emoji come one by one.
                thread_local!(static HALF: std::cell::Cell<u16> = const { std::cell::Cell::new(0) });
                if (0xD800..0xDC00).contains(&c) {
                    HALF.set(c);
                } else {
                    let units = [HALF.take(), c];
                    d.0.push_str(&String::from_utf16_lossy(if units[0] == 0 { &units[1..] } else { &units }));
                }
            }
        }),
        // As any program does: back in front, the keyboard goes to the field.
        WM_SETFOCUS => if let Ok(field) = unsafe { GetWindow(hwnd, GW_CHILD) } {
            let _ = unsafe { SetFocus(Some(field)) };
        },
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}

#[test]
#[ignore = "The other process of the bench"]
fn bench_window() {
    let Ok(name) = std::env::var("KHIPU_BENCH") else { return };
    let kind = KINDS.iter().find(|(n, _)| *n == name).unwrap().1;
    unsafe {
        let module = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap();
        windows::Win32::System::LibraryLoader::LoadLibraryW(w!("Msftedit.dll")).unwrap();
        let class = WNDCLASSW { lpfnWndProc: Some(drawn), hInstance: module.into(), lpszClassName: w!("KhipuBench"), ..Default::default() };
        RegisterClassW(&class);
        DRAWN.with_borrow_mut(|d| d.1 = Some(kind));
        let window = CreateWindowExW(WS_EX_TOPMOST, w!("KhipuBench"), w!("Khipu bench"), WS_POPUP | WS_CAPTION | WS_VISIBLE,
            60, 60, 420, 160, None, None, None, None).unwrap();
        let style = |more: i32| WS_CHILD | WS_VISIBLE | WINDOW_STYLE(more as u32);
        let control = match kind {
            Kind::Edit | Kind::ReadOnly => Some((w!("EDIT"), style(ES_MULTILINE | ES_AUTOVSCROLL))),
            Kind::Password => Some((w!("EDIT"), style(ES_PASSWORD | ES_AUTOHSCROLL))),
            Kind::Rich => Some((w!("RICHEDIT50W"), style(ES_MULTILINE))),
            _ => None,
        }.map(|(class, style)| CreateWindowExW(Default::default(), class, w!(""), style, 4, 4, 390, 110, Some(window), None, None, None).unwrap());
        if kind == Kind::ReadOnly {
            SendMessageW(control.unwrap(), windows::Win32::UI::Controls::EM_SETREADONLY, Some(WPARAM(1)), None);
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if tx.send(line).is_err() { break; }
            }
        });
        let mut msg = MSG::default();
        loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            match rx.try_recv().as_deref() {
                Ok("front") => {
                    crate::display::bring_to_front(window);
                    let _ = SetFocus(Some(control.unwrap_or(window)));
                    println!("\nBENCH ok");
                }
                Ok("clear") => {
                    DRAWN.with_borrow_mut(|d| d.0.clear());
                    if let Some(control) = control { let _ = SetWindowTextW(control, w!("")); }
                    println!("\nBENCH ok");
                }
                Ok("read") => {
                    let text = match control {
                        None => DRAWN.with_borrow(|d| d.0.clone()),
                        Some(control) => {
                            let mut buffer = [0u16; 4096];
                            let n = SendMessageW(control, WM_GETTEXT, Some(WPARAM(4096)), Some(LPARAM(buffer.as_mut_ptr() as isize))).0;
                            String::from_utf16_lossy(&buffer[..n as usize])
                        }
                    };
                    println!("\nBENCH {}", serde_json::to_string(&text).unwrap());
                }
                Ok(_) | Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                Err(_) => { MsgWaitForMultipleObjects(None, false, 3, QS_ALLINPUT); }
            }
        }
    }
}

// ---- Programs under test ----------------------------------------------------------------------

trait Program {
    fn front(&mut self);
    fn clear(&mut self);
    fn read(&mut self) -> String;
    /// How long an expansion may take to show.
    fn patience(&self) -> Duration { Duration::from_secs(3) }
}

struct Window(Child, std::io::Lines<BufReader<std::process::ChildStdout>>);

impl Window {
    fn open(name: &str) -> Self {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["typing_watch::bench::bench_window", "--exact", "--ignored", "--nocapture"])
            .env("KHIPU_BENCH", name)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        Self(child, lines)
    }

    fn ask(&mut self, what: &str) -> String {
        writeln!(self.0.stdin.as_mut().unwrap(), "{what}").unwrap();
        self.1.by_ref().map_while(Result::ok).find_map(|line| line.strip_prefix("BENCH ").map(str::to_owned)).expect("bench window gone")
    }
}

impl Program for Window {
    fn front(&mut self) { self.ask("front"); }
    fn clear(&mut self) { self.ask("clear"); }
    fn read(&mut self) -> String { serde_json::from_str(&self.ask("read")).unwrap() }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.0.stdin.take();
        let _ = self.0.wait();
    }
}

/// A program that says what it has in the title of its window or in a file.
struct Other {
    child: Child,
    title: String,
    file: Option<std::path::PathBuf>,
    way: Way,
    window: HWND,
    /// Excel says nothing of a cell until Enter: whether it was pressed.
    entered: bool,
}

/// How the bench empties a program and learns what it has.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// F8 empties it.
    Page,
    /// It hands over keys, not text: Backspace is one more of them.
    Terminal,
    /// `office.ps1` is in between.
    Office,
    Cell,
    /// The name in a window to save a file: a native field, read from here.
    Dialog,
    /// The subject of a message: native too, in a window that `office.ps1` closes.
    Subject,
}

fn titled(title: &str) -> Option<(HWND, String)> {
    unsafe extern "system" fn visit(hwnd: HWND, found: LPARAM) -> windows::core::BOOL {
        let mut buffer = [0u16; 4096];
        let n = unsafe { GetWindowTextW(hwnd, &mut buffer) } as usize;
        let all = unsafe { &mut *(found.0 as *mut Vec<(HWND, String)>) };
        if n > 0 && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            all.push((hwnd, String::from_utf16_lossy(&buffer[..n])));
        }
        true.into()
    }
    let mut all: Vec<(HWND, String)> = Vec::new();
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut all as *mut _ as isize)) };
    all.into_iter().find(|(_, t)| t.contains(title))
}

impl Other {
    fn open(mut command: Command, title: &str, file: Option<std::path::PathBuf>, way: Way) -> Self {
        assert!(titled(title).is_none(), "{title} is open from before");
        if title.ends_with("mintty") {
            // It hands its own handles to the shell, and those must not be a closed door.
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows::Win32::System::Threading::CREATE_NEW_CONSOLE.0);
        } else {
            command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        }
        let child = command.spawn().unwrap();
        let until = Instant::now() + Duration::from_secs(40);
        let window = loop {
            if let Some((window, _)) = titled(title) { break window; }
            assert!(Instant::now() < until, "{title} never opened");
            std::thread::sleep(Duration::from_millis(50));
        };
        std::thread::sleep(Duration::from_millis(1500));
        Self { child, title: title.into(), file, way, window, entered: false }
    }
}

/// The control with the keyboard in the window in front.
fn focused() -> HWND {
    let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        GetGUIThreadInfo(thread, &mut info).unwrap();
    }
    info.hwndFocus
}

impl Program for Other {
    fn front(&mut self) {
        if unsafe { GetForegroundWindow() } != self.window {
            crate::display::bring_to_front(self.window);
            std::thread::sleep(Duration::from_millis(200));
        }
        assert_eq!(unsafe { GetForegroundWindow() }, self.window);
    }

    fn clear(&mut self) {
        match self.way {
            Way::Terminal => std::fs::write(self.file.as_ref().unwrap(), "").unwrap(),
            Way::Page => {
                press(VK_F8, false);
                press(VK_F8, true);
            }
            Way::Dialog | Way::Subject => {
                unsafe { SendMessageW(focused(), WM_SETTEXT, None, Some(LPARAM(w!("").as_ptr() as isize))) };
            }
            Way::Office | Way::Cell => {
                self.entered = false;
                let asked = self.beside("clear");
                std::fs::write(&asked, "").unwrap();
                let until = Instant::now() + Duration::from_secs(10);
                while asked.exists() {
                    assert!(Instant::now() < until, "{} does not answer", self.title);
                    std::thread::sleep(Duration::from_millis(20));
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }

    fn read(&mut self) -> String {
        if self.way == Way::Cell && !self.entered {
            std::thread::sleep(Duration::from_millis(1300));
            press(VK_RETURN, false);
            press(VK_RETURN, true);
            self.entered = true;
        }
        if matches!(self.way, Way::Dialog | Way::Subject) {
            let mut buffer = [0u16; 4096];
            let n = unsafe { SendMessageW(focused(), WM_GETTEXT, Some(WPARAM(4096)), Some(LPARAM(buffer.as_mut_ptr() as isize))) }.0 as usize;
            return String::from_utf16_lossy(&buffer[..n]);
        }
        let Some(file) = &self.file else {
            let title = titled(&self.title).expect("the page is gone").1;
            let code = title.split(&self.title).nth(1).unwrap().split(' ').find(|s| !s.is_empty() && *s != ".").unwrap_or_default();
            return String::from_utf8_lossy(&base64(code)).into_owned();
        };
        let raw = std::fs::read(file).unwrap_or_default();
        let mut text = String::new();
        for c in String::from_utf8_lossy(&raw).replace("\x1b[200~", "").replace("\x1b[201~", "").chars() {
            match c {
                '\u{8}' | '\u{7F}' if self.way == Way::Terminal => { text.pop(); }
                c => text.push(c),
            }
        }
        text
    }

    fn patience(&self) -> Duration { Duration::from_secs(4) }
}

impl Other {
    /// On to the field of this class.
    fn tab_to(&mut self, class: &str) {
        self.front();
        for _ in 0..8 {
            let mut name = [0u16; 64];
            let n = unsafe { GetClassNameW(focused(), &mut name) } as usize;
            if String::from_utf16_lossy(&name[..n]) == class { return; }
            press(VK_TAB, false);
            press(VK_TAB, true);
            std::thread::sleep(Duration::from_millis(300));
        }
        panic!("{} has no {class}", self.title);
    }

    /// On to the window where it asks for the name of the file.
    fn save_as(&mut self) {
        self.front();
        press(VK_F12, false);
        press(VK_F12, true);
        let until = Instant::now() + Duration::from_secs(15);
        let owner = self.window;
        while unsafe { GetForegroundWindow() } == owner || unsafe { GetWindow(GetForegroundWindow(), GW_OWNER) }.ok() != Some(owner) {
            assert!(Instant::now() < until, "It never asked for a name");
            std::thread::sleep(Duration::from_millis(50));
        }
        self.window = unsafe { GetForegroundWindow() };
        self.way = Way::Dialog;
        std::thread::sleep(Duration::from_millis(1500));
    }

    fn beside(&self, what: &str) -> std::path::PathBuf {
        std::path::PathBuf::from(format!("{}.{what}", self.file.as_ref().unwrap().display()))
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        if matches!(self.way, Way::Office | Way::Cell | Way::Subject) {
            let _ = std::fs::write(self.beside("quit"), "");
            let _ = self.child.wait();
            let _ = std::fs::remove_file(self.file.as_ref().unwrap());
            return;
        }
        let _ = unsafe { PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if self.way == Way::Dialog {
            // Cancelled, one takes its folder away and Word closes without saving.
            let _ = std::fs::write(self.beside("quit"), "");
            let _ = self.child.wait();
            let _ = std::fs::remove_file(self.beside("quit"));
            let _ = std::fs::remove_file(self.file.as_ref().unwrap());
            return;
        }
        if let Some(file) = &self.file { let _ = std::fs::remove_file(file); }
        std::thread::sleep(Duration::from_millis(400));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The field that has the keyboard, wherever somebody left it: for programs with an account, which
/// this file does not open. `KHIPU_BENCH_HERE` is part of the title its window must have.
struct Here { uia: IUIAutomation, title: String, window: HWND, field: IUIAutomationElement }

impl Here {
    fn new(title: String) -> Self {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
        let uia = field::automation().unwrap();
        // A program that is still opening is the hardest one: not a moment more than it takes.
        let until = Instant::now() + Duration::from_secs(60);
        let field = loop {
            let mut name = [0u16; 512];
            let n = unsafe { GetWindowTextW(GetForegroundWindow(), &mut name) } as usize;
            if String::from_utf16_lossy(&name[..n]).contains(&title)
                && let Ok(field) = unsafe { uia.GetFocusedElement() }
                && unsafe { field.CurrentControlType() }.is_ok_and(|kind| kind == UIA_EditControlTypeId || kind == UIA_DocumentControlTypeId)
                && unsafe { field.GetCurrentPattern(UIA_TextPatternId) }.is_ok()
                // The page itself has the keyboard until its field is there.
                && unsafe { field.CurrentAutomationId() }.is_ok_and(|id| id != "RootWebArea")
            {
                break field;
            }
            assert!(Instant::now() < until, "The keyboard is nowhere to write");
            std::thread::sleep(Duration::from_millis(20));
        };
        let here = Self { uia, title, window: unsafe { GetForegroundWindow() }, field };
        assert!(here.text().trim().is_empty(), "There is something written here");
        here
    }

    fn text(&self) -> String {
        let pattern: IUIAutomationTextPattern = unsafe { self.field.GetCurrentPatternAs(UIA_TextPatternId) }.expect("not a field with text");
        let text = unsafe { pattern.DocumentRange().unwrap().GetText(4096) }.unwrap().to_string();
        // Empty, some say the hint they show, which is also their name.
        let hint = unsafe { self.field.CurrentName() }.unwrap_or_default().to_string();
        if text.trim() == hint.trim() { String::new() } else { text }
    }
}

impl Program for Here {
    /// It never brings anything to the front: another field could take the keys.
    fn front(&mut self) {
        let mut title = [0u16; 512];
        let n = unsafe { GetWindowTextW(self.window, &mut title) } as usize;
        assert!(String::from_utf16_lossy(&title[..n]).contains(&self.title), "Another window");
        assert_eq!(unsafe { GetForegroundWindow() }, self.window);
        let now = unsafe { self.uia.GetFocusedElement() }.unwrap();
        assert!(unsafe { self.uia.CompareElements(&now, &self.field) }.unwrap().as_bool(), "Another field");
    }

    fn clear(&mut self) {
        for _ in 0..4 {
            press(VK_LCONTROL, false);
            press(VK_A, false);
            press(VK_A, true);
            press(VK_LCONTROL, true);
            press(VK_DELETE, false);
            press(VK_DELETE, true);
            std::thread::sleep(Duration::from_millis(300));
            if self.text().trim().is_empty() { return; }
            println!("again: it was not emptied");
        }
        panic!("It cannot be emptied");
    }

    fn read(&mut self) -> String { self.text() }
    fn patience(&self) -> Duration { Duration::from_secs(4) }
}

fn base64(code: &str) -> Vec<u8> {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut bits, mut have) = (Vec::new(), 0u32, 0);
    for value in code.bytes().filter_map(|b| ABC.iter().position(|a| *a == b)) {
        bits = bits << 6 | value as u32;
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    out
}

/// Inside a terminal: every key it hands over, to a file, until the terminal closes.
#[test]
#[ignore = "The program inside the terminals of the bench"]
fn bench_console() {
    use windows::Win32::System::Console::*;
    let Ok(file) = std::env::var("KHIPU_BENCH_FILE") else { return };
    unsafe {
        let input = GetStdHandle(STD_INPUT_HANDLE).unwrap();
        if std::env::var_os("WT_SESSION").is_none() {
            SetConsoleTitleW(w!("KhipuBench conhost")).unwrap();
        }
        SetConsoleMode(input, ENABLE_VIRTUAL_TERMINAL_INPUT).unwrap();
        // Pastes arrive between marks, as shells ask for: without them, Windows Terminal stops to
        // ask before it pastes several lines.
        let output = GetStdHandle(STD_OUTPUT_HANDLE).unwrap();
        SetConsoleMode(output, ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING).unwrap();
        let marks: Vec<u16> = "\x1b[?2004h".encode_utf16().collect();
        WriteConsoleW(output, &marks, None, None).unwrap();
        let mut half = Vec::new();
        loop {
            let (mut buffer, mut n) = ([0u16; 256], 0);
            ReadConsoleW(input, buffer.as_mut_ptr().cast(), 256, &mut n, None).unwrap();
            half.extend_from_slice(&buffer[..n as usize]);
            if half.last().is_some_and(|u| (0xD800..0xDC00).contains(u)) { continue; }
            let text = String::from_utf16_lossy(&std::mem::take(&mut half));
            let _ = std::fs::OpenOptions::new().append(true).create(true).open(&file).and_then(|mut f| f.write_all(text.as_bytes()));
        }
    }
}

type Opener = Box<dyn Fn() -> Other>;

/// The programs of this computer that the bench knows how to open; the ones missing are left out.
fn others() -> Vec<(&'static str, Opener)> {
    let scratch = |name: &str| std::env::temp_dir().join(format!("khipu-bench-{}-{name}", std::process::id()));
    let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/typing_watch/bench");
    let mut all: Vec<(&'static str, Opener)> = Vec::new();
    for kind in ["wpf", "winforms", "save"] {
        let (script, file) = (sources.join("dotnet.ps1"), scratch(kind));
        all.push((kind, Box::new(move || {
            let mut command = Command::new("powershell");
            command.args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script).arg(kind).arg(&file);
            Other::open(command, &format!("KhipuBench {kind}"), Some(file.clone()), if kind == "save" { Way::Dialog } else { Way::Page })
        })));
    }
    for (kind, program) in [("word", "WINWORD"), ("word-save", "WINWORD"), ("excel", "EXCEL"), ("powerpoint", "POWERPNT"),
        ("outlook", "OUTLOOK"), ("outlook-subject", "OUTLOOK")] {
        let installed = std::path::Path::new("C:/Program Files/Microsoft Office/root/Office16").join(format!("{program}.EXE")).exists();
        // One of somebody's own is left alone.
        let open = Command::new("tasklist").args(["/FI", &format!("IMAGENAME eq {program}.EXE")]).output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(program));
        if !installed || open { continue; }
        let (script, file) = (sources.join("office.ps1"), scratch(kind));
        all.push((kind, Box::new(move || {
            let asked = kind.split('-').next().unwrap();
            let mut command = Command::new("powershell");
            command.args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script).arg(asked).arg(&file);
            let mut program = Other::open(command, &format!("KhipuBench {asked}"), Some(file.clone()), if kind == "excel" { Way::Cell } else { Way::Office });
            match kind {
                "word-save" => program.save_as(),
                // The keyboard starts in «To».
                "outlook" => program.tab_to("_WwG"),
                "outlook-subject" => {
                    program.tab_to("_WwG");
                    press(VK_LSHIFT, false);
                    press(VK_TAB, false);
                    press(VK_TAB, true);
                    press(VK_LSHIFT, true);
                    program.way = Way::Subject;
                    std::thread::sleep(Duration::from_millis(1000));
                    assert_eq!(program.read(), program.title, "That is not the subject");
                }
                _ => {}
            }
            program
        })));
    }
    let browser = ["C:/Program Files/BraveSoftware/Brave-Browser/Application/brave.exe", "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"]
        .into_iter().find(|p| std::path::Path::new(p).exists());
    if let Some(browser) = browser {
        for kind in ["page-input", "page-text", "page-rich", "page-rebuilt", "page-busy", "page-drawn"] {
            let (page, profile) = (sources.join("page.html"), scratch("profile"));
            all.push((kind, Box::new(move || {
                let mut command = Command::new(browser);
                command.arg(format!("--user-data-dir={}", profile.display())).args(["--no-first-run", "--no-default-browser-check", "--window-size=520,320", "--window-position=60,60"])
                    .arg(format!("--app=file:///{}#{kind}", page.display().to_string().replace('\\', "/")));
                Other::open(command, &format!("KhipuBench {kind}"), None, Way::Page)
            })));
        }
    }
    let me = std::env::current_exe().unwrap();
    let inside = ["typing_watch::bench::bench_console", "--exact", "--ignored", "--nocapture"];
    let terminals: [(&'static str, &str, &[&str]); 3] = [
        ("conhost", "conhost.exe", &[]),
        ("wt", "wt.exe", &["-w", "new", "--title", "KhipuBench wt", "--suppressApplicationTitle"]),
        ("mintty", "C:/Program Files/Git/usr/bin/mintty.exe", &["-t", "KhipuBench mintty", "-h", "never", "-o", "ConfirmExit=no", "-e"]),
    ];
    for (kind, program, args) in terminals {
        if kind == "wt" && !Command::new("where").arg(program).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
            continue;
        }
        if program.contains('/') && !std::path::Path::new(program).exists() { continue; }
        let (me, file) = (me.clone(), scratch(kind));
        all.push((kind, Box::new(move || {
            let mut command = Command::new(if kind == "mintty" { program } else { "cmd" });
            if kind != "mintty" {
                // As from the Start menu: a console that inherits our output would write there.
                command.args(["/c", "start", "", program]);
            }
            command.args(args).env("KHIPU_BENCH_FILE", &file);
            if kind == "mintty" {
                let path = file.display().to_string().replace('\\', "/");
                command.args(["/usr/bin/bash", "-c"]).arg(format!("stty raw -echo; cat >> \"$(/usr/bin/cygpath -u '{path}')\""));
            } else {
                command.arg(&me).args(inside);
            }
            Other::open(command, &format!("KhipuBench {kind}"), Some(file.clone()), Way::Terminal)
        })));
    }
    all
}

fn front() -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    pid
}

fn press(vk: VIRTUAL_KEY, up: bool) {
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    let event = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT {
        wVk: vk, wScan: scan, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0,
    } } };
    unsafe { SendInput(&[event], std::mem::size_of::<INPUT>() as i32) };
}

/// Types as a person does, key by key, on the layout of the window in front; `⌫`, `←` and `⇪` are those
/// keys. Nothing is typed if any window but the tested one is in front.
fn type_keys(text: &str, pace: Duration) {
    let window = unsafe { GetForegroundWindow() };
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(window, None)) };
    for c in text.chars() {
        assert_eq!(unsafe { GetForegroundWindow() }, window, "Another window came to the front");
        let code = match c {
            '⌫' => VK_BACK.0 as i16,
            '←' => VK_LEFT.0 as i16,
            '⇪' => VK_CAPITAL.0 as i16,
            c => unsafe { VkKeyScanExW(c as u16, layout) },
        };
        assert_ne!(code, -1, "{c} is not on this keyboard");
        let with: Vec<_> = [(1, VK_LSHIFT), (2, VK_LCONTROL), (4, VK_RMENU)].into_iter()
            .filter(|(bit, _)| (code >> 8) & bit != 0).map(|(_, vk)| vk).collect();
        let vk = VIRTUAL_KEY((code & 0xFF) as u16);
        for m in &with { press(*m, false); }
        press(vk, false);
        std::thread::sleep(pace / 2);
        press(vk, true);
        for m in with.iter().rev() { press(*m, true); }
        std::thread::sleep(pace / 2);
    }
}

fn plain(trigger: &str, replace: &str) -> MatchEntry {
    MatchEntry::Simple(SimpleMatch { trigger: trigger.into(), replace: replace.into(), label: None, vars: vec![] })
}

fn library() -> MatchFile {
    let ask = FormSpec {
        template: "Hola, [[nombre]].".into(),
        fields: vec![FormField { name: "nombre".into(), ..Default::default() }],
        date: None,
    };
    MatchFile {
        entries: vec![
            plain(";qa", "Listo ñ 🦜"), plain(";ql", LONG), plain(";q:", "Dos"), plain(";qm", LIST),
            MatchEntry::Simple(SimpleMatch { trigger: ";qp".into(), replace: "{{khipu}}".into(), label: None, vars: vec![ask.questions()] }),
        ],
        ..Default::default()
    }
}

/// What some editors take for Markdown.
const LIST: &str = "Hola:\n\n- uno\n- dos: (tres) [cuatro]\n\n\nAdiós";

/// What is typed, how fast, and what has to be there afterwards.
fn cases() -> Vec<(&'static str, &'static str, u64, String)> {
    vec![
        ("a word before", "hola ;qa", 30, "hola Listo ñ 🦜".into()),
        ("typing on", ";qa y sigue escribiendo", 8, "Listo ñ 🦜 y sigue escribiendo".into()),
        ("a typo put right", ";qx⌫a", 30, "Listo ñ 🦜".into()),
        ("two in a row", ";qa;qa", 8, "Listo ñ 🦜Listo ñ 🦜".into()),
        // Twelve keys a second, faster than almost anybody.
        ("two at a fast hand's pace", ";qa;qa", 80, "Listo ñ 🦜Listo ñ 🦜".into()),
        ("ending with Shift down", "a;q:", 30, "aDos".into()),
        ("long, several lines", ";ql", 30, LONG.into()),
        ("a list and empty lines", ";qm", 30, LIST.into()),
        ("questions", ";qp", 30, "Hola, Ana.".into()),
        ("from the launcher, a text", "⌂Listo ñ 🦜", 30, "Listo ñ 🦜".into()),
        ("from the launcher, a date", "⌂22/12/2026", 30, "22/12/2026".into()),
        ("Caps Lock", "⇪;QA⇪", 30, "Listo ñ 🦜".into()),
        ("the caret moved", ";q←a", 30, ";aq".into()),
    ]
}

struct Bench { lines: Vec<String>, failed: usize, rival: bool }

impl Bench {
    fn run(&mut self, name: &str, program: &mut dyn Program, skip: &[&str], unchanged: bool) {
        program.front();
        std::thread::sleep(Duration::from_millis(300));
        assert_ne!(front(), std::process::id());
        // `KHIPU_BENCH_CASE` and `KHIPU_BENCH_TIMES`: one case over and over, for what fails one time in
        // a hundred.
        let case = std::env::var("KHIPU_BENCH_CASE").unwrap_or_default();
        let times = std::env::var("KHIPU_BENCH_TIMES").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
        let mut cases: Vec<_> = (0..times).flat_map(|_| cases()).filter(|c| c.0.contains(&case)).collect();
        cases.reverse();
        let mut again = 3;
        while let Some((case, keys, pace, expected)) = cases.pop() {
            if skip.contains(&case) || self.rival && case == "questions" { continue; }
            if (self.rival || unchanged) && keys.starts_with(PICK) { continue; }
            if self.rival && name == "save" && case == "a list and empty lines" {
                // It types the lines with Enter, which here is «Save»: no window is left to go on with.
                let line = format!("FAIL  {name:<12} {case}: Enter pressed in the window");
                println!("{line}");
                self.lines.push(line);
                self.failed += 1;
                continue;
            }
            program.front();
            let ours = unsafe { GetForegroundWindow() };
            let whole = expected.clone();
            program.clear();
            std::thread::sleep(Duration::from_millis(120));
            if caps_lock() {
                println!("again {name:<12} {case}: Caps Lock was on before it");
                press(VK_CAPITAL, false);
                press(VK_CAPITAL, true);
                std::thread::sleep(Duration::from_millis(50));
            }
            let expected = match name {
                _ if unchanged && case == "Caps Lock" => ";qa".into(),
                _ if unchanged => keys.replace("x⌫", ""),
                // A field of one line has no others.
                "page-input" | "save" | "word-save" | "outlook-subject" => expected.replace('\n', " "),
                // It puts a capital at the start of every sentence.
                "word" | "powerpoint" | "outlook" => expected.to_lowercase(),
                _ => expected,
            };
            // A page that is stuck still shows the time before: that is no answer.
            let mut stale = name.starts_with("page") && program.read() == expected;
            let started = Instant::now();
            match keys.strip_prefix(PICK) {
                Some(text) => pick(text),
                None => type_keys(keys, Duration::from_millis(pace)),
            }
            let typed = started.elapsed();
            let wait = Instant::now() + if unchanged { Duration::from_millis(900) } else { program.patience() + answering() };
            let mut got = String::new();
            while Instant::now() < wait {
                got = program.read().replace("\r\n", "\n").replace(['\r', '\u{B}'], "\n");
                if stale && got == expected {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                stale = false;
                if matches!(name, "word" | "powerpoint" | "outlook") { got = got.to_lowercase(); }
                if name == "here" {
                    // Emojis become pictures, and each program tells its paragraphs its own way.
                    let words = |text: &str| text.replace(['🦜', '\u{FFFC}'], " ").split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
                    if words(&got) == words(&expected) { got = expected.clone(); }
                }
                if !unchanged && got == expected { break; }
                std::thread::sleep(Duration::from_millis(15));
            }
            let took = started.elapsed() - typed;
            // Somebody or something came to the front: that proves nothing.
            if got != expected && unsafe { GetForegroundWindow() } != ours && again > 0 {
                println!("again {name:<12} {case}: another window came to the front");
                again -= 1;
                cases.push((case, keys, pace, whole));
                continue;
            }
            let right = got == expected;
            self.failed += usize::from(!right);
            let line = if right { format!("ok    {name:<12} {case} ({} ms)", took.as_millis()) }
                else { format!("FAIL  {name:<12} {case}: {got:?} instead of {expected:?}") };
            println!("{line}");
            self.lines.push(line);
            // Past the clipboard being given back.
            std::thread::sleep(Duration::from_millis(400));
        }
    }
}

/// A new thread, because one that reads no messages keeps the state it first saw.
fn caps_lock() -> bool {
    std::thread::spawn(|| unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0).join().unwrap()
}

/// Nobody has touched the computer for a while.
fn alone() -> bool {
    let mut last = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let _ = unsafe { GetLastInputInfo(&mut last) };
    unsafe { windows::Win32::System::SystemInformation::GetTickCount() }.wrapping_sub(last.dwTime) > 20_000
}

/// The engine as the app starts it, with someone answering every question «Ana».
fn engine() {
    publish(&library(), &[]);
    let questions = start(egui::Context::default());
    std::thread::spawn(move || {
        while let Ok(q) = questions.recv() {
            let answer = crate::ui::form_view::filled(&q.spec, &["Ana".into()]);
            in_a_window(q.target, |launcher| { let _ = q.reply.send((answer, launcher)); });
        }
    });
    std::thread::sleep(Duration::from_millis(200));
}

/// Not typed: chosen in the launcher.
const PICK: char = '⌂';

/// Alt + Space, and Enter on an expansion that says `text`.
fn pick(text: &str) {
    let target = Target::capture().expect("Nowhere to put it");
    let revision = launcher_revision(Some(target)).unwrap();
    if target.direct() {
        return in_a_window(target, |launcher| {
            let text = text.to_owned();
            std::thread::spawn(move || target.insert_after_launcher(launcher, &text, revision));
        });
    }
    let reply = bind_launcher(target, revision).expect("The launcher finds no field here");
    in_a_window(target, |launcher| reply.send((text.to_owned(), launcher)).unwrap());
}

/// How long somebody takes to answer: that window stays in front all the while.
fn answering() -> Duration {
    Duration::from_millis(std::env::var("KHIPU_BENCH_ANSWER").ok().and_then(|n| n.parse().ok()).unwrap_or(400))
}

/// What the launcher does to the program behind it: a window of Khipu's takes the keyboard for as
/// long as somebody needs to answer, and gives it back.
fn in_a_window(target: Target, answer: impl FnOnce(isize)) {
    unsafe {
        let window = CreateWindowExW(WS_EX_TOPMOST, w!("STATIC"), w!("Khipu bench questions"), WS_POPUP, 200, 200, 300, 60,
            None, None, None, None).unwrap();
        crate::display::bring_to_front(window);
        let until = Instant::now() + answering();
        let mut message = MSG::default();
        while Instant::now() < until {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&message); }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(GetForegroundWindow(), window, "The questions never had the keyboard");
        target.request_return(window.0 as isize);
        answer(window.0 as isize);
        let _ = ShowWindow(window, SW_HIDE);
        let _ = DestroyWindow(window);
    }
}

/// Puts another text expander through the same bench: the folder of an espanso download, run from
/// outside with a library that says the same as [`library`]. Only what it does is looked at.
// Its daemon outlives the bench on purpose: whoever started the comparison stops it.
#[allow(clippy::zombie_processes)]
fn rival(folder: &std::ffi::OsStr) {
    let home = std::env::temp_dir().join("khipu-bench-rival");
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::create_dir_all(home.join("match/packages")).unwrap();
    // It leaves out the keys of other programs unless told not to, and the bench is one.
    std::fs::write(home.join("config/default.yml"), "win32_exclude_orphan_events: false\nshow_notifications: false\nauto_restart: false\n").unwrap();
    let matches: String = library().entries.iter().filter_map(|entry| match entry {
        MatchEntry::Simple(m) if m.vars.is_empty() => Some(format!(
            "  - trigger: {}\n    replace: {}\n", serde_json::to_string(&m.trigger).unwrap(), serde_json::to_string(&m.replace).unwrap(),
        )),
        _ => None,
    }).collect();
    std::fs::write(home.join("match/base.yml"), format!("matches:\n{matches}")).unwrap();
    Command::new(std::path::Path::new(folder).join("espansod.exe")).arg("daemon")
        .env("ESPANSO_CONFIG_DIR", &home).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    // It does nothing while its welcome window is open.
    let until = Instant::now() + Duration::from_secs(20);
    while Instant::now() < until {
        if let Some((window, _)) = titled("Espanso") {
            println!("welcome closed");
            let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let running = Command::new("tasklist").args(["/FI", "IMAGENAME eq espansod.exe"]).output().unwrap();
    assert!(String::from_utf8_lossy(&running.stdout).matches("espansod").count() >= 2, "It did not start: nothing to compare");
}

#[test]
#[ignore = "Types on the real keyboard of an unattended Windows desktop"]
fn bench() {
    while std::env::var_os("KHIPU_BENCH_NOW").is_none() && !alone() {
        std::thread::sleep(Duration::from_secs(5));
    }
    let rival_folder = std::env::var_os("KHIPU_BENCH_RIVAL");
    match &rival_folder {
        Some(folder) => rival(folder),
        None => engine(),
    }
    let clipboard = crate::paste::clipboard_text();
    let only = std::env::var("KHIPU_BENCH_ONLY").unwrap_or_default();
    let mut bench = Bench { lines: Vec::new(), failed: 0, rival: rival_folder.is_some() };
    if let Ok(title) = std::env::var("KHIPU_BENCH_HERE") {
        let mut here = Here::new(title);
        bench.run("here", &mut here, &[], false);
        here.front();
        here.clear();
        println!("{}", report());
        assert!(clipboard == crate::paste::clipboard_text(), "The clipboard did not come back");
        assert_eq!(bench.failed, 0);
        return;
    }
    for (name, kind) in KINDS {
        if !name.contains(&only) { continue; }
        let mut window = Window::open(name);
        match kind {
            // «Read only» shows nothing at all.
            Kind::ReadOnly => {
                window.front();
                type_keys(";qa", Duration::from_millis(30));
                std::thread::sleep(Duration::from_millis(500));
                let read = window.read();
                assert!(read.is_empty(), "{read}");
            }
            Kind::Password => bench.run(name, &mut window, &["the caret moved"], true),
            // It has no caret to move, and several lines are never sent as Enter keys.
            Kind::KeysOnly => bench.run(name, &mut window, &["the caret moved", "long, several lines", "a list and empty lines"], false),
            Kind::Drawn | Kind::Slow | Kind::Stuck => bench.run(name, &mut window, &["the caret moved"], false),
            Kind::Edit | Kind::Rich => bench.run(name, &mut window, &[], false),
        }
        assert!(!bench.rival || std::env::var_os("KHIPU_BENCH_CASE").is_some() || bench.lines.iter().any(|l| l.starts_with("ok") && !l.contains("caret moved")), "It expands nothing: that is no comparison");
    }
    for (name, open) in others() {
        if !name.contains(&only) { continue; }
        let mut program = open();
        // The terminals write down keys, among them the one that moves the caret.
        let skip: &[&str] = if matches!(program.way, Way::Terminal | Way::Cell) || name == "page-drawn" { &["the caret moved"] } else { &[] };
        bench.run(name, &mut program, skip, false);
    }
    println!("{} right, {} wrong", bench.lines.len() - bench.failed, bench.failed);
    if bench.rival {
        println!("clipboard given back: {}", clipboard == crate::paste::clipboard_text());
        return;
    }
    println!("{}", report());
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("khipu-bench-{}-profile", std::process::id())));
    assert!(clipboard == crate::paste::clipboard_text(), "The clipboard did not come back");
    assert_eq!(bench.failed, 0, "\n{}", bench.lines.join("\n"));
}
