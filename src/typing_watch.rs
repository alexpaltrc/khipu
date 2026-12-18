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

//! Expansions as you type in other programs.
//!
//! **Keys only say *when* to look, never *what* was typed.** A low-level keyboard hook notices a
//! key went down and wakes a worker; the worker reads the real text before the caret through
//! UI Automation or the standard EDIT messages. Translating keys ourselves would break dead keys and IME input in
//! the target app; reading the document gets accents, AltGr and composed text exactly as they
//! landed. Only what was added since the last look, at the same caret, reaches the matcher, so a
//! shortcut that was already in the document never fires by being clicked next to.
//!
//! **Nothing is replaced on a guess.** Before touching the document: the window is still in front,
//! the focused element is still the one that was watched, the caret is empty and the shortcut (and
//! its separator) is exactly what sits before it. The shortcut is then selected in the editor,
//! and only once the application reports that selection is the replacement put in —
//! directly in a native edit control, or pasted with the clipboard handed back (`paste`). One
//! paste is one step of the app's own Undo. Nothing is ever erased by counting key presses.
//!
//! **Respected before reading anything:** the tray's pause, the «No expandir en» list, password
//! fields and Khipu's own windows. Nothing typed is logged or kept beyond the few characters the
//! matcher needs.
//!
//! Not here: drawing questions (the launcher answers them), and the matching rules themselves
//! (`crates/typing`).

use crate::native_insert::Target;
mod classic;
use khipu_typing::{Run, Triggers};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, HWINEVENTHOOK, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextRange,
    SetWinEventHook,
    TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start, TextUnit_Character, UIA_TextPatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE,
    VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, GetMessageW, KBDLLHOOKSTRUCT, LLKHF_INJECTED,
    EVENT_OBJECT_FOCUS, MSG, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WINEVENT_OUTOFCONTEXT,
    WM_KEYDOWN, WM_SYSKEYDOWN,
};

/// How long a key gets to land in the target before its text is read, and how long a second look
/// waits when the first saw nothing new yet.
const SETTLE: Duration = Duration::from_millis(25);
const RETRY: Duration = Duration::from_millis(60);
/// How long the application has to report the shortcut as selected before nothing is done.
const SELECT_TIMEOUT: Duration = Duration::from_millis(600);
/// More than this many characters added between two looks is not typing: a paste, or a caret
/// that jumped. The watch starts over instead of matching across it.
const MAX_ADDED: usize = 16;

/// The expansions the watcher may use, rebuilt by the window whenever they change.
struct Library {
    triggers: Triggers,
    /// Kept whole so a date is worked out at the moment its shortcut fires.
    file: crate::yaml::model::MatchFile,
    excluded: Vec<String>,
}

pub fn supported(entry: &crate::yaml::model::MatchEntry) -> bool {
    matches!(entry, crate::yaml::model::MatchEntry::Simple(m)
        if !m.replace.contains('\0') && !m.trigger.trim().is_empty()
            && !m.trigger.chars().any(char::is_control)
            && (m.literal_text().is_some() || crate::native_insert::form(m).is_some()))
}

impl Library {
    fn new(file: &crate::yaml::model::MatchFile, excluded: &[crate::exclusions::ExcludedApp]) -> Self {
        use crate::yaml::model::MatchEntry;
        let triggers = Triggers::new(file.entries.iter().enumerate().filter_map(|(i, e)| match e {
            MatchEntry::Simple(m) if !file.is_off(&m.trigger) && supported(e) =>
                Some((i, m.trigger.as_str())),
            _ => None,
        }));
        Self {
            triggers,
            file: file.clone(),
            excluded: excluded.iter().map(|a| a.exe.to_lowercase()).collect(),
        }
    }
}

/// Only the form crosses threads. The worker retains the original UIA element and caret.
pub struct Questions {
    pub target: crate::native_insert::Target,
    pub spec: crate::yaml::form::FormSpec,
    pub title: String,
    pub reply: Sender<(String, isize)>,
    pub revision: usize,
}

pub fn still_active(revision: usize) -> bool {
    REVISION.active() == Some(revision)
}

/// A manual pick must not outlive the library, exclusions or pause state
/// that were in force when its window opened.
pub fn launcher_revision(target: Option<Target>) -> Option<usize> {
    let revision = REVISION.active()?;
    if let Some(target) = target {
        let library = LIBRARY.lock().unwrap_or_else(|p| p.into_inner()).clone()?;
        if !allowed(target.pid(), target.edit_pid(), &library.excluded, exe_name) {
            return None;
        }
    }
    still_active(revision).then_some(revision)
}

struct Prompts {
    ctx: egui::Context,
    send: Sender<Questions>,
}

impl Prompts {
    fn resolve(&self, entry: &crate::yaml::model::SimpleMatch, revision: usize, source: &Seen, uia: &IUIAutomation) -> Option<String> {
        if let Some(text) = entry.literal_text() {
            return Some(text);
        }
        let spec = crate::native_insert::form(entry)?;
        let target = source.target;
        if !source.current(uia, revision) {
            return None;
        }
        let bookmark = match &source.editor {
            Editor::Classic(pos) => Some(pos.bookmark(target)?),
            Editor::Automation(_) => None,
        };
        let (reply, receive) = channel();
        let title = entry.label.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| entry.trigger.clone());
        self.send.send(Questions { target, spec, title, reply, revision }).ok()?;
        self.ctx.request_repaint_of(egui::ViewportId::ROOT);
        // Closing the form drops its sender. No answers ever go to the ordinary paste path.
        let (value, launcher) = receive.recv().ok()?;
        if !still_active(revision) || !target.wait_for_return(launcher) {
            return None;
        }
        if target.pid() != target.edit_pid() {
            // The native host can regain keyboard focus before the web editor
            // finishes restoring its caret. Require stable focus before Select.
            for _ in 0..4 {
                std::thread::sleep(Duration::from_millis(10));
                if !still_active(revision) || Target::capture() != Some(target) {
                    return None;
                }
            }
        }
        if let Some(bookmark) = bookmark {
            focused_element(uia, target)?;
            if !still_active(revision) {
                return None;
            }
            bookmark.restore(target)?;
        }
        Some(value)
    }
}

static LIBRARY: Mutex<Option<Arc<Library>>> = Mutex::new(None);
// Odd revisions mean paused. Resuming must not revive work started before the pause.
#[derive(Default)]
struct Revision(AtomicUsize);

impl Revision {
    fn active(&self) -> Option<usize> {
        let n = self.0.load(Ordering::Acquire);
        (n & 1 == 0).then_some(n)
    }

    fn pause(&self, paused: bool) {
        let _ = self.0.try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            ((n & 1 != 0) != paused).then(|| n.wrapping_add(1))
        });
    }

    fn changed(&self) {
        self.0.fetch_add(2, Ordering::Release);
    }
}

static REVISION: Revision = Revision(AtomicUsize::new(0));

