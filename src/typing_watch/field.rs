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

//! The field being typed in: whether the trigger is really there, and how it can be replaced. Putting
//! the expansion in its place is in `field/put.rs`.
//!
//! **The document has the last word, when it can be read.** The trigger is known from the keys;
//! here it is looked for right before the caret, through UI Automation or the EDIT messages. Found:
//! it is selected and replaced as one step of the program's own Undo. The text there says
//! something else (an input method, an autocorrection, a page that moved the caret): nothing is
//! touched. Browsers tell what is on the page with a delay, sometimes of half a second: a text
//! that is what was typed up to some letter is late, not different.
//!
//! **Many programs cannot be read** (terminals, Java, games, editors that draw their own text, any
//! program still loading), and some answer with a text that is not the one on screen. There the
//! keys themselves are the evidence: they went to this window, in order, with no click or caret
//! movement since the trigger began, and no other key gets in until it is done (`keyboard::Hold`).
//! The trigger is erased with as many Backspaces as it took to type, through the same queue.
//!
//! **Never, either way:** another window or field than the one typed in, a password, a field that
//! cannot be written, or something that is not text (a list, a button).

mod put;
pub(super) use put::Written;

use super::{classic, keyboard};
use crate::native_insert::{Style, Target};
use khipu_typing::{catching_up, typed_in};
use std::time::{Duration, Instant};
use windows::Win32::System::Ole::{SafeArrayDestroy, SafeArrayGetUBound};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, OBJID_CARET, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_IME_CONTROL,
};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::core::Interface;

const START: TextPatternRangeEndpoint = TextPatternRangeEndpoint_Start;
const END: TextPatternRangeEndpoint = TextPatternRangeEndpoint_End;

/// A field that is on its way to the trigger gets this long to reach it before the keys are taken
/// at their word.
const SHORTLY: Duration = Duration::from_millis(40);
/// How often the field is asked again while the trigger's last letters land.
const AGAIN: Duration = Duration::from_millis(10);
/// A field whose text has not moved at all by now does not show what is typed in it.
const STILL: Duration = Duration::from_millis(120);
/// How long a slow editor has to show the trigger.
const LATE: Duration = Duration::from_millis(600);
/// How much of the text is looked at to see an expansion arrive with others behind it.
const NEARBY: usize = 48;

/// Never waits long for a program that does not answer.
pub(super) fn automation() -> Option<IUIAutomation> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    unsafe {
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)).ok()?;
        if let Ok(patient) = uia.cast::<IUIAutomation2>() {
            let _ = patient.SetConnectionTimeout(500);
            let _ = patient.SetTransactionTimeout(500);
        }
        Some(uia)
    }
}

/// What has the keyboard inside the window.
pub(super) enum Focused {
    /// The flag tells whether the element belongs to the window's own program, and can be read.
    Element(IUIAutomationElement, bool),
    /// A password, whoever asks.
    Secret,
    /// The program does not say.
    Unknown,
}

impl Focused {
    pub fn now(uia: &IUIAutomation, target: Target) -> Self {
        unsafe {
            let Ok(element) = uia.GetFocusedElement() else { return Self::Unknown };
            match element.CurrentIsPassword() {
                Ok(secret) if secret.as_bool() => return Self::Secret,
                Ok(_) => {}
                Err(_) => return Self::Unknown,
            }
            let own = element.CurrentProcessId()
                .is_ok_and(|pid| pid as u32 == target.pid() || pid as u32 == target.edit_pid());
            Self::Element(element, own)
        }
    }

    pub fn element(self) -> Option<IUIAutomationElement> {
        match self {
            Self::Element(element, _) => Some(element),
            _ => None,
        }
    }
}

/// What tells one field of a window from the others, for a page that builds it again.
#[derive(PartialEq)]
pub(super) struct Looks { kind: i32, id: String, class: String, name: String, left: i32, top: i32, right: i32 }

