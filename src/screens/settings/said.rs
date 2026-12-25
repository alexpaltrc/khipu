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

//! What Khipu has to say while Ajustes is open: a pill at the foot of the dialog, over whatever the
//! page is scrolled to. It rises, its words come after it, and an error stays with a cross until it is
//! put away. The pointer on it stops its time.
//!
//! **Not here:** how long it stays and what it says (`AppState::note`). It has no line for the time
//! that is left, as the island has: nothing said here can be taken back.

use std::time::Duration;

use gpui::{Context, Empty, Pixels, Role, SharedString, Subscription, Window, accesskit::Live, div, prelude::*, px};
use khipu_kit::metrics::{CONTROL, ROW_GAP, WIDE};
use khipu_kit::motion::{Presence, STRETCH, Spring, span};
use khipu_kit::{Button, Face, Icon, Ink, Label, Letters, Theme, glyph};

use super::{WIDTH, width_of};
use crate::app::BannerKind;
use crate::screens::Khipu;

const HEIGHT: Pixels = px(44.0);
/// From its edge to the icon, and from the last letter to its edge.
const LEFT: Pixels = px(18.0);
const RIGHT: Pixels = px(20.0);
/// Round the cross, which stands as far from the edge as from the top.
const ROUND: Pixels = px(6.0);
const ICON: Pixels = px(16.0);
/// How far it comes from.
const RISE: f32 = 16.0;
const LETTERS: Duration = Duration::from_millis(90);

struct Note {
    message: SharedString,
    error: bool,
    key: u64,
}

pub struct Said {
    khipu: Khipu,
    pill: Presence<Note>,
    /// It stretches from one message to the next.
    width: Spring,
    _watching: Subscription,
}

impl Said {
    pub fn new(khipu: &Khipu, cx: &mut Context<Self>) -> Self {
        let mut said = Self { khipu: khipu.clone(), pill: Presence::default(), width: Spring::length(0.0), _watching: cx.observe(&khipu.model, |said, _, cx| said.follow(cx)) };
        said.follow(cx);
        said
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        match self.khipu.model.read(cx).note(true) {
            Some(note) if self.pill.is_shown() && self.pill.content().is_some_and(|said| said.key == note.key) => return,
            Some(note) => self.pill.show(Note { message: note.message.to_owned().into(), error: note.kind == BannerKind::Error, key: note.key }),
            None => self.pill.hide(),
        }
        cx.notify();
    }
}

impl Render for Said {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.pill.is_shown();
        if let Some(note) = self.pill.content() {
            let around = LEFT + ICON + ROW_GAP + if note.error { ROW_GAP + CONTROL + ROUND } else { RIGHT };
            // The dialog is no wider than the window lets it be.
            let widest = WIDTH.min(window.viewport_size().width - px(120.0)) - WIDE * 2.0;
            let wanted = (width_of(&note.message, Face::BODY, window, cx) + around + px(2.0)).min(widest);
            if self.width.value() == 0.0 { self.width.jump(wanted.into()) } else { self.width.to(wanted.into(), STRETCH) }
        } else {
            self.width.jump(0.0);
        }
        let (width, whole) = (self.width.frame(window, cx), self.width.target());
        let Some((note, share)) = self.pill.frame(window, cx) else { return Empty.into_any_element() };
        let p = Theme::of(cx).palette;
        let (icon, ink) = if note.error { (glyph::ERROR, Ink::Danger) } else { (glyph::CHECK, Ink::Accent) };
        let words = Label::new(note.message.clone()).silent().wrap().letters(("said", note.key), Letters::Arrive(LETTERS));
        let close = note.error.then(|| {
            let name = self.khipu.model.read(cx).t().banner_close_tip;
            Button::icon("close-note", glyph::CLOSE, name).on_click(cx.listener(|said, _, _, cx| said.khipu.change(cx, |model| model.close_note(true))))
        });
        // As wide as it is going to be, so that no word changes line on the way.
        let line = div()
            .w(px(whole - 2.0))
            .min_h(HEIGHT)
            .pl(LEFT)
            .pr(if note.error { ROUND } else { RIGHT })
            .py(ROUND)
            .flex()
            .items_center()
            .gap(ROW_GAP)
            .child(Icon::new(icon).size(ICON).ink(ink))
            .child(div().flex_1().min_w_0().child(words))
            .children(close);
        let pill = div()
            .id("said")
            .role(if note.error { Role::Alert } else { Role::Status })
            .aria_label(note.message.clone())
            .a11y_synthetic_children(|b| b.parent_node().set_live(Live::Polite))
            .on_hover(cx.listener(|said, over: &bool, _, cx| {
                let over = *over;
                said.khipu.change(cx, |model| model.hold_note(true, over));
            }))
            .occlude()
            .relative()
            .top(px(RISE * (1.0 - share)))
            .w(px(width))
            .overflow_hidden()
            .rounded(HEIGHT / 2.0)
            // There almost at once: the page is never read through it.
            .opacity(span(share, 0.0, 0.3))
            .bg(p.card)
            .border_1()
            .border_color(if p.contrast { p.text } else { p.hairline })
            .shadow(p.popup_shadow())
            .child(line)
            .when(!shown, |el| el.child(div().absolute().inset_0().occlude()));
        let foot = div().absolute().left(WIDE).right(WIDE).bottom(WIDE).flex().justify_center();
        foot.child(pill).into_any_element()
    }
}
