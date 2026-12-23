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
//! winit's own drop target on the window takes files only, and Khipu has no use for files, so it
//! is swapped for this one, which takes text. winit has already initialised OLE on the thread for
//! its own (`OleInitialize`, which `RegisterDragDrop` needs), and every call below arrives on that
//! same thread, between frames.
//!
//! Invariant: nothing here touches `AppState`. A drop is held until the next frame, and the list
//! takes it there ([`crate::ui::list_view::show`]); a drop is offered only while the list is the
//! screen in front, so the pointer says so before the button comes up.
//!
//! Not here: what becomes of the text ([`crate::ui::studio::create_from_paste`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::core::{Ref, Result, implement};

/// What was dropped, waiting for the list's next frame.
static DROPPED: Mutex<Option<String>> = Mutex::new(None);
/// Text that would be taken is being held over the window.
static OVER: AtomicBool = AtomicBool::new(false);
/// The frame count after the last frame the list was in front with nothing over it. A drop is
/// offered only if that frame is the one on screen.
static LIST_FRAME: AtomicU64 = AtomicU64::new(u64::MAX);

/// Puts Khipu's drop target on the main window in place of winit's.
pub fn install(hwnd: HWND, ctx: &egui::Context) {
    let target: IDropTarget = Target { ctx: ctx.clone() }.into();
    // SAFETY: `hwnd` is the live main window, on the thread that created it and that winit
    // initialised OLE on; `RegisterDragDrop` keeps its own reference to the target.
    unsafe {
        let _ = RevokeDragDrop(hwnd);
        let _ = RegisterDragDrop(hwnd, &target);
    }
}

/// Called by the list on each frame it is in front and free to take a drop.
pub fn list_ready(ctx: &egui::Context) {
    // The count goes up as a frame ends, so between frames, where OLE calls in, the frame just
    // drawn reads as this one plus one.
    LIST_FRAME.store(ctx.cumulative_frame_nr() + 1, Ordering::Relaxed);
}

/// Whether text that would be taken is being held over the window.
pub fn over() -> bool {
    OVER.load(Ordering::Relaxed)
}

/// What was dropped since the last frame, if anything.
pub fn take() -> Option<String> {
    DROPPED.lock().ok()?.take()
}

/// The list is the screen on show, free to take a drop.
fn ready(ctx: &egui::Context) -> bool {
    LIST_FRAME.load(Ordering::Relaxed) == ctx.cumulative_frame_nr()
}

/// Text is held over the window (`offered`) or not; answers whether it would be taken.
fn hover(ctx: &egui::Context, offered: bool) -> bool {
    let taken = offered && ready(ctx);
    if OVER.swap(taken, Ordering::Relaxed) != taken {
        ctx.request_repaint();
    }
    taken
}

/// The held text is let go; answers whether it was taken.
fn land(ctx: &egui::Context, text: Option<String>) -> bool {
    let text = text.filter(|t| OVER.load(Ordering::Relaxed) && ready(ctx) && !t.trim().is_empty());
    let taken = text.is_some();
    if let (Some(text), Ok(mut slot)) = (text, DROPPED.lock()) {
        *slot = Some(text.replace("\r\n", "\n"));
    }
    OVER.store(false, Ordering::Relaxed);
    ctx.request_repaint();
    taken
}

/// The preview build's stand-in for a drag from another program, which it cannot make:
/// `Some("")` holds text over the window, `Some(text)` lets it go, `None` carries it away.
pub fn studio(ctx: &egui::Context, held: Option<&str>) {
    match held {
        Some("") => {
            hover(ctx, true);
        }
        Some(text) => {
            land(ctx, Some(text.to_owned()));
        }
        None => {
            hover(ctx, false);
        }
    }
}

fn set_effect(effect: *mut DROPEFFECT, taken: bool) {
    if !effect.is_null() {
        // SAFETY: OLE hands a valid pointer for the effect, or null, which is checked.
        unsafe { *effect = if taken { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
    }
}

#[implement(IDropTarget)]
struct Target {
    ctx: egui::Context,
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

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        set_effect(effect, hover(&self.ctx, data.as_ref().is_some_and(has_text)));
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        set_effect(effect, hover(&self.ctx, OVER.load(Ordering::Relaxed)));
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        hover(&self.ctx, false);
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // Read only when it would be taken: the text may be large, and is not needed otherwise.
        let text = (OVER.load(Ordering::Relaxed) && ready(&self.ctx)).then(|| data.as_ref().and_then(read_text)).flatten();
        set_effect(effect, land(&self.ctx, text));
        Ok(())
    }
}