/// How the watch has fared since Khipu started: counts and milliseconds only, for the support
/// file. Never a key, a character, a trigger or a program's name.
struct Stats {
    reads: AtomicUsize,
    slow_reads: AtomicUsize,
    slowest_ms: AtomicUsize,
    focus_kept: AtomicUsize,
    focus_reset: AtomicUsize,
    unreadable: AtomicUsize,
    recovered: AtomicUsize,
    matched: AtomicUsize,
    inserted: AtomicUsize,
    gave_up: AtomicUsize,
}

static STATS: Stats = Stats {
    reads: AtomicUsize::new(0),
    slow_reads: AtomicUsize::new(0),
    slowest_ms: AtomicUsize::new(0),
    focus_kept: AtomicUsize::new(0),
    focus_reset: AtomicUsize::new(0),
    unreadable: AtomicUsize::new(0),
    recovered: AtomicUsize::new(0),
    matched: AtomicUsize::new(0),
    inserted: AtomicUsize::new(0),
    gave_up: AtomicUsize::new(0),
};

/// A read slower than this is one a person typing at speed would outrun.
const SLOW_READ: Duration = Duration::from_millis(150);

impl Stats {
    fn read(&self, took: Duration) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        if took >= SLOW_READ {
            self.slow_reads.fetch_add(1, Ordering::Relaxed);
        }
        self.slowest_ms.fetch_max(took.as_millis() as usize, Ordering::Relaxed);
    }

    fn focus(&self, kept: bool) {
        let counter = if kept { &self.focus_kept } else { &self.focus_reset };
        counter.fetch_add(1, Ordering::Relaxed);
    }

    fn bump(counter: &AtomicUsize) {
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

/// One line for the support file.
pub fn report() -> String {
    let n = |a: &AtomicUsize| a.load(Ordering::Relaxed);
    let s = &STATS;
    format!(
        "Typing: reads {} (slow {}, slowest {} ms), focus kept {} reset {}, unreadable {}, recovered {}, matched {}, inserted {}, gave up {}",
        n(&s.reads), n(&s.slow_reads), n(&s.slowest_ms), n(&s.focus_kept), n(&s.focus_reset),
        n(&s.unreadable), n(&s.recovered), n(&s.matched), n(&s.inserted), n(&s.gave_up),
    )
}

/// Paused from the tray, or stepped aside for Khipu Dev ([`set_yielded`]): either one stops the
/// watch, and it runs again only once neither holds.
static HELD: std::sync::Mutex<(bool, bool)> = std::sync::Mutex::new((false, false));

fn hold(update: impl FnOnce(&mut (bool, bool))) {
    let mut held = HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    update(&mut held);
    REVISION.pause(held.0 || held.1);
}

pub fn set_paused(paused: bool) {
    hold(|held| held.0 = paused);
}

/// While Khipu Dev is open this copy types nothing, without touching the tray's own pause.
pub fn set_yielded(yielded: bool) {
    hold(|held| held.1 = yielded);
}

pub fn yielded() -> bool {
    HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).1
}
// Questions can stay open indefinitely. Cap the queue and never block the input thread.
static KEYS: OnceLock<SyncSender<Key>> = OnceLock::new();
static FAILED: AtomicBool = AtomicBool::new(false);

/// Both workers live for the entire process. A stopped worker cannot be
/// revived by toggling pause, and must not disable the independent launcher.
pub fn failed() -> bool {
    FAILED.load(Ordering::Acquire)
}

fn start_worker(name: &str, ctx: &egui::Context, run: impl FnOnce() + Send + 'static) {
    let repaint = ctx.clone();
    if std::thread::Builder::new().name(name.into()).spawn(move || {
        run();
        FAILED.store(true, Ordering::Release);
        repaint.request_repaint_of(egui::ViewportId::ROOT);
    }).is_err() {
        FAILED.store(true, Ordering::Release);
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
}

/// Called by `AppState` with the expansions and «No expandir en» as they are now. Only expansions
/// Khipu can write by itself take part: forms are answered in the launcher.
pub fn publish(file: &crate::yaml::model::MatchFile, excluded: &[crate::exclusions::ExcludedApp]) {
    let library = Library::new(file, excluded);
    let mut current = LIBRARY.lock().unwrap_or_else(|p| p.into_inner());
    REVISION.changed();
    *current = Some(Arc::new(library));
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    /// Take a baseline before waiting for text to land.
    Focus,
    /// Something that may have written text: look at the document.
    Text,
    /// The caret moved, text was deleted or a shortcut was used: start over.
    Reset,
}

/// Marks the keys Khipu sends itself, so the watch can tell them from anyone else's.
pub const OWN_INPUT: usize = 0x4B48_4950;

/// What a key press means for the watch. `None` for keys that only modify others.
fn classify(vk: VIRTUAL_KEY, ctrl: bool, alt: bool, win: bool) -> Option<Key> {
    const MODIFIERS: [VIRTUAL_KEY; 12] = [
        VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU,
        VK_RMENU, VK_LWIN, VK_RWIN, VK_CAPITAL,
    ];
    const MOVES: [VIRTUAL_KEY; 14] = [
        VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_BACK, VK_DELETE,
        VK_ESCAPE, VK_TAB, VK_RETURN, VK_INSERT,
    ];
    if MODIFIERS.contains(&vk) {
        return None;
    }
    // Ctrl + Alt together is AltGr, which writes characters (`@` on a Spanish keyboard).
    let shortcut = win || (ctrl != alt);
    if shortcut || MOVES.contains(&vk) || (0x70..=0x87).contains(&vk.0) {
        return Some(Key::Reset);
    }
    Some(Key::Text)
}

fn held(vk: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(vk.0 as i32) }) < 0
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // Khipu's own keys (its Ctrl+V) are not someone typing. Keys other programs send are:
        // the touch and on-screen keyboards, remote-support sessions, AutoHotkey. The document is
        // still what gets read, so a synthetic key can only make Khipu look, never decide.
        if !(info.flags.0 & LLKHF_INJECTED.0 != 0 && info.dwExtraInfo == OWN_INPUT)
            && let Some(key) = classify(
                VIRTUAL_KEY(info.vkCode as u16),
                held(VK_CONTROL),
                held(VK_MENU),
                held(VK_LWIN) || held(VK_RWIN),
            )
            && let Some(keys) = KEYS.get()
        {
            let _ = keys.try_send(key);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

// The notification has no document content. Even focus in our own window breaks continuity.
unsafe extern "system" fn focus_changed(
    _: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32,
) {
    if let Some(keys) = KEYS.get() {
        let _ = keys.try_send(Key::Focus);
    }
}

/// Starts the watch: one thread parked in `GetMessageW` for the hook, one parked on its channel
/// for the reading. Both cost nothing while nobody types.
pub fn start(ctx: egui::Context) -> Receiver<Questions> {
    let (requests, inbox) = channel();
    let (send, receive) = sync_channel(64);
    if KEYS.set(send).is_err() {
        return inbox;
    }
    start_worker("typing-hook", &ctx, || unsafe {
        let module = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).ok();
        let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module.map(Into::into), 0)
            else { return };
        let focus = SetWinEventHook(
            EVENT_OBJECT_FOCUS, EVENT_OBJECT_FOCUS, None, Some(focus_changed),
            0, 0, WINEVENT_OUTOFCONTEXT,
        );
        if !focus.is_invalid() {
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
            let _ = windows::Win32::UI::Accessibility::UnhookWinEvent(focus);
        }
        let _ = UnhookWindowsHookEx(hook);
    });
    let prompts = Prompts { ctx: ctx.clone(), send: requests };
    start_worker("typing-watch", &ctx, move || watch(receive, prompts));
    inbox
}