impl Looks {
    pub fn of(element: &IUIAutomationElement) -> Option<Self> {
        unsafe {
            let kind = element.CurrentControlType().ok()?;
            let at = element.CurrentBoundingRectangle().ok()?;
            // The page itself, or something with no place on the screen, could be anything.
            if ![UIA_EditControlTypeId, UIA_DocumentControlTypeId, UIA_GroupControlTypeId].contains(&kind) || at.right <= at.left {
                return None;
            }
            let id = element.CurrentAutomationId().ok()?.to_string();
            (id != "RootWebArea").then_some(Self {
                kind: kind.0,
                id,
                class: element.CurrentClassName().ok()?.to_string(),
                name: element.CurrentName().ok()?.to_string(),
                left: at.left,
                top: at.top,
                right: at.right,
            })
        }
    }
}

/// The field is no longer anywhere, by its own program's word.
pub(super) fn gone(element: &IUIAutomationElement) -> bool {
    unsafe { element.CurrentControlType() }.is_err_and(|e| e.code().0 as u32 == UIA_E_ELEMENTNOTAVAILABLE)
}

pub(super) fn same(uia: &IUIAutomation, a: &IUIAutomationElement, b: &IUIAutomationElement) -> bool {
    unsafe { uia.CompareElements(a, b) }.is_ok_and(|same| same.as_bool())
}

/// Where the trigger is and how it can be replaced.
pub(super) struct Place {
    pub target: Target,
    pub element: Option<IUIAutomationElement>,
    /// The trigger, as it was typed.
    typed: String,
    pub way: Way,
    /// For a page that was behind the keys: the end of the text it did show, and what was typed or
    /// written since. Whatever is not in it is new.
    behind: Option<String>,
    /// A short text can be typed here instead of pasted.
    typing: bool,
}

pub(super) enum Way {
    /// A standard EDIT control. The trigger as the control spells it.
    Classic(classic::Position, String),
    /// Select this many characters with the keyboard.
    Arrows(usize),
    /// For controls that take the text in place of what is selected, without the clipboard.
    /// `range` is what to replace, reading `text`; `caret` is where the caret was.
    Select { range: IUIAutomationTextRange, caret: IUIAutomationTextRange, text: String },
    /// Erase this many characters.
    Keys(usize),
}

/// The text before the caret at some moment, to tell later whether it follows what is typed.
pub(super) struct Before {
    element: IUIAutomationElement,
    text: String,
    stroke: usize,
}

/// Looks at the field while a word begins. Whether it is one Khipu may know about, and the text
/// before the caret if it shows any.
pub(super) fn glance(uia: &IUIAutomation, target: Target, chars: usize) -> (bool, Option<Before>) {
    let element = match Focused::now(uia, target) {
        Focused::Secret => return (false, None),
        Focused::Unknown => return (true, None),
        Focused::Element(_, false) => return (true, None),
        Focused::Element(element, true) => element,
    };
    let stroke = keyboard::strokes();
    let before = selection(uia, target, &element)
        .and_then(|range| before_caret(&range, chars))
        .map(|text| Before { element, text, stroke });
    (true, before)
}

