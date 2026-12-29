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
//! **Three steps, each with its own evidence.** The keys say a trigger was just typed
//! (`keyboard`); the document says it is there, wherever it can be read (`field`); and nothing
//! typed meanwhile gets in between, because the keys that follow wait until the expansion is in.
//! Reading the document alone fails in the many programs that do not show their text; counting
//! keys alone erases the wrong characters when a program changed them. Together, a program that
//! cannot be read is no obstacle, and one that can is never trusted to be what the keys say.
//!
//! **The place is never a guess**: same window, same field, no click and no caret movement since
//! the trigger began. Otherwise it stays as it was typed.
//!
//! **Respected before remembering anything:** the tray's pause, the «No expandir en» list, password
//! fields and Khipu's own windows. Only the last few characters are kept, in memory, until the
//! caret moves; nothing typed is logged.
//!
//! Triggers no keyboard writes by itself (another script through an input method, an emoji) are
//! recognized in the document alone, as it is typed ([`Composed`]).
//!
//! Not here: drawing questions (the launcher answers them), and the matching rules themselves
//! (`crates/typing`).

use crate::native_insert::Target;
use crate::wake::Wake;
mod classic;
mod field;
mod keyboard;
use field::{Before, Clue, Focused, Way, Written};
pub use keyboard::{Chord, Hold, Room, OWN_INPUT, another_waits, send_paste, send_room, send_text};
use keyboard::{Event, Typed};
use khipu_typing::{Run, Triggers};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::IUIAutomation;

/// How long a key gets to land before its text is looked at.
const SETTLE: Duration = Duration::from_millis(25);