/// Where the watch is: the element being typed into and the caret it was last seen at.
struct Seen {
    target: Target,
    editor: Editor,
}

enum Editor {
    Classic(classic::Position),
    Automation(Automation),
}

struct Automation {
    element: IUIAutomationElement,
    provider: IUIAutomationElement,
    caret: IUIAutomationTextRange,
    position: Option<CaretAnchor>,
    // Some embedded editors expose a hint as a document around the empty caret.
    // Retain just the relation, never the hint or the document.
    end_relation: Option<i32>,
}

// Some providers move previously returned ranges along with the caret. Measure
// distances on a clone, without fetching the document or looking at its text.
#[derive(Clone, Copy, PartialEq, Eq)]
struct CaretPosition {
    left: i32,
    right: i32,
}

struct CaretAnchor {
    position: CaretPosition,
    span: IUIAutomationTextRange,
}

impl CaretAnchor {
    fn read(caret: &IUIAutomationTextRange) -> Option<Self> {
        unsafe {
            let span = caret.Clone().ok()?;
            let unit = TextUnit_Character;
            let left = span.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, unit, -CaretPosition::LIMIT).ok()?.checked_neg()?;
            let right = span.MoveEndpointByUnit(TextPatternRangeEndpoint_End, unit, CaretPosition::LIMIT).ok()?;
            Some(Self { position: CaretPosition { left, right }, span })
        }
    }

    fn added(&self, now: &Self, caret: &IUIAutomationTextRange, batch: usize) -> Option<String> {
        if self.position.right != now.position.right {
            return None;
        }
        if now.position.left < CaretPosition::LIMIT {
            let count = self.position.insertion(now.position, batch)?;
            if count == 0 {
                return Some(String::new());
            }
            let suffix = before_caret(caret, count)?;
            return (suffix.is_empty() || suffix.chars().count() == count).then_some(suffix);
        }
        // Far from the start, use the previous span's left edge as a local
        // landmark. Walk forward to the old insertion point, never across the
        // whole document. Only fetch the gap, with a hard limit on its size.
        unsafe {
            let gap = caret.Clone().ok()?;
            let start = TextPatternRangeEndpoint_Start;
            gap.MoveEndpointByRange(start, &self.span, start).ok()?;
            let distance = self.position.left;
            if gap.MoveEndpointByUnit(start, TextUnit_Character, distance).ok()? != distance
                || gap.CompareEndpoints(start, caret, start).ok()? > 0
            {
                return None;
            }
            let text = editable_text(&gap, batch)?;
            (text.chars().count() <= batch).then_some(text)
        }
    }
}

impl CaretPosition {
    const LIMIT: i32 = 32;

    fn empty(self) -> bool {
        self.left == 0 && self.right == 0
    }

    // Some providers replace an empty paragraph on the first edit. Even if
    // CompareEndpoints reports forward motion, moving to the old endpoint
    // can yield an empty range. Trust only a complete, bounded first edit.
    fn first_edit(self, now: Self, batch: usize) -> bool {
        self.empty() && self.insertion(now, batch).is_some_and(|count| count > 0)
    }

    // A new paragraph can replace the old endpoint anywhere in the document.
    // If an offset saturates we still have to prove the exact start directly.
    fn can_recover_gap(self, now: Self, batch: usize) -> bool {
        (1..=MAX_ADDED).contains(&batch) && self.right == now.right
            && ((now.left == Self::LIMIT && self.left >= Self::LIMIT - batch as i32)
                || self.insertion(now, batch).is_some_and(|count| count > 0))
    }

    fn insertion(self, now: Self, batch: usize) -> Option<usize> {
        if self.right != now.right || now.left >= Self::LIMIT {
            return None;
        }
        let n = usize::try_from(now.left.checked_sub(self.left)?).ok()?;
        (n <= batch.min(MAX_ADDED)).then_some(n)
    }
}

// A focus notification describes the field before typing. Sleeping on it and
// draining the channel would discard the first edit along with the reset.
//
// Teams, Word and the shell's autocomplete announce focus while someone types without
// moving it. A focus notice inside a batch of keys is therefore not a reset: `look`
// still refuses any text unless the window, the element and the caret are the ones seen.
fn text_batch(first: Key, keys: &Receiver<Key>, settle: impl FnOnce()) -> Option<usize> {
    if first == Key::Focus {
        return None;
    }
    settle();
    let mut count = usize::from(first == Key::Text);
    let mut clean = first != Key::Reset;
    for key in keys.try_iter() {
        clean &= key != Key::Reset;
        count += usize::from(key == Key::Text);
    }
    (clean && count > 0).then_some(count)
}

/// Whether a fresh look found an empty field. One window can hold several boxes, and an empty
/// one cannot continue what was typed in another; but a slow editor (Teams while it loads) can
/// also show an empty field for a moment after keys went into it, so the caller only trusts
/// this when no keys are still waiting to be read.
fn empty_editor(fresh: &Seen) -> bool {
    matches!(&fresh.editor, Editor::Automation(editor)
        if editor.position.as_ref().is_some_and(|p| p.position.empty()))
}