impl Before {
    /// The end of the text, if it is still the same field.
    pub fn text_in(&self, uia: &IUIAutomation, other: &Before) -> Option<&str> {
        same(uia, &self.element, &other.element).then_some(self.text.as_str())
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

enum Reading {
    Here(Way),
    /// There is no text to read.
    Unseen,
    /// The text before the caret is not the trigger.
    Other(String),
    /// There is text, and no answer about it.
    Silent,
}

/// What is known of a trigger besides the field: the trigger as typed, what was typed before it,
/// the same for the trigger expanded right before if there was one, what was typed before its last
/// typo was erased, what the field showed meanwhile, and the last key of all.
#[derive(Clone, Copy, Default)]
pub(super) struct Clue<'a> {
    pub typed: &'a str,
    pub lead: &'a str,
    pub previous: &'a str,
    pub undone: &'a str,
    pub stroke: usize,
    pub earlier: Option<&'a Before>,
}

/// Finds the trigger in the field that has the keyboard. `None`: leave everything as it is.
pub(super) fn find(
    uia: &IUIAutomation, clue: Clue, allowed: &dyn Fn(Target) -> bool, valid: &dyn Fn() -> bool,
) -> Option<Place> {
    let Clue { typed, lead, previous, undone, stroke, earlier } = clue;
    // Still showing a typo already put right, all of it or up to some letter.
    let undone = format!("{undone}\0");
    let started = Instant::now();
    let back = typed.chars().count();
    let mut first: Option<Target> = None;
    loop {
        if !valid() {
            return None;
        }
        let Some(target) = Target::capture() else {
            // Between two windows for a moment, or a field Khipu stays out of.
            if started.elapsed() > STILL { return None; }
            std::thread::sleep(AGAIN);
            continue;
        };
        if first.is_none() && !allowed(target) || *first.get_or_insert(target) != target {
            return None;
        }
        let focused = Focused::now(uia, target);
        let (element, own) = match focused {
            Focused::Secret => return None,
            Focused::Unknown => (None, false),
            Focused::Element(element, own) => (Some(element), own),
        };
        let trusting = |element: Option<IUIAutomationElement>, way: Way| {
            let writable = !element.as_ref().is_some_and(not_text) && !composing(target);
            writable.then_some(Place { target, element, typed: typed.to_owned(), way, behind: None, typing: false })
        };
        let keys = |element: Option<IUIAutomationElement>| {
            let typing = !element.as_ref().is_some_and(completes);
            trusting(element, Way::Keys(back)).map(|place| Place { typing, ..place })
        };
        let slow = |element: Option<IUIAutomationElement>| {
            let shown = element.as_ref().filter(|_| target.web()).and_then(|e| around(e, NEARBY + 2 * back));
            let place = keys(element)?;
            let typing = place.typing && target.web();
            Some(Place { behind: shown.map(|(_, text)| format!("{text}\n{lead}{typed}")), typing, ..place })
        };
        // A page that builds its field again leaves the keyboard on the page itself for a moment.
        let settled = |place: &Option<Place>| place.is_some() || started.elapsed() >= STILL;
        let reading = match &element {
            _ if target.style() != Style::Editor || element.as_ref().is_some_and(stand_in) => Reading::Unseen,
            _ if target.classic_edit().is_some() => read_classic(target, typed),
            Some(element) if own => read(uia, target, element, typed),
            _ => Reading::Unseen,
        };
        match reading {
            Reading::Here(way) => {
                // Other programs that show their text, such as Word, correct what is typed.
                let typing = target.web() && !element.as_ref().is_some_and(completes);
                return Some(Place { target, element, typed: typed.to_owned(), way, behind: None, typing });
            }
            Reading::Unseen => {
                let place = keys(element);
                if settled(&place) {
                    return place;
                }
            }
            // No answer is not another answer: like a field that shows no text, in this same window and
            // element. Windows' own edit control is always asked, and always knows.
            Reading::Silent if started.elapsed() >= LATE => {
                return if target.classic_edit().is_none() { slow(element) } else { None };
            }
            Reading::Silent => {}
            Reading::Other(text) => {
                // Chromium can put this in place of the whole text of a field: it says nothing.
                let text = if text.chars().all(|c| c == '\u{FFFC}') { String::new() } else { text };
                let waited = started.elapsed();
                let late = [(lead, typed), ("", typed), ("", previous), ("", undone.as_str())].iter().any(|(lead, typed)| catching_up(&text, lead, typed));
                if waited >= SHORTLY && late {
                    let place = slow(element.clone());
                    if settled(&place) {
                        return place;
                    }
                }
                // Seen before the last two keys, and not one letter has moved since: this is not
                // the text being typed (a page that draws its own, an editor still loading).
                let still = waited >= STILL && earlier.zip(element.as_ref()).is_some_and(|(earlier, now)| {
                    stroke >= earlier.stroke + 2 && earlier.text == text && same(uia, &earlier.element, now)
                });
                // Windows' own edit control always tells the truth.
                if target.classic_edit().is_none() && (still || (waited >= LATE && text.is_empty())) {
                    return slow(element);
                }
                if waited >= LATE {
                    return None;
                }
            }
        }
        std::thread::sleep(AGAIN);
    }
}

/// Terminals and editors inside a page keep the keyboard in a tiny hidden box, and draw the text
/// themselves. Selecting inside that box selects nothing on screen.
fn stand_in(element: &IUIAutomationElement) -> bool {
    const KNOWN: [&str; 5] = ["xterm-helper-textarea", "inputarea", "native-edit-context", "ace_text-input", "TermControl"];
    unsafe {
        let class = element.CurrentClassName().map(|c| c.to_string()).unwrap_or_default();
        KNOWN.iter().any(|known| class.contains(known))
            || element.CurrentBoundingRectangle().is_ok_and(|r| {
                let (width, height) = (r.right - r.left, r.bottom - r.top);
                // All zero is «not on screen» or «not saying», which proves nothing.
                (width, height) != (0, 0) && (width < 6 || height < 6)
            })
    }
}

/// Fields that finish the words by themselves: code editors inside a page and the address bar. What
/// is pasted they leave alone.
fn completes(element: &IUIAutomationElement) -> bool {
    let class = unsafe { element.CurrentClassName() }.map(|c| c.to_string()).unwrap_or_default();
    let terminal = ["xterm-helper-textarea", "TermControl"].iter().any(|known| class.contains(known));
    !terminal && (stand_in(element) || class.contains("Omnibox"))
}

/// Keys here do something other than write: Backspace goes back a folder in a file list.
fn not_text(element: &IUIAutomationElement) -> bool {
    unsafe {
        let kind = element.CurrentControlType().unwrap_or_default();
        if [
            UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId, UIA_RadioButtonControlTypeId,
            UIA_HyperlinkControlTypeId, UIA_ImageControlTypeId, UIA_ListControlTypeId,
            UIA_ListItemControlTypeId, UIA_MenuControlTypeId, UIA_MenuItemControlTypeId,
            UIA_MenuBarControlTypeId, UIA_TabControlTypeId, UIA_TabItemControlTypeId,
            UIA_TreeControlTypeId, UIA_TreeItemControlTypeId, UIA_SliderControlTypeId,
            UIA_SplitButtonControlTypeId, UIA_ToolBarControlTypeId, UIA_ScrollBarControlTypeId,
        ].contains(&kind) {
            return true;
        }
        element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .and_then(|value| value.CurrentIsReadOnly())
            .is_ok_and(|only| only.as_bool())
    }
}

/// An input method for Chinese, Japanese or Korean is turning the keys into something else.
fn composing(target: Target) -> bool {
    const GET_CONVERSION: usize = 1;
    const GET_OPEN: usize = 5;
    unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(target.editor(), None)).0 as usize;
        if !matches!(layout & 0x3FF, 0x04 | 0x11 | 0x12) {
            return false;
        }
        let window = ImmGetDefaultIMEWnd(target.editor());
        let ask = |what| {
            let mut answer = 0;
            let sent = SendMessageTimeoutW(window, WM_IME_CONTROL, WPARAM(what), LPARAM(0), SMTO_ABORTIFHUNG, 80, Some(&mut answer));
            sent.0 != 0 && answer & 1 != 0
        };
        !window.is_invalid() && ask(GET_OPEN) && ask(GET_CONVERSION)
    }
}

