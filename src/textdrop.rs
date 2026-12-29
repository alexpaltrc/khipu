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

//! Text dropped on the window from another program — a selection carried out of Brave, a line out
//! of Word — becomes a new expansion, as Ctrl+V on the list does.
//!
//! GPUI puts a drop target of its own on every window, and it takes files only, for which Khipu has
//! no use: this one takes its place on the main window. GPUI has initialised OLE on the thread for
//! its own, and takes whichever is there away with the window. Every call arrives on that thread.
//!
//! Invariant: nothing here touches `AppState`. What is held over the window and what is dropped wait
//! in a [`Landing`] until `crate::shell` collects them, and a drop is offered only while the list is the screen
//! in front, so the pointer says so before the button comes up.
//!
//! Not here: what becomes of the text ([`crate::app::AppState::start_from_text`]).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use khipu_kit::LONGEST_TEXT;
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::core::{Ref, Result, implement};

use crate::wake::Wake;

/// What was let go on the window.
#[derive(PartialEq, Debug)]
pub enum Dropped {
    Text(String),
    /// More than [`LONGEST_TEXT`], and left where it was.
    TooLong,
}

/// Where text comes down. Clones are the same place, and it outlives the windows it is put on.
#[derive(Clone)]
pub struct Landing(Rc<State>);

struct State {
    wake: Wake,
    /// The list is in front with nothing over it. A drop is offered only then.
    ready: Cell<bool>,
    /// Text that would be taken is being held over the window.
    over: Cell<bool>,
    /// What was dropped, until it is collected.
    dropped: RefCell<Option<Dropped>>,
}

impl Landing {
    pub fn new(wake: Wake) -> Self {
        Self(Rc::new(State { wake, ready: Cell::default(), over: Cell::default(), dropped: RefCell::default() }))
    }

    /// Puts Khipu's drop target on the main window in place of GPUI's.
    pub fn install(&self, hwnd: HWND) {
        let target: IDropTarget = Target { landing: self.clone() }.into();
        // SAFETY: `hwnd` is the live main window, on the thread that created it and that GPUI
        // initialised OLE on; `RegisterDragDrop` keeps its own reference to the target.
        unsafe {
            let _ = RevokeDragDrop(hwnd);
            let _ = RegisterDragDrop(hwnd, &target);
        }
    }

    /// Whether the list can take a drop.
    pub fn list_ready(&self, ready: bool) {
        self.0.ready.set(ready);
    }

    /// Whether text that would be taken is being held over the window.
    pub fn over(&self) -> bool {
        self.0.over.get()
    }

    /// What was dropped since the last time this was asked, if anything.
    pub fn take(&self) -> Option<Dropped> {
        self.0.dropped.take()
    }

    /// Text is held over the window (`offered`) or not; answers whether it would be taken.
    fn hover(&self, offered: bool) -> bool {
        let taken = offered && self.0.ready.get();
        if self.0.over.replace(taken) != taken {
            self.0.wake.wake();
        }
        taken
    }

    /// The held text is let go; answers whether it was taken.
    fn land(&self, held: Option<Dropped>) -> bool {
        let held = held.filter(|_| self.would_take()).and_then(|held| match held {
            Dropped::Text(text) if text.trim().is_empty() => None,
            Dropped::Text(text) => Some(Dropped::Text(text.replace("\r\n", "\n"))),
            Dropped::TooLong => Some(Dropped::TooLong),
        });
        let taken = matches!(held, Some(Dropped::Text(_)));
        if held.is_some() {
            self.0.dropped.replace(held);
        }
        self.0.over.set(false);
        self.0.wake.wake();
        taken
    }

    /// Text let go now would be taken.
    fn would_take(&self) -> bool {
        self.over() && self.0.ready.get()
    }
}