fn watch(keys: Receiver<Key>, prompts: Prompts) {
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
    }
    let Ok(uia) = (unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) })
    else {
        return;
    };
    let mut run = Run::default();
    let mut seen: Option<Seen> = None;
    let mut previous = None;
    // Keys whose text the editor had not shown yet at the last look. A slow editor (Word in
    // Outlook, Teams) can publish two keys' text at once; both belong to the next look.
    let mut pending = 0;
    // The window the keys since the last reset went to. A focus notice that stays in it keeps
    // them: Teams and Outlook announce focus, and rebuild the field, while someone types.
    let mut typing_in: Option<Target> = None;
    while let Ok(first) = keys.recv() {
        let revision = REVISION.active();
        // Check accessibility before closing the input batch. Characters
        // arriving during the provider call belong to the same observation.
        // Dropping the baseline prevents look from reading any fragment.
        if first == Key::Text && revision.is_some() && revision == previous
            && let Some(Seen { target, editor: Editor::Classic(_) }) = seen.as_ref()
            && (Target::capture() != Some(*target) || focused_element(&uia, *target).is_none())
        {
            seen = None;
            run.reset();
        }
        let batch = text_batch(first, &keys, || std::thread::sleep(SETTLE));
        let focus_only = batch.is_none() && first == Key::Focus && revision == previous;
        if (batch.is_none() && !focus_only) || revision != previous {
            run.reset();
            seen = None;
            pending = 0;
            typing_in = None;
        }
        previous = revision;
        let Some(revision) = revision else { continue };
        let Some(library) = LIBRARY.lock().unwrap_or_else(|p| p.into_inner()).clone() else { continue };
        if REVISION.active() != Some(revision) {
            continue;
        }
        // After focus or navigation, sample only the selection. Never interpret
        // existing text or an edit batched with a reset as a newly typed shortcut.
        let Some(batch) = batch else {
            let mut fresh = baseline(&uia, &library);
            // An activating editor may not expose a caret on the first query.
            if first == Key::Focus && fresh.is_none() && seen.is_none() {
                std::thread::sleep(SETTLE);
                if still_active(revision) {
                    fresh = baseline(&uia, &library);
                }
            }
            // Focus announced in the window being typed in: keep what was typed so far, and the
            // caret it was typed from. The next look still checks the field; if it is another
            // one, only the keys typed into it can count (see `look`).
            let now = fresh.as_ref().map(|f| f.target).or_else(Target::capture);
            let kept = focus_only && typing_in.is_some() && now == typing_in
                && !(pending == 0 && fresh.as_ref().is_some_and(empty_editor));
            STATS.focus(kept);
            if !kept {
                run.reset();
                pending = 0;
                typing_in = fresh.as_ref().map(|f| f.target);
                seen = fresh;
            }
            continue;
        };
        // Bounded: more keys than this between two readings are never read back as one shortcut.
        pending = (pending + batch).min(MAX_ADDED);
        if typing_in.is_none() {
            typing_in = Target::capture();
        }
        let started = Instant::now();
        let mut outcome = look(&uia, &library, &mut run, &mut seen, pending);
        if matches!(outcome, Look::Unchanged | Look::Unreadable) {
            std::thread::sleep(RETRY);
            if REVISION.active() != Some(revision) {
                continue;
            }
            outcome = look(&uia, &library, &mut run, &mut seen, pending);
        }
        STATS.read(started.elapsed());
        // An editor can acquire native focus during the first keystroke.
        // Subsequent focus notices refer to the target that received it.
        if let Some(sample) = &seen {
            typing_in = Some(sample.target);
        }
        match outcome {
            // Keys the field could not show yet are read back from it at the next look.
            Look::Unchanged => {}
            Look::Unreadable => Stats::bump(&STATS.unreadable),
            _ => pending = 0,
        }
        if let Look::Fire { rule, original, separator } = outcome {
            Stats::bump(&STATS.matched);
            if let Some(crate::yaml::model::MatchEntry::Simple(entry)) = library.file.entries.get(rule)
                && let Some(source) = seen.as_ref()
                && let Some(value) = prompts.resolve(entry, revision, source, &uia)
            {
                let mut value = crate::native_insert::expansion_lines(&value);
                if let Some(c) = separator {
                    if !value.is_empty() {
                        value.push(c);
                    }
                }
                fire(&uia, &value, &original, source, revision);
            }
            // Ignore input from the answer window, including the key that closed it.
            for _ in keys.try_iter() {}
            run.reset();
            pending = 0;
            seen = if REVISION.active() == Some(revision) {
                baseline(&uia, &library)
            } else {
                None
            };
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Look {
    Nothing,
    Unchanged,
    /// The field could not be read at all (an editor still loading, or rebuilding itself).
    Unreadable,
    Fire { rule: usize, original: String, separator: Option<char> },
}

/// A host exclusion applies to its embedded editor and vice versa.
fn allowed(host: u32, editor: u32, excluded: &[String], mut name: impl FnMut(u32) -> Option<String>) -> bool {
    let mut included = |pid| name(pid).is_some_and(|exe| !excluded.contains(&exe.to_lowercase()));
    excluded.is_empty() || (included(host) && (editor == host || included(editor)))
}

fn exe_name(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut size = buffer.len() as u32;
        let got = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(process);
        got.ok()?;
        let path = String::from_utf16_lossy(&buffer[..size as usize]);
        Some(path.rsplit('\\').next()?.to_owned())
    }
}

/// A browser can give many independent fields the same HWND. Bind the pick
/// before showing the launcher and keep COM objects on their owning thread.
pub fn bind_launcher(target: Target, revision: usize) -> Option<Sender<(String, isize)>> {
    let (ready, acknowledged) = channel();
    let (reply, pick) = channel::<(String, isize)>();
    std::thread::Builder::new().name("launcher-field".into()).spawn(move || {
        unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
        }
        let _ = guarded_pick(target, revision, ready, pick);
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }).ok()?;
    // Never let a hung accessibility provider hold the interface indefinitely.
    acknowledged.recv_timeout(Duration::from_millis(250)).ok()?;
    Some(reply)
}

fn guarded_pick(
    target: Target,
    revision: usize,
    ready: Sender<()>,
    pick: Receiver<(String, isize)>,
) -> Option<()> {
    let uia: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()? };
    if !still_active(revision) || Target::capture() != Some(target) {
        return None;
    }
    let original = focused_element(&uia, target)?;
    let valid = || {
        still_active(revision) && Target::capture() == Some(target)
            && focused_element(&uia, target).is_some_and(|now| unsafe {
                uia.CompareElements(&original, &now).is_ok_and(|same| same.as_bool())
            })
    };
    if !valid() {
        return None;
    }
    ready.send(()).ok()?;
    let (value, launcher) = pick.recv().ok()?;
    if !still_active(revision) || !target.wait_for_return(launcher) {
        return None;
    }
    // A page's focus handler may redirect the caret during activation.
    // Check after the renderer settles and again immediately before Ctrl+V.
    std::thread::sleep(Duration::from_millis(40));
    if valid() {
        target.insert_now(&crate::native_insert::expansion_lines(&value), &valid);
    }
    Some(())
}

fn focused_element(uia: &IUIAutomation, target: Target) -> Option<IUIAutomationElement> {
    unsafe {
        let element = uia.GetFocusedElement().ok()?;
        let provider = element.CurrentProcessId().ok()? as u32;
        if (provider != target.pid() && provider != target.edit_pid()) || element.CurrentIsPassword().ok()?.as_bool() {
            return None;
        }
        Some(element)
    }
}

// The cell editor owns focus. Its synchronized text and selection are exposed
// by the formula bar. Never search outside the editing window or use a value
// from the grid, which can be stale, formatted or from a different cell.
fn cell_editor(class: &str, executable: impl FnOnce() -> Option<String>) -> bool {
    class == "EXCEL6" && executable().is_some_and(|name| name.eq_ignore_ascii_case("excel.exe"))
}