/// The expansions the watcher may use, rebuilt by the window whenever they change.
struct Library {
    triggers: Triggers,
    /// The ones keys alone do not tell: written through an input method or picked, like an emoji.
    composed: Triggers,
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

/// Every character is one a keyboard in a Latin script writes.
fn written_by_keys(trigger: &str) -> bool {
    trigger.chars().all(|c| matches!(c, '\0'..='\u{36F}' | '\u{1E00}'..='\u{1EFF}' | '\u{2010}'..='\u{20BF}'))
}

impl Library {
    fn new(file: &crate::yaml::model::MatchFile, excluded: &[crate::exclusions::ExcludedApp]) -> Self {
        use crate::yaml::model::MatchEntry;
        let typed: Vec<_> = file.entries.iter().enumerate().filter_map(|(i, e)| match e {
            MatchEntry::Simple(m) if !file.is_off(&m.trigger) && supported(e) =>
                Some((i, m.trigger.as_str())),
            _ => None,
        }).collect();
        Self {
            triggers: Triggers::new(typed.iter().copied()),
            composed: Triggers::new(typed.iter().copied().filter(|(_, name)| !written_by_keys(name))),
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
    /// What is typed until they are on screen is for them.
    pub hold: Hold,
    taken: Arc<Mutex<Taken>>,
}

/// Whether anybody is asking them yet. The worker does not wait for ever for a window that never
/// comes up, and a window does not come up for a worker that stopped waiting.
#[derive(Clone, Copy, PartialEq)]
enum Taken {
    NotYet,
    Asked,
    TooLate,
}

/// The first to say what became of them settles it. Returns whether it was `what`.
fn settle(taken: &Mutex<Taken>, what: Taken) -> bool {
    let mut taken = taken.lock().unwrap_or_else(|p| p.into_inner());
    if *taken == Taken::NotYet {
        *taken = what;
    }
    *taken == what
}

impl Questions {
    /// Called as they are about to be shown: `false` when nobody is waiting for them any more.
    pub fn take(&self) -> bool {
        still_active(self.revision) && !self.target.left() && settle(&self.taken, Taken::Asked)
    }
}

/// How long the questions have to show up.
const SHOW_UP: Duration = Duration::from_secs(5);
/// How often a wait looks at whether it still makes sense.
const LOOK_AGAIN: Duration = Duration::from_millis(500);

/// The answer, however long the person takes over it once the questions are up. Closing them drops
/// the sender, and a pause or a change to the library ends the wait too.
fn answer(receive: &Receiver<(String, isize)>, taken: &Mutex<Taken>, active: &dyn Fn() -> bool, show_up: Duration) -> Option<(String, isize)> {
    use std::sync::mpsc::RecvTimeoutError;
    let until = Instant::now() + show_up;
    loop {
        match receive.recv_timeout(LOOK_AGAIN.min(show_up)) {
            Ok(answered) => return Some(answered),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) if !active() => return None,
            Err(RecvTimeoutError::Timeout) if Instant::now() >= until && settle(taken, Taken::TooLate) => return None,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// While it lives, what is typed is not for the field that was asked about.
struct Muted;

impl Muted {
    fn begin() -> Self {
        keyboard::mute(true);
        Self
    }
}

impl Drop for Muted {
    fn drop(&mut self) {
        keyboard::mute(false);
    }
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
    wake: Wake,
    send: Sender<Questions>,
}

impl Prompts {
    /// Hands the questions to the interface and waits. No answers ever go to the ordinary paste path.
    fn ask(&self, target: Target, spec: crate::yaml::form::FormSpec, title: String, revision: usize, hold: Hold) -> Option<(String, isize)> {
        let _muted = Muted::begin();
        let (reply, receive) = channel();
        let taken = Arc::new(Mutex::new(Taken::NotYet));
        self.send.send(Questions { target, spec, title, reply, revision, hold, taken: taken.clone() }).ok()?;
        self.wake.wake();
        answer(&receive, &taken, &|| still_active(revision), SHOW_UP)
    }

    /// Asks, and waits for the window to have the keyboard again once there is an answer.
    fn resolve(&self, entry: &crate::yaml::model::SimpleMatch, revision: usize, place: field::Place, uia: &IUIAutomation, hold: Hold) -> Option<(String, field::Place)> {
        let spec = crate::native_insert::form(entry)?;
        let target = place.target;
        let active = || still_active(revision);
        if !active() {
            return None;
        }
        // A page that builds its field again with every letter may have done so since.
        #[allow(clippy::result_large_err)] // See `Place::again`.
        let place = if place.current(uia) { place } else {
            (0..10).try_fold(place, |place, _| match place.again(uia, &active) {
                Ok(found) => Err(Some(found)),
                Err(_) if !active() || target.left() => Err(None),
                Err(same) => { std::thread::sleep(Duration::from_millis(10)); Ok(same) }
            }).err()??
        };
        let bookmark = match &place.way {
            Way::Classic(position, _) => Some(position.bookmark(target)?),
            _ => None,
        };
        let title = entry.label.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| entry.trigger.clone());
        let (value, launcher) = self.ask(target, spec, title, revision, hold)?;
        if !still_active(revision) || !target.wait_for_return(launcher) {
            return None;
        }
        if let Some(bookmark) = bookmark {
            bookmark.restore(target)?;
        }
        Some((value, place))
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
    matched: AtomicUsize,
    selected: AtomicUsize,
    erased: AtomicUsize,
    refused: AtomicUsize,
    unwritten: AtomicUsize,
    slowest_ms: AtomicUsize,
}

static STATS: Stats = Stats {
    matched: AtomicUsize::new(0),
    selected: AtomicUsize::new(0),
    erased: AtomicUsize::new(0),
    refused: AtomicUsize::new(0),
    unwritten: AtomicUsize::new(0),
    slowest_ms: AtomicUsize::new(0),
};

impl Stats {
    fn found(&self, took: Duration) {
        self.slowest_ms.fetch_max(took.as_millis() as usize, Ordering::Relaxed);
    }

    fn wrote(&self, how: Written) {
        Self::bump(match how {
            Written::Selected => &self.selected,
            Written::Erased => &self.erased,
            Written::Moved | Written::No => &self.unwritten,
        });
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
        "Typing: matched {}, replaced in the text {}, replaced with keys {}, not where expected {}, not written {}, slowest check {} ms",
        n(&s.matched), n(&s.selected), n(&s.erased), n(&s.refused), n(&s.unwritten), n(&s.slowest_ms),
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
    if let Some(wake) = LISTENER.get() {
        wake.wake();
    }
}

static FAILED: AtomicBool = AtomicBool::new(false);
/// Whoever shows whether expansions work, from [`start`] on.
static LISTENER: OnceLock<Wake> = OnceLock::new();

/// What keeps expansions from working that nobody chose. Every change is announced with the [`Wake`]
/// of [`start`].
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Health {
    /// A worker stopped. Both live for the entire process: one that stops cannot be revived by toggling
    /// pause, and must not disable the independent launcher.
    pub failed: bool,
    /// Stepped aside for Khipu Dev.
    pub yielded: bool,
}

pub fn health() -> Health {
    Health { failed: FAILED.load(Ordering::Acquire), yielded: HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).1 }
}

fn start_worker(name: &str, wake: &Wake, run: impl FnOnce() + Send + 'static) {
    let worker = wake.clone();
    if std::thread::Builder::new().name(name.into()).spawn(move || {
        run();
        FAILED.store(true, Ordering::Release);
        worker.wake();
    }).is_err() {
        FAILED.store(true, Ordering::Release);
        wake.wake();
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
/// Starts the watch: one thread parked in `GetMessageW` for the keyboard, one parked on its
/// channel for the fields. Both cost nothing while nobody types.
pub fn start(wake: Wake) -> Receiver<Questions> {
    let _ = LISTENER.set(wake.clone());
    let (requests, inbox) = channel();
    let (send, receive) = sync_channel(64);
    if !keyboard::connect(send) {
        return inbox;
    }
    start_worker("typing-hook", &wake, keyboard::run);
    let prompts = Prompts { wake: wake.clone(), send: requests };
    start_worker("typing-watch", &wake, move || watch(receive, prompts));
    inbox
}


/// The computer woke up, or the session was unlocked. See [`crate::hook`].
pub fn renew_hook() {
    keyboard::renew_hook();
}

/// Triggers recognized in the text alone. Fires when the text before the caret ends with one and
/// did not a moment ago.
#[derive(Default)]
struct Composed {
    before: Option<Before>,
}

impl Composed {
    fn look(&mut self, uia: &IUIAutomation, library: &Library) -> Option<(usize, String)> {
        let target = Target::capture()?;
        let now = field::glance(uia, target, library.composed.longest() + 1).1?;
        let was = self.before.replace(now);
        let now = self.before.as_ref()?;
        let earlier = was.as_ref().and_then(|was| was.text_in(uia, now))?;
        let hit = ending(now.text(), &library.composed)?;
        ending(earlier, &library.composed).is_none().then_some(hit)
    }
}

/// The trigger `text` ends with.
fn ending(text: &str, triggers: &Triggers) -> Option<(usize, String)> {
    let mut run = Run::default();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(hit) = run.push(c, triggers) && chars.peek().is_none() {
            let mut typed = hit.original;
            typed.extend((hit.separator_bytes > 0).then_some(c));
            return Some((hit.rule, typed));
        }
    }
    None
}

fn watch(events: Receiver<Event>, prompts: Prompts) {
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        return;
    }
    let Some(uia) = field::automation() else { return };
    let mut earlier: Option<Before> = None;
    let mut composed = Composed::default();
    let mut last = Last::default();
    while let Ok(first) = events.recv() {
        let mut look = false;
        let mut wrote = false;
        let mut typed = None;
        // Several notices ask for one look. A trigger goes first, and the rest are about it.
        let mut next = Some(first);
        while let Some(event) = next {
            match event {
                Event::Focus => {
                    keyboard::focus_heard();
                    earlier = None;
                    composed.before = None;
                    look = true;
                }
                Event::Started => look = true,
                Event::Wrote => wrote = true,
                Event::Trigger(trigger) => typed = Some(trigger),
            }
            if typed.is_some() {
                break;
            }
            next = events.try_recv().ok();
        }
        if let Some(typed) = typed {
            expand(&uia, &prompts, typed, earlier.as_ref(), &mut last);
            earlier = None;
            composed.before = None;
            continue;
        }
        let Some(revision) = REVISION.active() else { continue };
        let Some(library) = LIBRARY.lock().unwrap_or_else(|p| p.into_inner()).clone() else { continue };
        if look {
            // The program first: it takes no time, and in an excluded one nothing else is asked.
            let Some(target) = Target::capture() else { continue };
            let excluded = !allowed_in(target, &library);
            keyboard::mute(excluded);
            if excluded {
                continue;
            }
            let (known, before) = field::glance(&uia, target, library.triggers.longest() + 2);
            keyboard::mute(!known);
            if before.is_some() {
                earlier = before;
            }
        }
        if wrote {
            std::thread::sleep(SETTLE);
            if let Some((rule, text)) = composed.look(&uia, &library) {
                Stats::bump(&STATS.matched);
                expand_composed(&uia, &prompts, &library, revision, rule, &text);
                composed.before = None;
            }
        }
    }
}

/// The end of the last expansion, and the key that asked for it.
#[derive(Default)]
struct Last {
    end: String,
    typed: String,
    stroke: usize,
}

fn allowed_in(target: Target, library: &Library) -> bool {
    allowed(target.pid(), target.edit_pid(), &library.excluded, exe_name)
}

/// Replaces a trigger the keyboard recognized.
fn expand(uia: &IUIAutomation, prompts: &Prompts, typed: Typed, earlier: Option<&Before>, last: &mut Last) {
    let Typed { library, revision, rule, text, mut lead, undone, separator, stroke, hold } = typed;
    let mut previous = String::new();
    // Two triggers in a row: what came before this one is what the other wrote, and a slow editor
    // may still be showing the other.
    if lead.is_empty() && stroke == last.stroke + text.chars().count() {
        (lead, previous) = (std::mem::take(&mut last.end), std::mem::take(&mut last.typed));
    }
    let started = Instant::now();
    let valid = || still_active(revision) && hold.active();
    let clue = Clue { typed: &text, lead: &lead, previous: &previous, undone: &undone, stroke, earlier };
    let place = field::find(uia, clue, &|target| allowed_in(target, &library), &valid);
    STATS.found(started.elapsed());
    let Some(place) = place else { return Stats::bump(&STATS.refused) };
    let Some(crate::yaml::model::MatchEntry::Simple(entry)) = library.file.entries.get(rule) else { return };
    if let Some(value) = entry.literal_text() {
        let value = with_separator(&value, separator);
        let mut written = place.write(uia, &value, &valid, &|| hold.end());
        for _ in 0..2 {
            // The later keys are still waiting, so the trigger is the last thing in the field.
            if written != Written::Moved || !valid() { break; }
            let Some(place) = place.rebuilt(uia, &valid) else { break };
            written = place.write(uia, &value, &valid, &|| hold.end());
        }
        if matches!(written, Written::Selected | Written::Erased) {
            let from = value.char_indices().rev().nth(7).map_or(0, |(at, _)| at);
            *last = Last { end: value[from..].to_owned(), typed: lead + &text, stroke };
        }
        return STATS.wrote(written);
    }
    ask(uia, prompts, entry, revision, place, separator, hold);
}

/// Replaces a trigger only the document shows. No key is held: the next ones are most often part
/// of the same composition, and the text is always there to be checked.
fn expand_composed(uia: &IUIAutomation, prompts: &Prompts, library: &Library, revision: usize, rule: usize, text: &str) {
    let valid = || still_active(revision);
    let clue = Clue { typed: text, ..Clue::default() };
    let Some(place) = field::find(uia, clue, &|target| allowed_in(target, library), &valid) else { return Stats::bump(&STATS.refused) };
    let Some(crate::yaml::model::MatchEntry::Simple(entry)) = library.file.entries.get(rule) else { return };
    let separator = text.chars().last().filter(|c| c.is_whitespace() && !entry.trigger.ends_with(*c));
    match entry.literal_text() {
        Some(value) => STATS.wrote(place.write(uia, &with_separator(&value, separator), &valid, &|| ())),
        None => ask(uia, prompts, entry, revision, place, separator, Hold::begin(0)),
    }
}

/// How long a page may take to have its field back after the questions, each of the three times.
const BACK: Duration = Duration::from_millis(1000);

fn ask(uia: &IUIAutomation, prompts: &Prompts, entry: &crate::yaml::model::SimpleMatch, revision: usize, place: field::Place, separator: Option<char>, hold: Hold) {
    let Some((value, place)) = prompts.resolve(entry, revision, place, uia, hold) else { return };
    STATS.wrote(put_answer(uia, &with_separator(&value, separator), place, revision));
}

/// Finds the trigger again where it was, and only then puts the answer there.
fn put_answer(uia: &IUIAutomation, value: &str, mut place: field::Place, revision: usize) -> Written {
    'once_more: for left in (0..3).rev() {
        // As with any other expansion, what is typed meanwhile goes after it.
        let hold = Hold::begin(0);
        let valid = || still_active(revision) && hold.active();
        // A page still loading can be too busy to say where the keyboard is, or to select the trigger.
        let until = Instant::now() + BACK;
        place = loop {
            match place.again(uia, &valid) {
                Ok(found) => break found,
                Err(same) if still_active(revision) && !same.target.left() => {
                    place = same;
                    // The keys held so far go through; if there were any, the trigger is not the last thing.
                    if (Instant::now() >= until || !hold.active()) && left > 0 { continue 'once_more; }
                    if Instant::now() >= until { return Written::Moved; }
                }
                Err(_) => return Written::Moved,
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let written = place.write(uia, value, &valid, &|| hold.end());
        // Nothing was touched: once more.
        if written != Written::Moved || left == 0 {
            return written;
        }
    }
    Written::Moved
}

/// The space that confirmed the trigger stays after the text.
fn with_separator(value: &str, separator: Option<char>) -> String {
    let mut value = crate::native_insert::expansion_lines(value);
    if !value.is_empty() {
        value.extend(separator);
    }
    value
}

/// A host exclusion applies to its embedded editor and vice versa.
fn allowed(host: u32, editor: u32, excluded: &[String], mut name: impl FnMut(u32) -> Option<String>) -> bool {
    let mut included = |pid| name(pid).is_some_and(|exe| !excluded.contains(&exe.to_lowercase()));
    excluded.is_empty() || (included(host) && (editor == host || included(editor)))
}

/// The field with the keyboard is one of a page, with several lines.
pub fn in_paragraphs() -> bool {
    field::automation().and_then(|uia| unsafe { uia.GetFocusedElement() }.ok()).is_some_and(|element| {
        unsafe { element.CurrentAriaProperties() }.is_ok_and(|says| says.to_string().contains("multiline=true"))
    })
}

/// The caret shows below the text `end` finishes with, though nothing is written between them.
pub fn caret_below(end: &str) -> bool {
    field::automation().and_then(|uia| unsafe { uia.GetFocusedElement() }.ok()).is_some_and(|element| field::caret_below(&element, end))
}

pub fn exe_name(pid: u32) -> Option<String> {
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
    // A program still opening takes up to half a second to not answer, and then the window is
    // enough. One that hangs does not hold the interface longer than this.
    acknowledged.recv_timeout(Duration::from_millis(700)).ok()?;
    Some(reply)
}

fn guarded_pick(
    target: Target,
    revision: usize,
    ready: Sender<()>,
    pick: Receiver<(String, isize)>,
) -> Option<()> {
    let uia = field::automation()?;
    if !still_active(revision) || Target::capture() != Some(target) {
        return None;
    }
    // A program that does not say which of its fields has the keyboard still has one window.
    // A busy one can name two in a row that are not the same: ask until it settles.
    let original = (0..5).find_map(|_| {
        let first = match Focused::now(&uia, target) {
            Focused::Secret => return Some(None),
            other => other.element(),
        };
        let settled = match (&first, Focused::now(&uia, target)) {
            (Some(first), Focused::Element(now, _)) => field::same(&uia, first, &now),
            (first, Focused::Unknown) => first.is_none(),
            _ => false,
        };
        if !settled { std::thread::sleep(Duration::from_millis(20)); }
        settled.then_some(Some(first))
    })??;
    let looks = original.as_ref().and_then(field::Looks::of);
    let valid = || (0..3).any(|_| {
        still_active(revision) && Target::capture() == Some(target) && match (&original, Focused::now(&uia, target)) {
            (_, Focused::Secret) => false,
            (Some(original), Focused::Element(now, _)) => field::same(&uia, original, &now)
                || field::gone(original) && looks.is_some() && field::Looks::of(&now) == looks,
            (None, _) => true,
            // Too busy to answer: ask again.
            (Some(_), Focused::Unknown) => {
                std::thread::sleep(Duration::from_millis(10));
                false
            }
        }
    });
    if original.is_some() && !valid() {
        return None;
    }
    ready.send(()).ok()?;
    let (value, launcher) = pick.recv().ok()?;
    if !still_active(revision) || !target.wait_for_return(launcher) {
        return None;
    }
    // The window can have the keyboard again before the page inside says so. Checked once more
    // immediately before Ctrl+V.
    let until = Instant::now() + BACK;
    while !valid() {
        if Instant::now() >= until || !still_active(revision) || target.left() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    target.insert_now(&crate::native_insert::expansion_lines(&value), &valid);
    Some(())
}

#[cfg(test)]
mod bench;
#[cfg(test)]
mod desktop_test;

#[cfg(test)]
mod tests {
    use super::*;

    /// What the keyboard makes of `text`: the trigger that its last key completes.
    fn typed(run: &mut Run, triggers: &Triggers, text: &str) -> Option<(usize, String)> {
        let mut last = None;
        for c in text.chars() {
            last = run.push(c, triggers).map(|hit| (hit.rule, hit.original));
        }
        last
    }

    #[test]
    fn a_trigger_in_the_text_counts_only_at_its_end() {
        let index = Triggers::new([(0, "नम"), (1, "🌙")]);
        assert_eq!(ending("x नम", &index), Some((0, "नम".into())));
        assert_eq!(ending("🌙", &index), Some((1, "🌙".into())));
        assert_eq!(ending("नम ", &index), None);
        assert_eq!(ending("", &index), None);
    }

    #[test]
    fn only_triggers_no_latin_keyboard_writes_are_looked_for_in_the_text() {
        for (name, keys) in [(";date", true), (";café", true), ("ñ€—", true), ("नम", false), (";🌙", false), ("日", false)] {
            assert_eq!(written_by_keys(name), keys, "{name}");
        }
    }

    #[test]
    fn the_space_that_confirmed_a_trigger_stays_after_the_text() {
        assert_eq!(with_separator("Hola\r\n", Some(' ')), "Hola ");
        assert_eq!(with_separator("Hola", None), "Hola");
        assert_eq!(with_separator("", Some(' ')), "");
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
                let result = typed(&mut Run::default(), &index.triggers, trigger);
                assert_eq!(result.is_some_and(|(rule, _)| rule == 0), fires);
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
        assert_eq!(typed(&mut run, &lib.triggers, ";test"), None);
        assert_eq!(typed(&mut run, &lib.triggers, "format"), Some((0, ";testformat".into())));
        assert_eq!(typed(&mut run, &lib.triggers, ";test "), Some((3, ";test".into())));
        for name in [";off", ";external"] {
            assert_eq!(typed(&mut run, &lib.triggers, name), None);
        }
    }

    #[test]
    fn only_a_confirmation_space_survives_replacement() {
        let mut run = Run::default();
        for (names, separator) in [([":a", ":abc"], 1), ([":a ", ":abc"], 0)] {
            let triggers = Triggers::new(names.into_iter().enumerate());
            let hit = ":a ".chars().filter_map(|c| run.push(c, &triggers)).last().expect("fires");
            assert_eq!((hit.rule, hit.separator_bytes), (0, separator));
        }
    }

    /// The keyboard was left deaf for good when the interface had gone, and the worker with it when
    /// the interface never answered.
    #[test]
    fn nobody_to_ask_leaves_the_keyboard_listening() {
        let (send, receive) = channel();
        drop(receive);
        let prompts = Prompts { wake: Wake::default(), send };
        assert!(prompts.ask(Target::nowhere(), Default::default(), String::new(), 0, Hold::begin(0)).is_none());
        assert!(!keyboard::muted());
    }

    #[test]
    fn a_wait_ends_when_nobody_asks_and_lasts_while_somebody_answers() {
        let short = Duration::from_millis(20);
        let (reply, receive) = channel();
        let taken = Mutex::new(Taken::NotYet);
        assert!(answer(&receive, &taken, &|| true, short).is_none(), "the questions never came up");
        assert!(!settle(&taken, Taken::Asked), "so they do not come up later");

        let taken = Mutex::new(Taken::NotYet);
        assert!(settle(&taken, Taken::Asked));
        std::thread::scope(|scope| {
            let slow = reply.clone();
            scope.spawn(move || {
                std::thread::sleep(short * 5);
                let _ = slow.send(("Ana".into(), 7));
            });
            assert_eq!(answer(&receive, &taken, &|| true, short), Some(("Ana".into(), 7)));
        });
        assert!(answer(&receive, &taken, &|| false, short).is_none(), "paused meanwhile");
        drop(reply);
        assert!(answer(&receive, &taken, &|| true, short).is_none(), "closed without answering");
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
    fn a_cancelled_paste_never_opens_the_clipboard() {
        use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
        let target = Target::nowhere();
        let before = unsafe { GetClipboardSequenceNumber() };
        let order = crate::paste::Order {
            text: "demo", target, room: Room::Erase(0), chord: Chord::CtrlV, valid: &|| false, done: &|| panic!("nothing was pasted"), landed: &|| None, typing_on: false,
        };
        assert_eq!(crate::paste::paste(order), crate::paste::Pasted::Refused);
        assert_eq!(before, unsafe { GetClipboardSequenceNumber() });
    }
}
