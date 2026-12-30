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

//! The launcher: the search that opens over any program ([`search`]), and the questions or the
//! notice that take its place.
//!
//! It draws a [`Session`] and changes it. What is decided is emitted from it, as an [`Outcome`]; the
//! shell hears it, follows it, and closes the window when it is time. [`size`] is how large the
//! window is for what the session holds: it grows and shrinks downwards, so the search stays still.
//! What comes in place of the search is as tall as its words, and says so once it has been laid out
//! ([`measured`]).
//!
//! The keyboard has to be in the field from the first frame, focused here in `new`: what was typed
//! while the window opened arrives the moment it is active.
//!
//! **Not here:** what a search finds and what a choice leads to (`crate::app::launcher`), and where
//! the window stands and when it goes (`crate::shell`).

mod search;
#[cfg(test)]
mod tests;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Pixels, Role, SharedString, Size, Subscription, Window, canvas, div, prelude::*, px,
    size as area,
};
use khipu_kit::keys::{NextControl, PreviousControl};
use khipu_kit::metrics::{SECTION_PAD, control_height, grown};
use khipu_kit::motion::{ARRIVE, GLIDE, Spring, risen, span};
use khipu_kit::{Button, Face, Label, Theme, answers};

use self::search::Search;
use super::keys;
use super::questions::{self, Questions};
use crate::app::launcher::{Outcome, Session};

const WIDTH: Pixels = px(480.0);
/// Taller than this, questions scroll.
const MOST: Pixels = px(520.0);
/// The part of the change in which what leaves is gone: until then nothing passes over it.
const LEFT_BY: f32 = 0.2;

impl EventEmitter<Outcome> for Session {}

pub fn size(session: &Session, cx: &App) -> Size<Pixels> {
    let height = match (session.notice, &session.form) {
        (None, None) => search::height(session, cx),
        (Some(_), _) => said(session).unwrap_or(SECTION_PAD * 2.0 + Face::BODY.line_height(cx) + foot_height(cx)),
        (None, Some(form)) => said(session).unwrap_or_else(|| questions::height(&form.spec, cx)),
    };
    area(grown(WIDTH, cx), height.min(grown(MOST, cx)).ceil())
}

/// The strip along the foot, with what can be done, `there` or on its way.
pub(super) fn foot(buttons: Vec<Button>, there: f32, window: &Window, cx: &App) -> Div {
    let theme = Theme::of(cx);
    let room = window.viewport_size().width - SECTION_PAD * 2.0;
    // Over the last line of what scrolls above, which has one of its own when there is more.
    let ground = div().absolute().inset_0().top(px(-1.0)).bg(theme.laid(theme.palette.sunken)).border_t_1().border_color(theme.palette.hairline).opacity(there);
    div().relative().flex_none().p(SECTION_PAD).child(ground).child(risen(answers(buttons, room, window, cx), there))
}

/// How tall it is with its buttons side by side.
pub(super) fn foot_height(cx: &App) -> Pixels {
    SECTION_PAD * 2.0 + control_height(cx)
}

fn said(session: &Session) -> Option<Pixels> {
    session.tall.map(px)
}

/// Fills its parent, which must be `relative()`, and tells the session how tall that came out, with
/// `beyond` for the rest of the window.
pub(super) fn measured(session: &Entity<Session>, beyond: Pixels) -> impl IntoElement + use<> {
    let session = session.clone();
    let say = move |at: gpui::Bounds<Pixels>, _: &mut Window, cx: &mut App| {
        let tall = Some(f32::from(at.size.height + beyond).ceil());
        if session.read(cx).tall != tall {
            cx.defer(move |cx| {
                session.update(cx, |session, cx| {
                    session.tall = tall;
                    cx.notify();
                })
            });
        }
    };
    canvas(say, |_, _, _, _| {}).absolute().inset_0()
}

/// What is in the window.
#[derive(Clone)]
enum Front {
    Search(Entity<Search>),
    Questions(Entity<Questions>),
    /// And its button, which has the keyboard.
    Notice(SharedString, FocusHandle),
}