fn text_provider(uia: &IUIAutomation, target: Target, element: &IUIAutomationElement)
    -> Option<(IUIAutomationElement, IUIAutomationTextPattern)>
{
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{TreeScope_Children, UIA_AutomationIdPropertyId};
    unsafe {
        if let Ok(pattern) = element.GetCurrentPatternAs(UIA_TextPatternId) {
            return Some((element.clone(), pattern));
        }
        if target.pid() != target.edit_pid()
            || !cell_editor(&element.CurrentClassName().ok()?.to_string(), || exe_name(target.pid()))
            || !element.CurrentHasKeyboardFocus().ok()?.as_bool()
        {
            return None;
        }
        let window = uia.ElementFromHandle(target.window()).ok()?;
        let condition = uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from("FormulaBar")).ok()?;
        let bars = window.FindAll(TreeScope_Children, &condition).ok()?;
        if bars.Length().ok()? != 1 {
            return None;
        }
        let bar = bars.GetElement(0).ok()?;
        if bar.CurrentProcessId().ok()? as u32 != target.pid()
            || bar.CurrentIsPassword().ok()?.as_bool()
            || bar.CurrentClassName().ok()?.to_string() != "XLFormulaBarEditor"
            || Target::capture() != Some(target)
        {
            return None;
        }
        let pattern = bar.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        Some((bar, pattern))
    }
}

/// Bind the keyboard target and the surface reporting its empty caret.
fn focused(uia: &IUIAutomation, target: Target) -> Option<(IUIAutomationElement, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextRange)> {
    unsafe {
        let element = focused_element(uia, target)?;
        let (provider, text) = text_provider(uia, target, &element)?;
        let selection = text.GetSelection().ok()?;
        if selection.Length().ok()? != 1 {
            return None;
        }
        let caret = selection.GetElement(0).ok()?;
        if caret.CompareEndpoints(TextPatternRangeEndpoint_Start, &caret, TextPatternRangeEndpoint_End).ok()? != 0 {
            return None;
        }
        Some((element, provider, text, caret))
    }
}

fn baseline(uia: &IUIAutomation, library: &Library) -> Option<Seen> {
    let target = Target::capture()?;
    if !allowed(target.pid(), target.edit_pid(), &library.excluded, exe_name) {
        return None;
    }
    if target.classic_edit().is_some() {
        // Save As can take several hundred milliseconds to initialize its UIA
        // provider. Record only offsets before that call, or we can miss the
        // entire first word. Every sample checks both native password flags.
        // Check UIA before reading any text and before any replacement.
        let pos = classic::position(target)?;
        return Some(Seen { target, editor: Editor::Classic(pos) });
    }
    let (element, provider, text, caret) = focused(uia, target)?;
    let end_relation = if target.pid() != target.edit_pid() {
        unsafe {
            text.DocumentRange().ok().and_then(|doc| {
                caret.CompareEndpoints(TextPatternRangeEndpoint_Start, &doc, TextPatternRangeEndpoint_End).ok()
            })
        }
    } else {
        None
    };
    (unsafe { GetForegroundWindow() } == target.window()).then_some(Seen {
        target, editor: Editor::Automation(Automation { element, provider, position: CaretAnchor::read(&caret), caret, end_relation })
    })
}

fn changed_hint(before: Option<i32>, after: Option<i32>, batch: usize) -> bool {
    matches!((before, after), (Some(a), Some(b)) if a < 0 && b > 0)
        && (1..=MAX_ADDED).contains(&batch)
}

// Teams can discard its initial hint node. The old endpoint now compares *after*
// the new one. Require the entire new document to fit the observed keystrokes
// and to be exactly the same range of text immediately before the new caret.
fn first_fragment(element: &IUIAutomationElement, caret: &IUIAutomationTextRange, batch: usize) -> Option<String> {
    unsafe {
        let text: IUIAutomationTextPattern = element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let value = text.DocumentRange().ok()?.GetText((2 * batch + 1) as i32).ok()?.to_string();
        let n = value.chars().count();
        if n == 0 || n > batch || value.chars().any(char::is_control) {
            return None;
        }
        let range = caret.Clone().ok()?;
        range.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -(n as i32)).ok()?;
        let left = range.GetText((2 * batch + 1) as i32).ok()?;
        left.iter().copied().eq(value.encode_utf16()).then_some(value)
    }
}

fn look(uia: &IUIAutomation, library: &Library, run: &mut Run, seen: &mut Option<Seen>, batch: usize) -> Look {
    let Some(next) = baseline(uia, library) else {
        *seen = None;
        return Look::Unreadable;
    };
    // Nothing to compare against â€” the field was not readable before, or it is not the element
    // that was (Teams and Outlook rebuild theirs as people type): the keys are read back from the
    // text just before the caret, exactly as many as were pressed.
    if let Editor::Automation(now) = &next.editor
        && !seen.as_ref().is_some_and(|s| s.target == next.target && match &s.editor {
            Editor::Automation(old) => unsafe {
                uia.CompareElements(&old.element, &now.element).is_ok_and(|same| same.as_bool())
            },
            Editor::Classic(_) => false,
        })
    {
        let typed = batch.min(MAX_ADDED);
        let before = before_caret(&now.caret, run.len() + typed);
        *seen = Some(next);
        let Some(before) = before else {
            run.reset();
            return Look::Nothing;
        };
        Stats::bump(&STATS.recovered);
        let added = run.resume(&before, typed).to_owned();
        return match_added(run, &library.triggers, &added);
    }
    let added = seen.as_ref().filter(|s| s.target == next.target).and_then(|previous| unsafe {
        let (s, now) = match (&previous.editor, &next.editor) {
            (Editor::Classic(old), Editor::Classic(new)) =>
                return old.added(next.target, *new, batch),
            (Editor::Automation(old), Editor::Automation(new)) => (old, new),
            _ => return None,
        };
        let Automation { element, caret, end_relation, position, provider } = now;
        if !uia.CompareElements(&s.element, element).ok()?.as_bool() {
            return None;
        }
        if let (Some(old), Some(new)) = (&s.position, position)
            && old.position.first_edit(new.position, batch)
        {
            return old.added(new, caret, batch);
        }
        // From where the caret was to where it is: exactly what was typed in between.
        let between = caret.Clone().ok()?;
        let direction = between.CompareEndpoints(TextPatternRangeEndpoint_Start, &s.caret, TextPatternRangeEndpoint_Start).ok()?;
        if direction == 0 && let (Some(old), Some(new)) = (&s.position, position) {
            return old.added(new, caret, batch);
        }
        if direction < 0 {
            run.reset();
            if changed_hint(s.end_relation, *end_relation, batch) {
                return first_fragment(provider, caret, batch);
            }
            return None;
        }
        between.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &s.caret, TextPatternRangeEndpoint_Start).ok()?;
        let delta = editable_text(&between, batch)?;
        // PowerPoint can report forward motion but expose an empty interval
        // at the start of a list item. Read back only the verified growth.
        if delta.is_empty() && direction > 0
            && let (Some(old), Some(new)) = (&s.position, position)
            && old.position.can_recover_gap(new.position, batch)
        {
            if new.position.left < CaretPosition::LIMIT {
                return old.added(new, caret, batch);
            }
            return gap_from_caret(&s.caret, caret, batch);
        }
        Some(delta)
    });
    // An endpoint can move before the provider exposes its text. Preserve
    // the old baseline for the retry so that edit is not lost.
    if added.as_deref() == Some("") {
        return Look::Unchanged;
    }
    *seen = Some(next);
    let Some(added) = added else {
        run.reset();
        return Look::Nothing;
    };
    // More characters than keys is not typing: a click moved the caret past existing text.
    if added.chars().count() > MAX_ADDED.min(batch) {
        run.reset();
        return Look::Nothing;
    }
    match_added(run, &library.triggers, &added)
}