fn read_classic(target: Target, typed: &str) -> Reading {
    let Some(position) = classic::position(target) else { return Reading::Silent };
    match position.before(target, 2 * typed.encode_utf16().count()) {
        Some(text) => match typed_in(&text, typed) {
            Some(here) => Reading::Here(Way::Classic(position, here.to_owned())),
            None => Reading::Other(text),
        },
        None => Reading::Silent,
    }
}

fn read(uia: &IUIAutomation, target: Target, element: &IUIAutomationElement, typed: &str) -> Reading {
    let Some(caret) = selection(uia, target, element) else { return Reading::Unseen };
    let chars = typed.chars().count();
    let Some(text) = before_caret(&caret, chars + 2) else { return Reading::Silent };
    let Some(here) = typed_in(&text, typed) else { return Reading::Other(text) };
    let empty = unsafe { caret.CompareEndpoints(START, &caret, END) }.is_ok_and(|n| n == 0);
    if !empty {
        // Right after a key, a selection is a completion the program offers. The first Backspace
        // takes only that.
        return Reading::Here(Way::Keys(chars + 1));
    }
    // The cell's text is the formula bar's, which cannot be selected without leaving the cell.
    if cell_editor(element, target) {
        return Reading::Here(Way::Keys(chars));
    }
    if target.direct() && let Some(range) = select_back(&caret, here) {
        return Reading::Here(Way::Select { range, text: here.to_owned(), caret });
    }
    Reading::Here(arrows(target, typed))
}