pub struct Launcher {
    session: Entity<Session>,
    front: Front,
    /// What `front` came in place of, while there is something of it to see.
    before: Option<Front>,
    /// From one to the other.
    turn: Spring,
    /// The words, once the window is there.
    come: Spring,
    _watching: Subscription,
}

impl Launcher {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let front = if session.read(cx).form.is_some() {
            Front::Questions(cx.new(|cx| Questions::new(session.clone(), None, window, cx)))
        } else {
            Front::Search(cx.new(|cx| Search::new(session.clone(), window, cx)))
        };
        let watching = cx.observe_in(&session, window, |launcher: &mut Self, _, window, cx| launcher.follow(window, cx));
        let mut come = Spring::phase(0.0);
        come.to(1.0, GLIDE);
        Self { session, front, before: None, turn: Spring::phase(1.0), come, _watching: watching }
    }

    /// Brings what the session holds now. The questions come out of the row that asked for them.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let next = match (&self.front, session.notice) {
            (Front::Notice(..), _) => None,
            (_, Some(notice)) => {
                let close = cx.focus_handle();
                close.focus(window, cx);
                Some(Front::Notice(notice.into(), close))
            }
            (Front::Search(search), None) if session.form.is_some() => {
                let from = search.update(cx, |search, cx| search.hand_over(cx));
                Some(Front::Questions(cx.new(|cx| Questions::new(self.session.clone(), Some(from), window, cx))))
            }
            _ => None,
        };
        if let Some(next) = next {
            self.before = Some(std::mem::replace(&mut self.front, next));
            self.turn.jump(0.0);
            self.turn.to(1.0, ARRIVE);
        }
        cx.notify();
    }

    fn draw(&self, front: &Front, window: &Window, cx: &App) -> AnyElement {
        match front {
            Front::Search(search) => search.clone().into_any_element(),
            Front::Questions(questions) => questions.clone().into_any_element(),
            Front::Notice(words, close) => {
                let session = self.session.clone();
                let close = Button::new("close", self.session.read(cx).lang.strings().banner_close_tip)
                    .accent()
                    .focus(close)
                    .on_click(move |_, _, cx| session.update(cx, |session, cx| cx.emit(session.accept())));
                div()
                    .id("notice")
                    .role(Role::AlertDialog)
                    .aria_label(words.clone())
                    .relative()
                    .flex()
                    .flex_col()
                    .child(measured(&self.session, px(0.0)))
                    .child(div().p(SECTION_PAD).child(Label::new(words.clone()).wrap().silent()))
                    .child(foot(vec![close], 1.0, window, cx))
                    .into_any_element()
            }
        }
    }
}

impl Render for Launcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let come = self.come.frame(window, cx).clamp(0.0, 1.0);
        let turn = self.turn.frame(window, cx).clamp(0.0, 1.0);
        if turn >= LEFT_BY && self.before.take().is_some() && let Front::Questions(questions) = &self.front {
            questions.update(cx, |questions, _| questions.set_off());
        }
        let layer = || div().absolute().inset_0();
        let before = self.before.as_ref().map(|before| layer().opacity(1.0 - span(turn, 0.0, LEFT_BY)).child(self.draw(before, window, cx)));
        // A notice has nothing of its own that moves.
        let there = if matches!(self.front, Front::Notice(..)) { span(turn, LEFT_BY, 1.0) } else { 1.0 };
        let front = layer().opacity(there).when(before.is_some(), |el| el.occlude()).child(self.draw(&self.front, window, cx));
        let session = self.session.clone();
        div()
            .key_context("Launcher")
            .on_action(move |_: &keys::Back, _, cx| session.update(cx, |_, cx| cx.emit(Outcome::Dismiss)))
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
            .size_full()
            .overflow_hidden()
            .bg(theme.floating())
            .text_color(theme.palette.text)
            .child(layer().opacity(come).children(before).child(front))
    }
}