// Across paragraph boundaries some providers collapse MoveEndpointByRange
// onto the new caret even though comparisons still distinguish the two.
// Rebuild the range backwards, stopping only at the exact former endpoint.
fn gap_from_caret(
    previous: &IUIAutomationTextRange,
    caret: &IUIAutomationTextRange,
    batch: usize,
) -> Option<String> {
    unsafe {
        let gap = caret.Clone().ok()?;
        let start = TextPatternRangeEndpoint_Start;
        for count in 1..=batch.min(MAX_ADDED) {
            if gap.MoveEndpointByUnit(start, TextUnit_Character, -1).ok()? != -1 {
                return None;
            }
            let offset = gap.CompareEndpoints(start, previous, start).ok()?;
            if offset < 0 {
                return None;
            }
            if offset == 0 {
                let value = editable_text(&gap, count)?;
                return (value.is_empty() || value.chars().count() == count).then_some(value);
            }
        }
        None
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

fn editable_text(range: &IUIAutomationTextRange, limit: usize) -> Option<String> {
    let cap = i32::try_from(limit.checked_mul(2)?.checked_add(2)?).ok()?;
    unsafe {
        let raw = range.GetText(cap).ok()?;
        if raw.len() >= cap as usize {
            return None;
        }
        let full = raw.to_string();
        if full.starts_with('•') && full.len() > '•'.len_utf8() {
            let rest = range.Clone().ok()?;
            if rest.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, 1).ok()? == 1
                && let Some(body) = without_marker(&full, &rest.GetText(cap).ok()?.to_string())
            {
                return Some(body.to_owned());
            }
        }
        Some(full)
    }
}

/// The last `chars` characters before an empty caret, fewer at the start of the text.
fn before_caret(caret: &IUIAutomationTextRange, chars: usize) -> Option<String> {
    unsafe {
        let range = caret.Clone().ok()?;
        range.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -(chars as i32)).ok()?;
        editable_text(&range, chars)
    }
}

fn match_added(run: &mut Run, triggers: &Triggers, added: &str) -> Look {
    let mut chars = added.chars().peekable();
    while let Some(c) = chars.next() {
        let Some(hit) = run.push(c, triggers) else { continue };
        // A fast space may arrive in the same editor update as the final letter.
        // Keep it in both the verified selection and the replacement.
        let separator = match chars.peek().copied() {
            None => (hit.separator_bytes > 0).then_some(c),
            Some(' ') if hit.separator_bytes == 0 && chars.clone().nth(1).is_none() => Some(' '),
            _ => continue,
        };
        let mut original = hit.original;
        original.extend(separator);
        return Look::Fire { rule: hit.rule, original, separator };
    }
    Look::Nothing
}

#[derive(Debug, PartialEq, Eq)]
enum Selection {
    Waiting,
    Confirmed,
    Abort,
}

// Only the old empty caret is a legitimate intermediate state in an asynchronous editor.
fn selection_state(exact_range: bool, old_caret: bool, text_matches: impl FnOnce() -> bool) -> Selection {
    if exact_range && text_matches() {
        Selection::Confirmed
    } else if !exact_range && old_caret {
        Selection::Waiting
    } else {
        Selection::Abort
    }
}

impl Seen {
    fn current(&self, uia: &IUIAutomation, revision: usize) -> bool {
        unsafe {
            REVISION.active() == Some(revision)
                && Target::capture() == Some(self.target)
                && match &self.editor {
                    Editor::Classic(pos) => focused_element(uia, self.target).is_some()
                        && classic::position(self.target) == Some(*pos),
                    Editor::Automation(s) => uia.GetFocusedElement().is_ok_and(|now| {
                        uia.CompareElements(&s.element, &now).is_ok_and(|same| same.as_bool())
                            && now.CurrentIsPassword().is_ok_and(|password| !password.as_bool())
                    }),
                }
        }
    }
}

/// Select only at the original caret. A different field can share both HWND and process.
fn fire(uia: &IUIAutomation, value: &str, original: &str, source: &Seen, revision: usize) {
    if value.is_empty() || value.contains('\0') || !source.current(uia, revision) {
        return;
    }
    let target = source.target;
    let automation = match &source.editor {
        Editor::Classic(pos) => {
            if pos.replace(target, original, value, || still_active(revision)
                && focused_element(uia, target).is_some())
            {
                Stats::bump(&STATS.inserted);
            }
            return;
        }
        Editor::Automation(s) => s,
    };
    let Some((element, provider, _, caret)) = focused(uia, target) else { return };
    unsafe {
        if !uia.CompareElements(&automation.element, &element).is_ok_and(|same| same.as_bool())
            || !uia.CompareElements(&automation.provider, &provider).is_ok_and(|same| same.as_bool())
            || !caret.Compare(&automation.caret).is_ok_and(|same| same.as_bool())
        {
            return;
        }
        let Ok(range) = caret.Clone() else { return };
        let units = original.encode_utf16().count() as i32;
        let matches = |r: &IUIAutomationTextRange| {
            editable_text(r, units as usize).is_some_and(|s| s == original)
        };
        let source_current = || source.current(uia, revision)
            && Target::capture() == Some(target) && REVISION.active() == Some(revision);
        if range.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -units).is_err()
            || !matches(&range) || !source_current() || range.Select().is_err()
        {
            return;
        }

        // Selecting the mirrored range switches Excel from in-cell editing to
        // the very formula bar that supplied it. Pin that exact provider now.
        // Any other focus change (including another workbook) invalidates it.
        let Some(destination) = Target::capture() else { return };
        let mirrored = uia.CompareElements(&element, &provider).is_ok_and(|same| !same.as_bool());
        if destination != target && (!mirrored || destination.window() != target.window()
            || destination.pid() != target.pid() || destination.edit_pid() != target.edit_pid())
        {
            return;
        }
        let current = || {
            if destination == target {
                return source_current();
            }
            still_active(revision) && Target::capture() == Some(destination)
                && focused_element(uia, destination).is_some_and(|now| {
                    uia.CompareElements(&now, &provider).is_ok_and(|same| same.as_bool())
                        && now.CurrentHasKeyboardFocus().is_ok_and(|focus| focus.as_bool())
                })
        };
        let check = || -> Option<Selection> {
            if !current() {
                return None;
            }
            // The embedded provider can refresh its text pattern after Select.
            // Ask the original element again. Never substitute a different field.
            let text: IUIAutomationTextPattern = provider.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let selection = text.GetSelection().ok()?;
            match selection.Length().ok()? {
                0 => return Some(Selection::Waiting),
                1 => {}
                _ => return None,
            }
            let selected = selection.GetElement(0).ok()?;
            let same = |other: &IUIAutomationTextRange| -> Option<bool> {
                let a = TextPatternRangeEndpoint_Start;
                let b = TextPatternRangeEndpoint_End;
                Some(selected.CompareEndpoints(a, other, a).ok()? == 0
                    && selected.CompareEndpoints(b, other, b).ok()? == 0)
            };
            let exact = same(&range)?;
            let waiting = !exact && same(&caret)?;
            Some(selection_state(exact, waiting, || matches(&selected)))
        };
        let start = Instant::now();
        if target.pid() != target.edit_pid() {
            // Give the renderer one frame to publish the selection after activation.
            std::thread::sleep(Duration::from_millis(16));
        }
        while start.elapsed() < SELECT_TIMEOUT {
            match check() {
                Some(Selection::Waiting) => std::thread::sleep(Duration::from_millis(5)),
                Some(Selection::Confirmed) => {
                    // insert_now independently rechecks the Win32 target after this callback.
                    let valid = || check() == Some(Selection::Confirmed) && current();
                    if destination.insert_now(value, &valid) {
                        Stats::bump(&STATS.inserted);
                    } else if valid() {
                        // A refused paste must not leave the trigger selected for the next key.
                        let _ = caret.Select();
                    }
                    return;
                }
                _ => return,
            }
        }
        // Never force a stale selection back after a timeout or focus change.
        Stats::bump(&STATS.gave_up);
    }
}

