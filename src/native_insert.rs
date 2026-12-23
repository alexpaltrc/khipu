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

//! Dev launcher insertion. Bind each request to the original foreground window and focused
//! control. Use direct insertion for native editors and a focus-checked paste for other apps.

use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::EM_REPLACESEL;
use windows::Win32::UI::WindowsAndMessaging::{
    ES_MULTILINE, GUITHREADINFO, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo,
    GetWindowLongPtrW, GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT, SendMessageTimeoutW,
};

/// Normalize at the Dev output boundary, never by rewriting the stored expansion.
/// A second CR before CRLF is a common artifact of converting Windows text twice.
pub fn expansion_lines(text: &str) -> String {
    let text = text.trim_end_matches(['\r', '\n']);
    text.replace("\r\r\n", "\n").replace("\r\n", "\n").replace('\r', "\n")
}

/// Interpret only a form Khipu could have written, including the exact helper arguments.
pub fn form(entry: &crate::yaml::model::SimpleMatch) -> Option<crate::yaml::form::FormSpec> {
    let spec = entry.as_form()?;
    let mut canonical = if entry.is_native_form() { spec.questions() } else { spec.to_var(&entry.trigger) };
    // Early Khipu forms predate this flag. Still require the exact helper and arguments.
    if entry.vars.first()?.inject_vars.is_none() {
        canonical.inject_vars = None;
    }
    if entry.vars.first()? != &canonical {
        return None;
    }
    if let Some(date) = &spec.date {
        let sample = crate::yaml::model::SimpleMatch {
            trigger: String::new(),
            replace: format!("{{{{{}}}}}", date.name),
            label: None,
            vars: vec![date.clone()],
        };
        sample.literal_text()?;
    }
    Some(spec)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    window: isize,
    edit: isize,
    pid: u32,
    thread: u32,
    edit_pid: u32,
    edit_thread: u32,
    direct: bool,
    classic: bool,
    style: Style,
}

/// What kind of program the window is, as far as putting text in goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Everything that is not a terminal.
    Editor,
    /// Windows' own console. What runs in it may take Ctrl + V for itself, so text is typed.
    Console,
    /// Pastes with Ctrl + V.
    WindowsTerminal,
    /// Pastes with Shift + Insert only: Ctrl + V would reach the program inside as a key.
    Terminal,
}

impl Style {
    fn of(window_class: &str) -> Self {
        match window_class {
            "consolewindowclass" => Self::Console,
            "cascadia_hosting_window_class" => Self::WindowsTerminal,
            "mintty" | "putty" | "kitty" | "virtualconsoleclass" => Self::Terminal,
            _ => Self::Editor,
        }
    }
}

fn class_of(window: HWND) -> String {
    let mut name = [0; 64];
    let count = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..count.max(0) as usize]).to_ascii_lowercase()
}

fn thread_focus(thread: u32) -> Option<(HWND, HWND)> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetGUIThreadInfo(thread, &mut info) }.ok()?;
    Some((info.hwndActive, info.hwndFocus))
}

// An embedded editor can have a separate UI thread. Require its input queue
// to confirm the exact same active window and keyboard focus as the host.
fn verified_editor(window: HWND, edit: HWND, host_thread: u32) -> Option<(u32, u32)> {
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor};
    if edit.is_invalid() || window.is_invalid() || unsafe { GetAncestor(edit, GA_ROOT) } != window {
        return None;
    }
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(edit, Some(&mut pid)) };
    if thread == 0 || pid == 0 || (thread != host_thread && thread_focus(thread)? != (window, edit)) {
        return None;
    }
    Some((pid, thread))
}

impl Target {
    #[cfg(test)]
    pub fn nowhere() -> Self {
        Self {
            window: 10, edit: 11, pid: 12, thread: 13, edit_pid: 14, edit_thread: 15,
            direct: false, classic: false, style: Style::Editor,
        }
    }