/// One Shift + Left per character, however many codes it is made of. Written from right to left
/// the arrows go the other way, and there the characters are erased.
fn arrows(target: Target, typed: &str) -> Way {
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(target.editor(), None)) }.0 as usize;
    const ARABIC: usize = 0x01;
    const HEBREW: usize = 0x0D;
    const PERSIAN: usize = 0x29;
    if matches!(layout & 0x3FF, ARABIC | HEBREW | PERSIAN) {
        return Way::Keys(typed.chars().count());
    }
    Way::Arrows(typed.chars().filter(|c| !matches!(c, '\u{300}'..='\u{36F}')).count())
}

/// From where `here` starts to the caret.
fn select_back(caret: &IUIAutomationTextRange, here: &str) -> Option<IUIAutomationTextRange> {
    let (chars, units) = (here.chars().count() as i32, here.encode_utf16().count() as i32);
    // Programs disagree on what one character is.
    [chars, units].into_iter().find_map(|count| unsafe {
        let range = caret.Clone().ok()?;
        (range.MoveEndpointByUnit(START, TextUnit_Character, -count).ok()? == -count
            && text_of(&range, 512)? == here).then_some(range)
    })
}

fn cell_editor(element: &IUIAutomationElement, target: Target) -> bool {
    unsafe { element.CurrentClassName() }.is_ok_and(|class| is_cell(&class.to_string(), || super::exe_name(target.pid())))
}

fn is_cell(class: &str, executable: impl FnOnce() -> Option<String>) -> bool {
    class == "EXCEL6" && executable().is_some_and(|name| name.eq_ignore_ascii_case("excel.exe"))
}

/// The one selection or caret of the field. Several carets have no text before "the" caret.
fn selection(uia: &IUIAutomation, target: Target, element: &IUIAutomationElement) -> Option<IUIAutomationTextRange> {
    unsafe {
        let pattern: IUIAutomationTextPattern = match element.GetCurrentPatternAs(UIA_TextPatternId) {
            Ok(pattern) => pattern,
            Err(_) if cell_editor(element, target) => formula_bar(uia, target)?,
            Err(_) => return None,
        };
        let selection = pattern.GetSelection().ok()?;
        (selection.Length().ok()? == 1).then(|| selection.GetElement(0).ok()).flatten()
    }
}

/// Excel shows the cell being edited, with its caret, in the formula bar of the same window.
/// Never the grid: its text can be old, formatted or another cell's.
fn formula_bar(uia: &IUIAutomation, target: Target) -> Option<IUIAutomationTextPattern> {
    use windows::Win32::System::Variant::VARIANT;
    unsafe {
        let window = uia.ElementFromHandle(target.window()).ok()?;
        let named = uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from("FormulaBar")).ok()?;
        let bars = window.FindAll(TreeScope_Children, &named).ok()?;
        if bars.Length().ok()? != 1 {
            return None;
        }
        let bar = bars.GetElement(0).ok()?;
        if bar.CurrentProcessId().ok()? as u32 != target.pid()
            || bar.CurrentClassName().ok()? != "XLFormulaBarEditor"
        {
            return None;
        }
        bar.GetCurrentPatternAs(UIA_TextPatternId).ok()
    }
}

/// Up to `chars` characters before the caret, fewer at the start of the text.
fn before_caret(caret: &IUIAutomationTextRange, chars: usize) -> Option<String> {
    unsafe {
        let range = caret.Clone().ok()?;
        range.MoveEndpointByRange(END, caret, START).ok()?;
        range.MoveEndpointByUnit(START, TextUnit_Character, -(chars as i32)).ok()?;
        text_of(&range, 4 * chars + 8)
    }
}

