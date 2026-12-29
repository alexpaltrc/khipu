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

//! A message in the pill: its words come one letter after another, then the rule and, last, what it
//! offers — to take back what it tells, or to close it — while a line under them says how long it
//! stays. An error has none: it waits to be closed.
//!
//! **Not here:** which message is said ([`super::Island::saying`]), and when its time is over
//! (`crate::shell`).

use std::time::Duration;

use gpui::{AnyElement, App, Context, FocusHandle, SharedString, Task, Window, div, prelude::*, px};
use khipu_kit::metrics::control_height;
use khipu_kit::motion::Cascade;
use khipu_kit::{Button, Face, Label, Letters, Theme, glyph};

use super::Island;
use super::mark::Sign;
use super::pill::{pill, taller};
use super::slot::{Content, Ground, Room};
use crate::screens::Khipu;

/// Where the words start, and what is after them: nothing, or the rule and a button.
const WORDS: f32 = 42.0;
const QUIET: f32 = 18.0;
const RULE: (f32, f32) = (10.0, 4.0);
const INSET: f32 = 6.0;
/// Each side of the words of a button.
const PAD: f32 = 20.0;
const LINES: usize = 4;
/// What the words wait: for the pill to open, for it to come up, and for others to make way.
const OPENS: Duration = Duration::from_millis(150);
const RISES: Duration = Duration::from_millis(280);
const MAKES_WAY: Duration = Duration::from_millis(170);
/// The rule comes this long after the last letter, and the button after the rule.
const THEN: Duration = Duration::from_millis(20);
const LAST: Duration = Duration::from_millis(40);
/// Its time shows once there is something to read.
const TIMED: Duration = Duration::from_millis(370);
/// And is drawn no more often than this: it is too slow for anyone to see its steps.
const OFTEN: Duration = Duration::from_millis(40);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Offer {
    /// To take back what it tells.
    Undo,
    /// To close it: it does not go by itself.
    Close,
}

/// What is said.
#[derive(Clone, PartialEq, Debug)]
pub struct Saying {
    pub key: u64,
    pub words: SharedString,
    pub wrong: bool,
    pub offer: Option<Offer>,
}

pub struct Message {
    khipu: Khipu,
    settings: bool,
    said: Saying,
    letters: Letters,
    after: Cascade,
    time: Cascade,
    /// How wide its words are.
    width: f32,
    /// Of the button, and of one that is going: the next message has the first by then.
    focus: FocusHandle,
    idle: FocusHandle,
    /// Draws it again when its line is a pixel shorter.
    next: Option<Task<()>>,
}

impl Message {
    /// `rising`: the pill comes with it. `instead`: another one makes way for it.
    pub fn new(khipu: &Khipu, settings: bool, said: Saying, focus: &FocusHandle, rising: bool, instead: bool, cx: &App) -> Self {
        let delay = match () {
            () if rising => RISES,
            () if instead => MAKES_WAY,
            () => OPENS,
        };
        let (mut after, mut time) = (Cascade::new(LAST), Cascade::new(Duration::ZERO));
        after.show(delay + Letters::arriving(said.words.chars().count()) + THEN);
        time.show(TIMED);
        Self { khipu: khipu.clone(), settings, said, letters: Letters::Arrive(delay), after, time, width: 0.0, focus: focus.clone(), idle: cx.focus_handle(), next: None }
    }

    /// What it offers, in words.
    fn offer(&self, cx: &App) -> Option<(Offer, &'static str)> {
        let t = self.khipu.model.read(cx).t();
        self.said.offer.map(|offer| (offer, if offer == Offer::Undo { t.undo } else { t.banner_close_tip }))
    }

    /// How much of its time is left, while it runs or is held.
    fn left(&self, cx: &App) -> Option<f32> {
        self.khipu.model.read(cx).note(self.settings).filter(|note| note.key == self.said.key)?.left
    }

