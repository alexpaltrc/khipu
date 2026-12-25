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

//! The island at the foot of the list: the «+», which becomes the message being said, the actions on
//! what is ticked and the folders to drop an expansion on, and turns back into itself.
//!
//! One of them at a time, the most pressing first: the folders while something is held
//! (`AppState::dragging`), the name of a new one, what is ticked (`AppState::picking`), the message
//! (`AppState::note`), the «+». While the place is taken a message is said right above it, and stays
//! there until it ends. Away from the list there is only the message.
//!
//! [`slot`] is one place, with a [`pill`] and what it holds: a [`message`], the [`selection`], the
//! [`folders`] or the name of a new one ([`naming`]). [`mark`] is the drawing in it and [`plus`] the
//! button.
//!
//! It fills what it is over and is nowhere but where it draws: the pointer goes through the rest.
//! What only shows does not take the wheel from the list.
//!
//! **Not here:** how long a message stays, which the model says and the shell counts, and the cards
//! that are held ([`crate::screens::library`]).

mod folders;
mod mark;
mod message;
mod naming;
mod pill;
mod plus;
mod selection;
mod slot;
#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, FocusHandle, Pixels, Role as Spoken, Size, Subscription, Task, Window, accesskit::Live, canvas, div, prelude::*, px, relative};
use khipu_kit::metrics::page_margin;
use khipu_kit::motion::{MORPH, SETTLE, Spring};

use crate::app::{AppState, BannerKind, View};
use crate::screens::{Khipu, editor};
use folders::{Folders, Target};
use message::{Message, Offer, Saying};
use naming::Naming;
use pill::{FOOT, PILL, PLUS};
use plus::Plus;
use selection::Selection;
use slot::{Content, Role, Slot};

/// From one pill to the one above it, and to the «+» beside it.
const APART: f32 = 8.0;
/// What is held is already on its way to the folders this near to them.
const NEAR: f32 = 16.0;
/// How far under its usual place it stands in a dialog.
const IN_DIALOG: f32 = 20.0;
/// How long it says that something was taken back.
const UNDONE: Duration = Duration::from_millis(1500);
/// The keys of what the island says by itself, which no message has.
const OWN: u64 = 1 << 63;

pub struct Island {
    khipu: Khipu,
    /// Inside Ajustes: only the message, and the one that is said there.
    settings: bool,
    area: Rc<Cell<Size<Pixels>>>,
    foot: Slot,
    above: Slot,
    plus: Plus,
    /// How much of the «+» is out of the pill that took its place.
    bud: Spring,
    /// Where it was drawn last, and how far it still is from its place, which is another at once when
    /// the pill it is beside goes up and there is a new one.
    bud_at: f32,
    is_left: bool,
    slip: Spring,
    /// What was taken back a moment ago, until it has been said.
    undone: Option<(Saying, Task<()>)>,
    naming: Option<Naming>,
    /// Of the button of the message.
    offer: FocusHandle,
    over: bool,
    _watching: [Subscription; 3],
}

