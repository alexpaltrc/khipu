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

use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::core::{Ref, Result, implement};

use crate::wake::Wake;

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
    dropped: RefCell<Option<String>>,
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
    pub fn take(&self) -> Option<String> {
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
    fn land(&self, text: Option<String>) -> bool {
        let text = text.filter(|t| self.would_take() && !t.trim().is_empty());
        let taken = text.is_some();
        if let Some(text) = text {
            self.0.dropped.replace(Some(text.replace("\r\n", "\n")));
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

fn read_text(data: &IDataObject) -> Option<String> {
    // SAFETY: the medium is an HGLOBAL holding NUL-terminated UTF-16 (CF_UNICODETEXT), read
    // between lock and unlock, and released once read.
    unsafe {
        let mut medium = data.GetData(&text_format()).ok()?;
        let global = medium.u.hGlobal;
        let ptr = GlobalLock(global) as *const u16;
        let text = (!ptr.is_null()).then(|| {
            let len = (0..).take_while(|&i| *ptr.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
        });
        let _ = GlobalUnlock(global);
        ReleaseStgMedium(&mut medium);
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drop_is_taken_only_while_the_list_is_in_front() {
        let landing = Landing::new(Wake::default());
        assert!(!landing.hover(true), "nobody has said the list is there");
        assert!(!landing.land(Some("text".into())));

        landing.list_ready(true);
        assert!(!landing.hover(false), "files, or nothing at all");
        assert!(landing.hover(true) && landing.over());
        assert!(!landing.land(Some(" \n".into())), "blank text makes nothing");
        assert!(landing.hover(true));
        assert!(landing.land(Some("one\r\ntwo".into())) && !landing.over());
        assert_eq!(landing.take().as_deref(), Some("one\ntwo"));
        assert_eq!(landing.take(), None);

        // Another screen came up while it was being held.
        assert!(landing.hover(true));
        landing.list_ready(false);
        assert!(!landing.land(Some("text".into())));
        assert_eq!(landing.take(), None);
    }
}