#[implement(IDropTarget)]
struct Target {
    landing: Landing,
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        set_effect(effect, self.landing.hover(data.as_ref().is_some_and(has_text)));
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        set_effect(effect, self.landing.hover(self.landing.over()));
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.landing.hover(false);
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // Read only when it would be taken: the text may be large, and is not needed otherwise.
        let text = self.landing.would_take().then(|| data.as_ref().and_then(read_text)).flatten();
        set_effect(effect, self.landing.land(text));
        Ok(())
    }
}

fn set_effect(effect: *mut DROPEFFECT, taken: bool) {
    if !effect.is_null() {
        // SAFETY: OLE hands a valid pointer for the effect, or null, which is checked.
        unsafe { *effect = if taken { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
    }
}

fn text_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_UNICODETEXT.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn has_text(data: &IDataObject) -> bool {
    // SAFETY: a plain query on a live data object.
    unsafe { data.QueryGetData(&text_format()) }.is_ok()
}

/// The text of a block of memory that has room for `units`, which may end before that, at a NUL. One
/// that is too long is not copied.
fn text_of(units: &[u16]) -> Dropped {
    // In UTF-8 it takes as many bytes as it has units, or more.
    let most = &units[..units.len().min(LONGEST_TEXT + 1)];
    match most.iter().position(|&unit| unit == 0).unwrap_or(most.len()) {
        len if len > LONGEST_TEXT => Dropped::TooLong,
        len => Dropped::Text(String::from_utf16_lossy(&most[..len])),
    }
}

fn read_text(data: &IDataObject) -> Option<Dropped> {
    // SAFETY: the medium is an HGLOBAL holding UTF-16 (CF_UNICODETEXT), read between lock and
    // unlock and never past its size, and released once read.
    unsafe {
        let mut medium = data.GetData(&text_format()).ok()?;
        let global = medium.u.hGlobal;
        let ptr = GlobalLock(global) as *const u16;
        let text = (!ptr.is_null()).then(|| text_of(std::slice::from_raw_parts(ptr, GlobalSize(global) / 2)));
        let _ = GlobalUnlock(global);
        ReleaseStgMedium(&mut medium);
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Option<Dropped> {
        Some(Dropped::Text(text.into()))
    }

    #[test]
    fn a_text_is_read_up_to_its_end_or_that_of_its_memory() {
        let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(text_of(&units("one\0two")), Dropped::Text("one".into()));
        assert_eq!(text_of(&units("one")), Dropped::Text("one".into()), "no NUL");
        assert_eq!(text_of(&[]), Dropped::Text(String::new()));

        let mut long = vec![u16::from(b'a'); LONGEST_TEXT];
        assert_eq!(text_of(&long), Dropped::Text("a".repeat(LONGEST_TEXT)));
        long.push(u16::from(b'a'));
        assert_eq!(text_of(&long), Dropped::TooLong);
    }

    #[test]
    fn one_too_long_is_not_taken_and_it_is_said() {
        let landing = Landing::new(Wake::default());
        landing.list_ready(true);
        assert!(landing.hover(true));
        assert!(!landing.land(Some(Dropped::TooLong)), "the other program keeps it");
        assert_eq!(landing.take(), Some(Dropped::TooLong));
    }

    #[test]
    fn a_drop_is_taken_only_while_the_list_is_in_front() {
        let landing = Landing::new(Wake::default());
        assert!(!landing.hover(true), "nobody has said the list is there");
        assert!(!landing.land(text("text")));

        landing.list_ready(true);
        assert!(!landing.hover(false), "files, or nothing at all");
        assert!(landing.hover(true) && landing.over());
        assert!(!landing.land(text(" \n")), "blank text makes nothing");
        assert!(landing.hover(true));
        assert!(landing.land(text("one\r\ntwo")) && !landing.over());
        assert_eq!(landing.take(), text("one\ntwo"));
        assert_eq!(landing.take(), None);

        // Another screen came up while it was being held.
        assert!(landing.hover(true));
        landing.list_ready(false);
        assert!(!landing.land(text("text")));
        assert_eq!(landing.take(), None);
    }
}