/// The text of a range, without the marker of the list item it may start at.
fn text_of(range: &IUIAutomationTextRange, limit: usize) -> Option<String> {
    unsafe {
        let raw = range.GetText(limit as i32).ok()?;
        if raw.len() >= limit {
            return None;
        }
        let full = raw.to_string();
        if full.starts_with('•') && full.len() > '•'.len_utf8() {
            let rest = range.Clone().ok()?;
            if rest.MoveEndpointByUnit(START, TextUnit_Character, 1).ok()? == 1
                && let Some(body) = without_marker(&full, &rest.GetText(limit as i32).ok()?.to_string())
            {
                return Some(body.to_owned());
            }
        }
        Some(full)
    }
}

// A list marker can appear in GetText without occupying an editable position.
// Only omit it if moving ONE character removes both the marker and the first
// character. A literal bullet leaves the first character in place.
fn without_marker<'a>(full: &'a str, after_one: &str) -> Option<&'a str> {
    let body = full.strip_prefix('•')?;
    let first = body.chars().next()?;
    (body[first.len_utf8()..] == *after_one).then_some(body)
}

/// What a field has selected, and up to `chars` characters before the end of that.
fn around(element: &IUIAutomationElement, chars: usize) -> Option<(String, String)> {
    let pattern: IUIAutomationTextPattern = unsafe { element.GetCurrentPatternAs(UIA_TextPatternId) }.ok()?;
    let caret = unsafe { pattern.GetSelection().ok()?.GetElement(0) }.ok()?;
    let selected = text_of(&caret, 512)?;
    unsafe { caret.MoveEndpointByRange(START, &caret, END) }.ok()?;
    Some((selected, before_caret(&caret, chars + 2)?))
}

/// The caret is on a line of its own under the last character of `end`. The text says nothing of an
/// empty paragraph; the places on the screen do.
pub fn caret_below(element: &IUIAutomationElement, end: &str) -> bool {
    let from = end.char_indices().rev().nth(7).map_or(0, |(at, _)| at);
    let plain = |text: &str| text.replace('\u{a0}', " ").trim_end().to_owned();
    let (end, chars) = (plain(&end[from..]), end[from..].chars().count());
    if !around(element, chars).is_some_and(|(selected, text)| selected.is_empty() && plain(&text).ends_with(&end)) {
        return false;
    }
    unsafe {
        let place = || {
            let pattern: IUIAutomationTextPattern = element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let last = pattern.GetSelection().ok()?.GetElement(0).ok()?;
            last.MoveEndpointByUnit(START, TextUnit_Character, -1).ok()?;
            let rects = last.GetBoundingRectangles().ok()?;
            let first = (SafeArrayGetUBound(rects, 1).is_ok_and(|n| n >= 3))
                .then(|| *(*rects).pvData.cast::<[f64; 4]>());
            let _ = SafeArrayDestroy(rects);
            let [_, top, _, height] = first?;
            let mut raw = std::ptr::null_mut();
            AccessibleObjectFromWindow(Target::capture()?.editor(), OBJID_CARET.0 as u32, &IAccessible::IID, &mut raw).ok()?;
            let (caret, mut at, mut y, mut wide, mut high) = (IAccessible::from_raw(raw), 0, 0, 0, 0);
            caret.accLocation(&mut at, &mut y, &mut wide, &mut high, &VARIANT::from(0i32)).ok()?;
            Some((high > 0, y as f64 > top + height / 2.0))
        };
        place() == Some((true, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_non_editable_bullets_are_list_markers() {
        assert_eq!(without_marker("•;date", "date"), Some(";date"));
        assert_eq!(without_marker("•;", ""), Some(";"));
        assert_eq!(without_marker("•á", ""), Some("á"));
        assert_eq!(without_marker("•;date", ";date"), None);
        assert_eq!(without_marker("•;date", "ate"), None);
        assert_eq!(without_marker("•", ""), None);
        assert_eq!(without_marker(";date", "date"), None);
    }

    #[test]
    fn only_the_in_cell_editor_can_consult_the_formula_bar() {
        assert!(is_cell("EXCEL6", || Some("EXCEL.EXE".into())));
        assert!(!is_cell("EXCEL7", || panic!("do not inspect the grid")));
        assert!(!is_cell("EXCEL6", || Some("other.exe".into())));
        assert!(!is_cell("EXCEL6", || None));
    }
}