#[cfg(test)]
mod desktop_test;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_intervals_in_later_paragraphs_require_verified_growth() {
        let p = |left, right| CaretPosition { left, right };
        let prev = p(19, 0);
        assert!(prev.can_recover_gap(p(20, 0), 1));
        assert!(prev.can_recover_gap(p(22, 0), 3));
        assert!(!prev.can_recover_gap(p(21, 0), 1));
        assert!(!prev.can_recover_gap(p(19, 0), 1));
        assert!(!prev.can_recover_gap(p(18, 0), 1));
        assert!(!p(19, 1).can_recover_gap(p(20, 0), 1));
        let far = p(CaretPosition::LIMIT, 0);
        assert!(!prev.can_recover_gap(far, 1));
        assert!(far.can_recover_gap(far, 1));
        assert!(!far.can_recover_gap(far, 0));
    }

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
    fn first_edit_requires_the_whole_field_to_fit_the_observed_keys() {
        let p = |left, right| CaretPosition { left, right };
        let empty = p(0, 0);
        assert!(empty.first_edit(p(1, 0), 1));
        assert!(empty.first_edit(p(3, 0), 3));
        assert!(!empty.first_edit(empty, 1));
        assert!(!empty.first_edit(p(2, 0), 1));
        assert!(!empty.first_edit(p(1, 1), 1));
        assert!(!p(0, 1).first_edit(p(1, 0), 1));
        assert!(!p(1, 0).first_edit(p(2, 0), 1));
    }

    #[test]
    fn only_the_in_cell_editor_can_consult_the_formula_bar() {
        assert!(cell_editor("EXCEL6", || Some("EXCEL.EXE".into())));
        assert!(!cell_editor("EXCEL7", || panic!("do not inspect the grid")));
        assert!(!cell_editor("EXCEL6", || Some("other.exe".into())));
        assert!(!cell_editor("EXCEL6", || None));
    }

    #[test]
    fn live_ranges_require_bounded_growth_at_the_same_distance_from_the_end() {
        let old = CaretPosition { left: 17, right: 3 };
        let change = |left, right| old.insertion(CaretPosition { left, right }, 2);
        assert_eq!(change(18, 3), Some(1));
        assert_eq!(change(19, 3), Some(2));
        assert_eq!(change(20, 3), None);
        assert_eq!(change(18, 2), None);
        assert_eq!(change(16, 3), None);
        let near = CaretPosition { left: CaretPosition::LIMIT - 1, right: 0 };
        assert_eq!(near.insertion(CaretPosition { left: CaretPosition::LIMIT, right: 0 }, 1), None);
    }

    #[test]
    fn focus_alone_never_matches_and_does_not_consume_the_first_edit() {
        let (tx, rx) = channel();
        tx.send(Key::Text).unwrap();
        assert_eq!(text_batch(Key::Focus, &rx, || panic!("late baseline")), None);
        let first = rx.try_recv().unwrap();
        assert_eq!(text_batch(first, &rx, || tx.send(Key::Text).unwrap()), Some(2));
        assert_eq!(text_batch(Key::Text, &rx, || tx.send(Key::Reset).unwrap()), None);
        assert_eq!(text_batch(Key::Reset, &rx, || tx.send(Key::Text).unwrap()), None);
    }

    /// Teams, Word and Save As announce focus while someone types without moving it. Inside a
    /// batch that notice counts as no key at all — `look` still demands the same window, element
    /// and caret — so it can neither end a shortcut halfway nor let one extra character in.
    #[test]
    fn a_focus_notice_among_keys_is_not_a_key_and_not_a_reset() {
        let (tx, rx) = channel();
        assert_eq!(text_batch(Key::Text, &rx, || tx.send(Key::Focus).unwrap()), Some(1));
        assert_eq!(text_batch(Key::Text, &rx, || {
            tx.send(Key::Focus).unwrap();
            tx.send(Key::Text).unwrap();
        }), Some(2));
        assert_eq!(text_batch(Key::Text, &rx, || {
            tx.send(Key::Focus).unwrap();
            tx.send(Key::Reset).unwrap();
        }), None);
    }

    #[test]
    fn only_a_disappearing_embedded_hint_can_restart_at_the_first_character() {
        assert!(changed_hint(Some(-1), Some(1), 1));
        for (before, after) in [(None, None), (Some(-1), None), (Some(0), Some(1)),
            (Some(-1), Some(0)), (Some(1), Some(-1)), (Some(-1), Some(-1))] {
            assert!(!changed_hint(before, after, 1));
        }
        assert!(!changed_hint(Some(-1), Some(1), 0));
        assert!(!changed_hint(Some(-1), Some(1), MAX_ADDED + 1));
    }

    #[test]
    fn embedded_editors_obey_both_exclusions_before_reading() {
        let name = |pid| match pid {
            1 => Some("Host.exe".to_owned()),
            2 => Some("Editor.exe".to_owned()),
            _ => None,
        };
        assert!(allowed(1, 2, &[], |_| panic!("unnecessary lookup")));
        assert!(allowed(1, 2, &["other.exe".into()], name));
        assert!(!allowed(1, 2, &["host.exe".into()], name));
        assert!(!allowed(1, 2, &["editor.exe".into()], name));
        assert!(!allowed(1, 3, &["other.exe".into()], name));
    }

    #[test]
    fn old_questions_follow_a_prefix_change_in_the_live_index_and_after_restart() {
        use crate::yaml::model::{MatchEntry, MatchFile};
        use crate::transfer::{build_export, library_issues, prepare_native};
        // Frozen input using Khipu's v1 wrapper, independent of today's writer.
        let source = r#"matches:
- trigger: ';b'
  replace: '{{khipu}}'
  label: Pedido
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
"#;
        let mut file = MatchFile::from_str(source).unwrap();
        let MatchEntry::Simple(m) = &mut file.entries[0] else { panic!() };
        let spec = crate::native_insert::form(m).unwrap();
        m.rename(";ñuevo");
        let verify = |lib: &MatchFile| {
            assert!(library_issues(lib).is_empty());
            let index = Library::new(lib, &[]);
            for (trigger, fires) in [(";b", false), (";ñuevo", true)] {
                let result = match_added(&mut Run::default(), &index.triggers, trigger);
                assert_eq!(matches!(result, Look::Fire { rule: 0, .. }), fires);
            }
            let MatchEntry::Simple(saved) = &lib.entries[0] else { panic!() };
            assert_eq!(crate::native_insert::form(saved).as_ref(), Some(&spec));
            assert_eq!(saved.label.as_deref(), Some("Pedido"));
            let mut export = build_export(&lib.entries, |_| Some("Demo".into()), |_| false, |_| true);
            assert!(prepare_native(&[], &mut export).is_empty());
            assert_eq!(export.expansions.len(), 1);
            assert_eq!(export.expansions[0].vars, vec![spec.questions()]);
        };
        verify(&file);
        let text = file.to_string_with_banner().unwrap();
        assert!(!text.contains(".cmd") && !text.contains("script"));
        verify(&MatchFile::from_str(&text).unwrap());

        // A structurally valid wrapper belonging to a different shortcut is
        // never repaired into a trusted form during an unrelated save.
        let mismatch = source.replace("';b'", "';wrong'");
        let mut incompatible = MatchFile::from_str(&mismatch).unwrap();
        assert_eq!(library_issues(&incompatible).len(), 1);
        incompatible.entries.extend(file.entries);
        let saved = incompatible.to_string_with_banner().unwrap();
        let reopened = MatchFile::from_str(&saved).unwrap();
        assert_eq!(library_issues(&reopened).len(), 1);
        let MatchEntry::Simple(kept) = &reopened.entries[0] else { panic!() };
        assert_eq!(kept.vars[0].params["args"][1].as_str(), Some("3b62"));
        assert!(!supported(&reopened.entries[0]));
    }

    #[test]
    fn saved_questions_are_indexed_but_disabled_and_untrusted_entries_stay_out() {
        use crate::yaml::form::{FormField, FormSpec};
        use crate::yaml::model::{MatchEntry, MatchFile, SimpleMatch};
        let spec = FormSpec {
            template: "Hola [[nombre]]".into(),
            fields: vec![FormField { name: "nombre".into(), ..Default::default() }],
            date: None,
        };
        let mut file = MatchFile::default();
        for name in [";testformat", ";off", ";external"] {
            let mut var = spec.to_var(name);
            if name == ";external" {
                var.params.get_mut("args").unwrap().as_sequence_mut().unwrap()[0] =
                    serde_norway::Value::String("unknown.cmd".into());
            }
            file.entries.push(MatchEntry::Simple(SimpleMatch {
                trigger: name.into(), replace: "{{khipu}}".into(), label: None, vars: vec![var],
            }));
        }
        file.off.insert(";off".into());
        file.entries.push(MatchEntry::Simple(SimpleMatch {
            trigger: ";test".into(), replace: "demo".into(), label: None, vars: vec![],
        }));
        let lib = Library::new(&file, &[]);
        let mut run = Run::default();
        assert_eq!(match_added(&mut run, &lib.triggers, ";test"), Look::Nothing);
        assert_eq!(match_added(&mut run, &lib.triggers, "format"), Look::Fire {
            rule: 0, original: ";testformat".into(), separator: None,
        });
        assert_eq!(match_added(&mut run, &lib.triggers, ";test "), Look::Fire {
            rule: 3, original: ";test ".into(), separator: Some(' '),
        });
        for name in [";off", ";external"] {
            assert_eq!(match_added(&mut run, &lib.triggers, name), Look::Nothing);
        }
    }

    #[test]
    fn a_fast_space_in_the_same_update_is_preserved_but_more_letters_cancel() {
        let index = Triggers::new([(0, ";demo")]);
        let mut run = Run::default();
        assert_eq!(match_added(&mut run, &index, ";de"), Look::Nothing);
        assert_eq!(match_added(&mut run, &index, "mo "), Look::Fire {
            rule: 0, original: ";demo ".into(), separator: Some(' '),
        });
        assert_eq!(match_added(&mut run, &index, ";demoX"), Look::Nothing);
    }

    #[test]
    fn only_a_confirmation_space_survives_replacement() {
        let mut run = Run::default();
        for (names, separator) in [([":a", ":abc"], Some(' ')), ([":a ", ":abc"], None)] {
            let triggers = Triggers::new(names.into_iter().enumerate());
            assert_eq!(match_added(&mut run, &triggers, ":a "), Look::Fire {
                rule: 0, original: ":a ".into(), separator,
            });
        }
    }

    #[test]
    fn pause_and_settings_invalidate_pending_replacements() {
        let revision = Revision::default();
        let started = revision.active().unwrap();
        revision.pause(false);
        assert_eq!(revision.active(), Some(started));
        revision.pause(true);
        revision.changed();
        revision.pause(true);
        assert_eq!(revision.active(), None);
        revision.pause(false);
        let resumed = revision.active().unwrap();
        assert_ne!(started, resumed);
        revision.changed();
        assert_ne!(revision.active(), Some(resumed));
    }

    #[test]
    fn only_read_the_original_range_even_if_another_selection_has_identical_text() {
        assert_eq!(selection_state(false, false, || true), Selection::Abort);
        assert_eq!(selection_state(false, false, || unreachable!()), Selection::Abort);
        assert_eq!(selection_state(false, true, || unreachable!()), Selection::Waiting);
        assert_eq!(selection_state(true, false, || false), Selection::Abort);
        assert_eq!(selection_state(true, false, || true), Selection::Confirmed);
    }

    #[test]
    fn a_cancelled_paste_never_opens_the_clipboard() {
        use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
        let before = unsafe { GetClipboardSequenceNumber() };
        assert!(!crate::paste::paste_checked("demo", 0, None, &|| false));
        assert_eq!(before, unsafe { GetClipboardSequenceNumber() });
    }

    #[test]
    fn keys_that_write_are_looked_at_and_moves_start_over() {
        let a = VIRTUAL_KEY(0x41);
        assert_eq!(classify(a, false, false, false), Some(Key::Text));
        // AltGr writes characters; Ctrl or Alt alone, or Win, are shortcuts.
        assert_eq!(classify(VIRTUAL_KEY(0x32), true, true, false), Some(Key::Text));
        assert_eq!(classify(a, true, false, false), Some(Key::Reset));
        assert_eq!(classify(a, false, true, false), Some(Key::Reset));
        assert_eq!(classify(a, false, false, true), Some(Key::Reset));
        assert_eq!(classify(VK_BACK, false, false, false), Some(Key::Reset));
        assert_eq!(classify(VK_LEFT, false, false, false), Some(Key::Reset));
        assert_eq!(classify(VIRTUAL_KEY(0x74), false, false, false), Some(Key::Reset));
        assert_eq!(classify(VK_LSHIFT, false, false, false), None);
    }
}