    /// Says when its line is to be drawn again: once there is a pixel less of it.
    fn count_down(&mut self, length: f32, window: &mut Window, cx: &mut Context<Island>) {
        let model = self.khipu.model.read(cx);
        let banner = if self.settings { &model.settings_note } else { &model.banner };
        let life = banner.as_ref().and_then(|banner| banner.lifetime());
        self.next = life.filter(|_| length > 0.0).map(|life| {
            let pixel = life.div_f32((length * window.scale_factor()).max(1.0)).max(OFTEN);
            cx.spawn(async move |island, cx| {
                cx.background_executor().timer(pixel).await;
                // The window may be gone.
                let _ = island.update(cx, |_, cx| cx.notify());
            })
        });
    }
}

impl Content for Message {
    fn sign(&self) -> Sign {
        if self.said.wrong { Sign::Wrong } else { Sign::Done }
    }

    fn room(&mut self, most: f32, window: &mut Window, cx: &mut App) -> Room {
        let button = |words| f32::from(Face::STRONG.measure(words, gpui::Pixels::MAX, window, cx).width) + PAD;
        let after = match self.offer(cx) {
            None => QUIET,
            Some((offer, words)) => RULE.0 + 1.0 + RULE.1 + if offer == Offer::Undo { button(words) } else { control_height(cx).into() } + INSET,
        };
        let start = WORDS + taller(cx) / 2.0;
        let words = Face::BODY.measure(self.said.words.clone(), px((most - start - after).max(40.0)), window, cx);
        self.width = words.width.into();
        let line = f32::from(Face::BODY.line_height(cx));
        let rest = f32::from(words.height).min(line * LINES as f32) - line;
        Room { width: start + self.width + after, height: pill(cx) + rest, swell: 0.0, calm: false }
    }

    fn leave(&mut self, replaced: bool) {
        self.letters = if replaced { Letters::MakeWay } else { Letters::Leave };
        self.after.hide();
        self.time.hide();
        self.next = None;
    }

    fn lasts(&self) -> Duration {
        if self.letters == Letters::MakeWay { Duration::from_millis(240) } else { OPENS }
    }

    fn draw(&mut self, ground: &Ground, window: &mut Window, cx: &mut Context<Island>) -> AnyElement {
        let p = Theme::of(cx).palette;
        let (line, pill) = (f32::from(Face::BODY.line_height(cx)), pill(cx));
        let offer = self.offer(cx);
        let after = self.after.frame(2, window, cx);
        let timed = self.time.frame(1, window, cx)[0];
        let over = !ground.leaving && ground.held;
        let length = (ground.width - pill).max(0.0);
        let left = self.left(cx).filter(|_| timed > 0.0);
        if left.is_none() || over || ground.leaving {
            self.next = None;
        } else {
            self.count_down(length, window, cx);
        }
        let time = left.map(|left| {
            let ink = p.accent_fill.opacity(if over || p.contrast { 1.0 } else { 0.8 });
            div().absolute().left(px(pill / 2.0)).bottom(px(3.0)).h(px(2.0)).w(px(length * left)).rounded_full().bg(ink).opacity(timed)
        });

        let words = Label::new(self.said.words.clone()).silent().lines(LINES).letters(("words", ground.id), self.letters);
        let words = div().absolute().left(px(WORDS + taller(cx) / 2.0)).top(px((pill - line) / 2.0)).w(px(self.width)).flex().child(words);
        let button = offer.map(|(offer, name)| {
            let (khipu, settings, island) = (self.khipu.clone(), self.settings, cx.entity());
            let id = ("offer", ground.id);
            let button = match offer {
                Offer::Undo => Button::new(id, name).subtle().offers().on_click(move |_, window, cx| island.update(cx, |island, cx| island.take_back(window, cx))),
                Offer::Close => Button::icon(id, glyph::CLOSE, name).on_click(move |_, _, cx| khipu.change(cx, |model| model.close_note(settings))),
            };
            let button = button.focus(if ground.leaving { &self.idle } else { &self.focus });
            div()
                .absolute()
                .right(px(INSET))
                .top(px(INSET))
                .flex()
                .items_center()
                .gap(px(RULE.1))
                .child(div().w(px(1.0)).h(px(18.0)).bg(p.text.opacity(if p.contrast { 1.0 } else { 0.2 })).opacity(after[0] * ground.open))
                .child(div().opacity(after[1] * ground.open).child(button.round()))
        });
        div().absolute().inset_0().child(words).children(button).children(time).into_any_element()
    }
}