impl Island {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(khipu, false, window, cx)
    }

    /// For a dialog that says its own message, over its foot.
    pub fn in_settings(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(khipu, true, window, cx)
    }

    fn build(khipu: &Khipu, settings: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let offer = cx.focus_handle();
        let watching = [
            cx.observe_in(&khipu.model, window, |this, _, window, cx| this.follow(window, cx)),
            cx.on_focus(&offer, window, |_, window, cx| cx.defer_in(window, Self::hold)),
            cx.on_blur(&offer, window, |_, window, cx| cx.defer_in(window, Self::hold)),
        ];
        let mut island = Self {
            khipu: khipu.clone(),
            settings,
            area: Rc::default(),
            foot: Slot::new(0),
            above: Slot::new(1),
            plus: Plus::new(cx),
            bud: Spring::phase(0.0),
            bud_at: 0.0,
            is_left: false,
            slip: Spring::length(0.0),
            undone: None,
            naming: None,
            offer,
            over: false,
            _watching: watching,
        };
        island.follow(window, cx);
        island
    }

    /// What is to be said here.
    fn saying(&self, model: &AppState) -> Option<Saying> {
        let note = model.note(self.settings).filter(|_| self.settings || !model.note_in_bar());
        let said = note.map(|note| {
            let wrong = note.kind == BannerKind::Error;
            let offer = if note.undo { Some(Offer::Undo) } else { wrong.then_some(Offer::Close) };
            Saying { key: note.key, words: note.message.to_owned().into(), wrong, offer }
        });
        said.or_else(|| self.undone.as_ref().map(|(said, _)| said.clone()))
    }

    /// Gives each place to whatever is the most pressing now.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let khipu = self.khipu.clone();
        let model = khipu.model.read(cx);
        if model.note(self.settings).is_some() {
            self.undone = None;
        }
        let said = self.saying(model);
        let list = !self.settings && matches!(model.view, View::List);
        let held = model.dragging.clone().filter(|_| list);
        if held.is_some() || !list {
            self.naming = None;
        }
        let taken = match () {
            () if held.is_some() => Some(Role::Drop),
            () if self.naming.is_some() => Some(Role::Name),
            () if list && model.picking => Some(Role::Pick),
            () => None,
        };

        if !list && !matches!(self.foot.role, Role::Say(_) | Role::Nothing) {
            self.foot.vanish();
        }
        if !list {
            self.bud.jump(0.0);
        }
        let over_it = said.as_ref().is_some_and(|said| taken.is_some() || self.above.role == Role::Say(said.key));
        // The message that was here makes room by going up, as it is.
        if let Some(said) = said.as_ref().filter(|_| over_it)
            && self.foot.role == Role::Say(said.key)
            && !self.above.pill.is_seen()
        {
            std::mem::swap(&mut self.foot, &mut self.above);
            self.is_left = true;
        }
        let free = if list { Role::Plus } else { Role::Nothing };
        let (below, above) = match &said {
            Some(said) if over_it => (free, Some(said)),
            Some(said) => (Role::Say(said.key), None),
            None => (free, None),
        };
        let say = |slot: &Slot, said: &Saying| -> Option<Box<dyn Content>> {
            let instead = matches!(slot.role, Role::Say(_)) && slot.pill.is_seen();
            Some(Box::new(Message::new(&khipu, self.settings, said.clone(), &self.offer, !slot.pill.is_seen(), instead, cx)))
        };
        let below = taken.unwrap_or(below);
        if self.foot.role != below {
            let holds: Option<Box<dyn Content>> = match (below, &said) {
                (Role::Say(_), Some(said)) => say(&self.foot, said),
                (Role::Pick, _) => Some(Box::new(Selection::new(&khipu))),
                (Role::Drop, _) => Some(Box::new(Folders::new(model, held.as_deref().unwrap_or_default()))),
                (Role::Name, _) => self.naming.as_ref().map(|naming| -> Box<dyn Content> { Box::new(naming.content(naming::hint(model))) }),
                _ => None,
            };
            self.foot.turn_into(below, holds, cx);
        }
        let there = above.map_or(Role::Nothing, |said| Role::Say(said.key));
        if self.above.role != there {
            let holds = above.and_then(|said| say(&self.above, said));
            self.above.turn_into(there, holds, cx);
        }

        if said.is_none() {
            self.over = false;
        }
        // The keyboard does not go with a button that is gone.
        if said.as_ref().is_none_or(|said| said.offer.is_none()) && self.offer.is_focused(window) {
            if list { window.focus(&self.plus.focus, cx) } else { window.blur(cx) }
        }
        // What is said now is held from its first moment if the last one was.
        self.hold_time(window, cx);
    }

    /// What is held was let go on one of the folders. The library, which hears it next, takes back what
    /// has not been filed.
    fn let_go_on(&mut self, target: &Target, window: &mut Window, cx: &mut Context<Self>) {
        let Some(held) = self.khipu.model.read(cx).dragging.clone() else {
            return;
        };
        match target {
            Target::Folder(folder) => self.khipu.change(cx, |model| model.drop_in(folder.clone())),
            Target::More => self.khipu.change(cx, |model| model.start_moving(held)),
            Target::New => self.naming = Some(Naming::new(held, window, cx)),
        }
    }

    fn is_held(&self, window: &Window) -> bool {
        self.over || self.offer.is_focused(window) && window.is_window_active()
    }

    fn hold_time(&self, window: &Window, cx: &mut App) {
        let held = self.is_held(window);
        self.khipu.model.update(cx, |model, _| model.hold_note(self.settings, held));
    }

    /// Takes back what the message tells, and says so for a moment while the tick turns back.
    fn take_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.khipu.model.read(cx);
        let (Some(said), undone) = (self.saying(model), model.t().undone) else {
            return;
        };
        self.khipu.change(cx, |model| model.undo(true));
        // It could not be: the model says why.
        if self.khipu.model.read(cx).note(self.settings).is_some() {
            return;
        }
        let over = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(UNDONE).await;
            // The window may be gone.
            let _ = this.update_in(cx, |this, window, cx| {
                this.undone = None;
                this.follow(window, cx);
            });
        });
        self.undone = Some((Saying { key: said.key | OWN, words: undone.into(), wrong: false, offer: None }, over));
        for slot in [&mut self.foot, &mut self.above] {
            if slot.role == Role::Say(said.key) {
                slot.pill.mark.rewind();
            }
        }
        self.follow(window, cx);
    }
}