    pub fn capture() -> Option<Self> {
        let window = unsafe { GetForegroundWindow() };
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        if thread == 0 || pid == 0 || pid == std::process::id() {
            return None;
        }
        // A console answers for the program inside it, and some programs never say which of
        // their windows has the keyboard: then it is the window in front.
        let (edit, edit_pid, edit_thread) = match thread_focus(thread) {
            Some((active, _)) if active != window && !active.is_invalid() => return None,
            Some((_, edit)) if !edit.is_invalid() => {
                let (pid, thread) = verified_editor(window, edit, thread)?;
                (edit, pid, thread)
            }
            _ => (window, pid, thread),
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            ES_PASSWORD, ES_READONLY,
        };
        if edit_pid == std::process::id() || unsafe { GetForegroundWindow() } != window {
            return None;
        }
        let style = unsafe { GetWindowLongPtrW(edit, GWL_STYLE) };
        let class = class_of(edit);
        // Save As initially focuses its default button while the shell
        // prepares the filename. A standard button cannot receive text.
        if class == "button" {
            return None;
        }
        let direct = matches!(
            class.as_str(),
            "edit" | "richedit20w" | "richedit50w" | "richeditd2dpt"
        );
        if class.is_empty() || (direct && style & (ES_PASSWORD | ES_READONLY) as isize != 0) {
            return None;
        }
        Some(Self {
            window: window.0 as isize,
            edit: edit.0 as isize,
            pid,
            thread,
            edit_pid,
            edit_thread,
            direct,
            classic: class == "edit",
            style: Style::of(&class_of(window)),
        })
    }

    /// See [`fitted`].
    pub fn fit(self, text: &str) -> String {
        fitted(self.editor(), text)
    }

    /// Replaces the selection in this target, which must still be the window in front. Native
    /// edit controls take the text directly; everything else gets a paste that restores the
    /// clipboard. `done` runs once the program has the text.
    pub fn replace_selection(self, text: &str, valid: &dyn Fn() -> bool, done: &dyn Fn()) -> bool {
        use crate::paste::{Order, Pasted, paste};
        use crate::typing_watch::{Room, send_text};
        const NONE: Room = Room::Erase(0);
        if Self::capture() != Some(self) || text.is_empty() || text.contains('\0') || !valid() {
            return false;
        }
        let text = &self.fit(text);
        if self.direct {
            replace_selection(HWND(self.edit as *mut _), text);
            done();
            return true;
        }
        let single = !text.contains('\n');
        let Some(chord) = self.chord() else { return send_text(NONE, text, valid) };
        match paste(Order { text, target: self, room: NONE, chord, valid, done, landed: &|| None, typing_on: false }) {
            Pasted::Read => true,
            Pasted::Refused | Pasted::Unread => single && valid() && send_text(NONE, text, valid),
        }
    }

    pub fn insert_now(self, text: &str, valid: &dyn Fn() -> bool) -> bool {
        self.replace_selection(text, valid, &|| ())
    }

    pub fn style(self) -> Style {
        self.style
    }

    /// The window that has the keyboard, inside [`Self::window`] or that one itself.
    pub fn editor(self) -> HWND {
        HWND(self.edit as *mut _)
    }

    pub fn pid(self) -> u32 {
        self.pid
    }

    pub fn edit_pid(self) -> u32 {
        self.edit_pid
    }

    pub fn direct(self) -> bool {
        self.direct
    }

    /// The keys that paste here; `None` in the consoles, which take text typed.
    pub fn chord(self) -> Option<crate::typing_watch::Chord> {
        use crate::typing_watch::Chord;
        Some(match self.style {
            Style::Console => return None,
            Style::Terminal => Chord::ShiftInsert,
            Style::Editor | Style::WindowsTerminal => Chord::CtrlV,
        })
    }

    /// The body of a message in the new Outlook takes plain text for Markdown, also when asked to
    /// paste only text or given HTML next to it: lines with a hyphen become a list and the empty ones
    /// are gone. HTML alone stays as it is, if it comes from Word. The subject knows nothing but text.
    pub fn takes_markdown(self) -> bool {
        self.web() && crate::typing_watch::exe_name(self.pid).is_some_and(|exe| exe.eq_ignore_ascii_case("olk.exe"))
            && crate::typing_watch::in_paragraphs()
    }

    /// A browser, or an app made of one: it goes on with a paste after having read it.
    pub fn web(self) -> bool {
        let class = class_of(self.editor());
        class.starts_with("chrome_") || class.starts_with("mozilla")
    }

    /// The program is taking messages: whatever was sent to it before has been seen, or is about to be.
    pub fn answers(self) -> bool {
        let mut result = 0;
        let asked = unsafe {
            SendMessageTimeoutW(self.editor(), windows::Win32::UI::WindowsAndMessaging::WM_NULL, WPARAM(0), LPARAM(0),
                SMTO_ABORTIFHUNG, 100, Some(&mut result))
        };
        asked.0 != 0
    }

    pub fn classic_edit(self) -> Option<HWND> {
        self.classic.then_some(HWND(self.edit as *mut _))
    }

    pub fn is_dialog(self) -> bool {
        class_of(self.window()) == "#32770"
    }