impl Render for Island {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let khipu = self.khipu.clone();
        let model = khipu.model.read(cx);
        let (text_over, said) = (model.text_over, self.saying(model));
        let known = self.area.get().width;
        let width = if known > px(0.0) { known } else { window.viewport_size().width };
        let most = if self.settings { width - px(24.0) } else { width - page_margin(width) * 4.0 - px(PLUS) };
        let (held, touch) = (self.is_held(window), self.plus.frame(text_over, window, cx));

        let mut foot = std::mem::take(&mut self.foot);
        let mut above = std::mem::take(&mut self.above);
        // The «+» comes out of the pill once it is one, and goes back into it before it is not.
        let beside = !self.settings && matches!(foot.role, Role::Say(_) | Role::Pick) && matches!(khipu.model.read(cx).view, View::List);
        if !beside {
            self.bud.to(0.0, SETTLE);
        } else if foot.pill.has_arrived() {
            self.bud.to(1.0, MORPH);
        }
        let out = self.bud.frame(window, cx);
        let under = match khipu.model.read(cx).view {
            _ if self.settings => -IN_DIALOG,
            // Over what the form keeps at its foot, never on it.
            View::Edit(_) => f32::from(editor::foot_height(width)) + APART - FOOT,
            _ => 0.0,
        };
        foot.pill.stand(under, -(PILL + APART) / 2.0 * self.bud.target());
        above.pill.stand(under + APART + if foot.role == Role::Plus { PLUS } else { PILL }, 0.0);
        for slot in [&mut foot, &mut above] {
            let says = matches!(slot.role, Role::Say(_));
            slot.pill.raise(says && self.over);
        }

        let mut anchor = div().absolute().bottom_0().left(relative(0.5)).size_0();
        if let Some(body) = foot.frame(f32::from(most), touch, window, cx) {
            // The button is whichever of the two is more of a «+».
            let is_out = out > 0.6;
            if out > 0.0 {
                let mut bud = body.bud(out, touch, window);
                if std::mem::take(&mut self.is_left) {
                    self.slip.jump(self.bud_at - bud.aside);
                    self.slip.to(0.0, SETTLE);
                }
                bud.aside += self.slip.frame(window, cx);
                self.bud_at = bud.aside;
                anchor = anchor.child(if is_out { self.plus.button(&khipu, &bud, window, cx) } else { bud.shape(cx) });
            }
            if foot.role == Role::Plus && !is_out {
                let button = self.plus.button(&khipu, &body, window, cx);
                anchor = anchor.child(button.child(foot.fill(&body, false, window, cx)));
            } else {
                anchor = anchor.child(self.place(&mut foot, body, held, window, cx));
            }
        }
        if let Some(body) = above.frame(f32::from(most), touch, window, cx) {
            anchor = anchor.child(self.place(&mut above, body, held, window, cx));
        }
        (self.foot, self.above) = (foot, above);

        // Mounted from the start, or what it says first would not be heard.
        let wrong = said.as_ref().is_some_and(|said| said.wrong);
        let status = div()
            .id("status")
            .role(if wrong { Spoken::Alert } else { Spoken::Status })
            .aria_label(said.map_or_else(Default::default, |said| said.words))
            .a11y_synthetic_children(|b| b.parent_node().set_live(Live::Polite));
        let area = self.area.clone();
        let measure = canvas(move |at, _, _| area.set(at.size), |_, _, _, _| {}).absolute().inset_0();
        div().size_full().relative().child(measure).child(status).child(anchor)
    }
}

impl Island {
    /// One pill with what it holds.
    fn place(&mut self, slot: &mut Slot, body: pill::Body, held: bool, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let says = matches!(slot.role, Role::Say(_));
        let khipu = self.khipu.clone();
        let near = (slot.role == Role::Drop).then(|| {
            div().id("near").absolute().inset(px(-NEAR)).on_hover(move |near, _, cx| khipu.change(cx, |model| model.by_folders = *near))
        });
        body.shape(cx).id(slot.id()).block_mouse_except_scroll().children(near).child(slot.fill(&body, held, window, cx)).when(says, |el| {
            el.on_hover(cx.listener(|this, over, window, cx| {
                this.over = *over;
                this.hold(window, cx);
            }))
        })
    }

    fn hold(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hold_time(window, cx);
        // The shell counts again from here.
        self.khipu.change(cx, |_| ());
        cx.notify();
    }
}