    pub fn insert_after_launcher(self, launcher: isize, text: &str, revision: usize) {
        // Only a native edit has a dedicated HWND. Shared web surfaces
        // must go through the element-bound reply in typing_watch.
        if !self.direct {
            return;
        }
        let valid = || crate::typing_watch::still_active(revision);
        let normalized = expansion_lines(text);
        let text = normalized.as_str();
        if text.is_empty() || text.contains('\0') {
            return;
        }
        if valid() && self.wait_for_return(launcher) && valid() {
            self.insert_now(text, &valid);
        }
    }

    pub fn window(self) -> HWND {
        HWND(self.window as *mut _)
    }

    /// Hiding an unowned popup can activate an unrelated window. On explicit
    /// submit, request the original host while the popup still has foreground
    /// rights. This is never authorization to paste: the worker verifies focus.
    pub fn request_return(self, launcher: isize) {
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible, SetForegroundWindow};
        if launcher == 0 {
            return;
        }
        unsafe {
            let mut pid = 0;
            if GetWindowThreadProcessId(self.window(), Some(&mut pid)) == self.thread
                && pid == self.pid
                && IsWindowVisible(self.window()).as_bool()
                && !IsIconic(self.window()).as_bool()
                && GetForegroundWindow().0 as isize == launcher
            {
                let _ = SetForegroundWindow(self.window());
            }
        }
    }

    fn return_status(self, current: isize, launcher: isize, capture: impl FnOnce() -> Option<Self>) -> Option<bool> {
        if current == self.window {
            // The host can become active before the embedded input queue.
            // Never wait past a positively identified different control. The host's own window is
            // not one: it has the keyboard for a moment before it hands it to the page inside.
            capture().and_then(|now| (now == self || now.edit != now.window || self.edit == self.window).then_some(now == self))
        } else if current == launcher || current == 0 {
            None
        } else {
            Some(false)
        }
    }

    /// The keyboard is somewhere else, and known to be. A moment with nobody having it, or with the
    /// window that holds this field, is no answer yet: before writing, only [`Self::capture`] counts.
    pub fn left(self) -> bool {
        self.return_status(unsafe { GetForegroundWindow() }.0 as isize, 0, Self::capture) == Some(false)
    }

    /// Waits until the keyboard is back here for good: a page can move its own caret while it is
    /// being activated.
    pub fn wait_for_return(self, launcher: isize) -> bool {
        const LOOKS: usize = 5;
        // Another window can show up for an instant as this one goes away.
        const GLIMPSE: Duration = Duration::from_millis(300);
        let mut away: Option<Instant> = None;
        let until = Instant::now() + Duration::from_millis(2000);
        let mut seen = 0;
        loop {
            let current = unsafe { GetForegroundWindow() }.0 as isize;
            match self.return_status(current, launcher, Self::capture) {
                Some(false) if away.get_or_insert_with(Instant::now).elapsed() >= GLIMPSE => return false,
                Some(true) => seen += 1,
                _ => seen = 0,
            }
            if seen > 0 { away = None; }
            if seen == LOOKS || Instant::now() >= until {
                return seen == LOOKS;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// `text` as the native field `edit` can hold it. In one of a single line the breaks become spaces, as
/// in a browser: a name in Save As would keep them as characters Windows refuses, and the subject of
/// a message in Outlook would lose everything after the first.
fn fitted(edit: HWND, text: &str) -> String {
    let class = class_of(edit);
    let native = class == "edit" || class.starts_with("richedit");
    let one_line = native && unsafe { GetWindowLongPtrW(edit, GWL_STYLE) } & ES_MULTILINE as isize == 0;
    text.replace("\r\n", "\n").replace('\n', if one_line { " " } else { "\n" })
}

fn replace_selection(edit: HWND, text: &str) {
    if text.is_empty() || text.contains('\0') {
        return;
    }
    let text = fitted(edit, text).replace('\n', "\r\n");
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let mut result = 0;
    unsafe {
        SendMessageTimeoutW(
            edit,
            EM_REPLACESEL,
            WPARAM(1),
            LPARAM(wide.as_ptr() as isize),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            500,
            Some(&mut result),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;
    use crate::yaml::form::{FormField, FormSpec};
    use crate::yaml::model::SimpleMatch;
    use crate::yaml::presets::DatePreset;
    use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetWindowTextW, WS_CHILD, WS_POPUP,
    };
    use windows::core::w;

    #[test]
    fn only_wait_for_missing_focus_and_refuse_other_editors() {
        let target = Target::nowhere();
        for front in [0, 20] {
            assert_eq!(target.return_status(front, 20, || panic!()), None);
        }
        assert_eq!(target.return_status(30, 20, || panic!()), Some(false));
        assert_eq!(target.return_status(10, 20, || None), None);
        for other in [Target { edit: 21, ..target }, Target { edit_pid: 22, ..target },
            Target { edit_thread: 23, ..target }, Target { pid: 24, ..target }] {
            assert_eq!(target.return_status(10, 20, || Some(other)), Some(false));
        }
        assert_eq!(target.return_status(10, 20, || Some(target)), Some(true));
        // The host itself, on its way to handing the keyboard to the page inside.
        let host = Target { edit: 10, edit_pid: 12, edit_thread: 13, ..target };
        assert_eq!(target.return_status(10, 20, || Some(host)), None);
        assert_eq!(host.return_status(10, 20, || Some(target)), Some(false));
    }

    #[test]
    fn terminals_are_told_apart_by_how_they_paste() {
        for (class, style) in [("consolewindowclass", Style::Console), ("mintty", Style::Terminal),
            ("cascadia_hosting_window_class", Style::WindowsTerminal), ("chrome_widgetwin_1", Style::Editor)] {
            assert_eq!(Style::of(class), style);
        }
    }

    #[test]
    fn normalize_only_line_endings_and_keep_deliberate_blank_lines() {
        for (input, expected) in [
            ("A\r\r\nB\r\n", "A\nB"),
            ("A\n\nB\n", "A\n\nB"),
            ("A\r\n\r\nB ", "A\n\nB "),
            ("A\rB\rC", "A\nB\nC"),
            ("Á🦜\nB\r\nC\n\n", "Á🦜\nB\nC"),
        ] {
            assert_eq!(expansion_lines(input), expected);
            assert_eq!(expansion_lines(expected), expected);
        }
    }

    #[test]
    fn date_and_answers_reach_a_windows_edit_without_writing_the_clipboard() {
        let spec = FormSpec {
            template: "Cita [[nombre]], {{fecha}}".into(),
            fields: vec![FormField {
                name: "nombre".into(),
                ..Default::default()
            }],
            date: Some(DatePreset::IsoDateOnly.build_var("fecha", Lang::Es)),
        };
        let mut entry = SimpleMatch {
            trigger: ":demo".into(),
            replace: "{{khipu}}".into(),
            vars: vec![spec.to_var(":demo")],
            label: None,
        };
        let resolved = form(&entry).unwrap();
        let output = crate::ui::form_view::filled(&resolved, &["Álex 🦜".into()]);
        let day = spec.date_text();
        assert_eq!(output, format!("Cita Álex 🦜, {day}"));

        // A hidden test window has no route to a person's document.
        unsafe {
            let parent = CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                0,
                0,
                120,
                40,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let edit = CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                        (windows::Win32::UI::WindowsAndMessaging::ES_MULTILINE
                            | windows::Win32::UI::WindowsAndMessaging::ES_AUTOVSCROLL)
                            as u32,
                    ),
                0,
                0,
                600,
                160,
                Some(parent),
                None,
                Some(
                    windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                        .unwrap()
                        .into(),
                ),
                None,
            )
            .unwrap();
            let before = GetClipboardSequenceNumber();
            let thread = GetWindowThreadProcessId(parent, None);
            assert_eq!(verified_editor(parent, edit, thread), Some((std::process::id(), thread)));
            assert_eq!(verified_editor(edit, parent, thread), None);
            assert_eq!(verified_editor(parent, HWND::default(), thread), None);
            // A hidden window cannot claim keyboard focus from a different input queue.
            assert_eq!(verified_editor(parent, edit, thread.wrapping_add(1)), None);
            replace_selection(edit, "Demo ");
            replace_selection(edit, &output);
            replace_selection(edit, &expansion_lines("\r\r\nA\r\n\r\nB\r\n"));
            let mut buffer = [0; 128];
            let count = GetWindowTextW(edit, &mut buffer) as usize;
            let name = CreateWindowExW(Default::default(), w!("EDIT"), w!(""), WS_CHILD, 0, 0, 600, 20, Some(parent), None, None, None).unwrap();
            replace_selection(name, "A\r\nB\nC");
            let mut line = [0; 16];
            let length = GetWindowTextW(name, &mut line) as usize;
            assert_eq!(String::from_utf16_lossy(&line[..length]), "A B C");
            let unchanged = before == GetClipboardSequenceNumber();
            DestroyWindow(parent).unwrap();
            assert_eq!(
                String::from_utf16_lossy(&buffer[..count]),
                format!("Demo {output}\r\nA\r\n\r\nB")
            );
            assert!(unchanged);
        }

        entry.vars[0]
            .params
            .get_mut("args")
            .unwrap()
            .as_sequence_mut()
            .unwrap()[0] = serde_norway::Value::String("other-khipu-form.cmd".into());
        assert!(form(&entry).is_none());
    }
}
