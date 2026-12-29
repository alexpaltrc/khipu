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

//! A row in the hand: what it takes to pull one out of its place, the cards that follow the pointer
//! and their way back when they are let go on nothing.
//!
//! The model says what is held (`AppState::dragging`): [`crate::app::AppState::grab`] starts it here, and it ends
//! when somebody takes it, or here. Each card has one spring, from its place in the list to its place
//! in the hand, so it turns round wherever it is. The places they leave stay empty until they are back.
//! Only what is in sight flies: the number says how many go.
//!
//! Those that somebody took go in where they were let go, smaller and smaller, and then are seen again
//! in their places in the list, if they still have one.
//!
//! **Not here:** the folders to let go on ([`crate::screens::island`]), and what letting go on another
//! row does ([`super::pair`]).

use std::collections::HashSet;
use std::time::Duration;

use gpui::{Bounds, Context, Instant, MouseUpEvent, Pixels, Point, Window, div, point, prelude::*, px};
use khipu_kit::metrics::{WIDE, grown};
use khipu_kit::motion::{ARRIVE, BOUNCE, GLIDE, LEAVE, SETTLE, STRETCH, Spring, span};
use khipu_kit::{Face, Ink, Label, Theme};

use super::face::{self, Dress};
use super::plan::Plan;
use super::{Entry, Levels, Library};

/// How far the pointer goes before it is a drag. Turning back does not undo it.
const PULL: f64 = 18.0;
/// Between one of the others setting off and the next, and how many turns there are.
const TURN: Duration = Duration::from_millis(45);
const TURNS: usize = 5;
/// How many can be seen under the one in the hand, and how much of each.
const PEEK: usize = 2;
const STEP: (f32, f32) = (5.0, 6.0);
/// When the number comes.
const COUNTED: Duration = Duration::from_millis(200);
const COUNT: Pixels = px(22.0);
/// How large a card is when it has gone into something.
const GONE: f32 = 26.0;
/// What is left of the card over a row that would take it.
const THIN: f32 = 0.1;
/// The band at each end of the list that moves it, and what of it goes at full speed.
const BAND: f32 = 46.0;
const FULL: f32 = 12.0;
const SPEED: (f32, f32) = (90.0, 900.0);

/// A row being pressed, which is not a drag yet.
pub struct Press {
    pub row: Entry,
    pub place: usize,
    pub at: Point<Pixels>,
    /// Where in the row.
    pub hold: Point<Pixels>,
    pub clicks: usize,
}

struct Card {
    row: Entry,
    /// 0 in its place in the list, 1 in the hand.
    out: Spring,
}

pub struct Carry {
    /// The one that was grabbed, and then the others from the top of the list.
    cards: Vec<Card>,
    all: HashSet<String>,
    held: bool,
    hold: Point<Pixels>,
    pointer: Point<Pixels>,
    since: Option<Instant>,
    /// The row that would take them.
    over: Option<String>,
    lights: Levels,
    thin: Spring,
    count: Spring,
    /// Where they went in, if somebody took them, and how far in they are.
    into: Option<Point<Pixels>>,
    inside: Spring,
    /// How much of them is seen again in the list.
    back: Spring,
}

impl Carry {
    pub fn has(&self, trigger: &str) -> bool {
        self.all.contains(trigger)
    }

    pub fn is_held(&self) -> bool {
        self.held
    }

    /// How much a row is lit because it would take what is held.
    pub fn light(&mut self, trigger: &str, window: &Window, cx: &gpui::App) -> f32 {
        let on = self.held && self.over.as_deref() == Some(trigger);
        self.lights.level(trigger, on, window, cx)
    }
}

impl Library {
    /// The pointer goes on, pressed.
    pub(super) fn pull(&mut self, to: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(press) = self.press.take_if(|press| (to - press.at).magnitude() >= PULL) {
            self.grab(press, cx);
        }
        if let Some(carry) = self.carry.as_mut().filter(|carry| carry.held) {
            carry.pointer = to;
            self.look_under();
            cx.notify();
        }
    }

    fn grab(&mut self, press: Press, cx: &mut Context<Self>) {
        let trigger = press.row.trigger.clone();
        if self.shown.place_of(&trigger).is_none() {
            return;
        }
        self.khipu.change(cx, |model| model.grab(&trigger));
        let all: HashSet<String> = self.khipu.model.read(cx).dragging.iter().flatten().cloned().collect();
        let seen = self.plan.touched(self.area.get().seen(), self.shown.len());
        let others = seen.map(|place| self.shown.entry(place)).filter(|row| row.trigger != trigger && all.contains(&row.trigger));
        let cards = std::iter::once(press.row).chain(others).map(|row| Card { row, out: Spring::phase(0.0) }).collect();
        self.pairing = None;
        self.over = None;
        self.carry = Some(Carry {
            cards,
            all,
            held: true,
            hold: press.hold,
            pointer: press.at,
            since: None,
            over: None,
            lights: Levels::default(),
            thin: Spring::phase(1.0),
            count: Spring::phase(0.0),
            into: None,
            inside: Spring::phase(0.0),
            back: Spring::phase(0.0),
        });
    }

    /// Which row is under the pointer and would take what is held.
    fn look_under(&mut self) {
        let (area, shown) = (self.area.get(), &self.shown);
        if let Some(carry) = &mut self.carry {
            let mut reach = area.view;
            reach.size.height -= self.plan.foot;
            let place = reach.contains(&carry.pointer).then(|| self.plan.at(carry.pointer - area.origin, shown.len())).flatten();
            carry.over = place.map(|place| shown.entry(place).trigger.clone()).filter(|trigger| !carry.has(trigger));
        }
    }

    /// Let go of, wherever it is. The folders at the foot have had their turn already.
    pub(super) fn drop_carried(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.carry.as_ref().is_some_and(Carry::is_held) {
            return;
        }
        self.pull(event.position, cx);
        if self.khipu.model.read(cx).dragging.is_none()
            && let Some(carry) = &mut self.carry
        {
            (carry.held, carry.into) = (false, Some(event.position));
            carry.inside.to(1.0, ARRIVE);
            carry.count.to(0.0, LEAVE);
            return cx.notify();
        }
        let over = self.carry.as_ref().and_then(|carry| carry.over.clone());
        if let (Some(target), Some(triggers)) = (over, self.khipu.model.read(cx).dragging.clone()) {
            self.start_pairing(target, triggers, window, cx);
        }
        self.let_go(cx);
    }

    /// Everything stays where it was.
    pub(super) fn let_go(&mut self, cx: &mut Context<Self>) {
        if self.khipu.model.read(cx).dragging.is_some() && self.carry.is_some() {
            self.khipu.change(cx, |model| model.let_go());
        }
        self.carry_home(cx);
    }

    /// Whatever became of them, the cards go back to where their rows are now.
    pub(super) fn carry_home(&mut self, cx: &mut Context<Self>) {
        if let Some(carry) = self.carry.as_mut().filter(|carry| carry.held) {
            carry.held = false;
            carry.thin.to(1.0, ARRIVE);
            carry.count.to(0.0, LEAVE);
            for card in &mut carry.cards {
                card.out.to(0.0, SETTLE);
            }
            cx.notify();
        }
    }

    /// Moves the list on while the pointer is at one of its ends with something in it.
    pub(super) fn roll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let by_folders = self.khipu.model.read(cx).by_folders;
        let held = self.carry.as_ref().filter(|carry| carry.held && !by_folders).map(|carry| carry.pointer);
        let Some(pointer) = held.or_else(|| self.marquee.pointer()) else {
            self.rolled = None;
            return;
        };
        let view = self.area.get().view;
        let speed = if (view.left()..view.right()).contains(&pointer.x) { speed(view, pointer.y) } else { 0.0 };
        if speed == 0.0 {
            self.rolled = None;
            return;
        }
        let now = cx.background_executor().now();
        let gone = self.rolled.replace(now).map_or(0.0, |last| now.duration_since(last).as_secs_f32().min(0.05));
        let handle = self.scroll.0.borrow().base_handle.clone();
        let (from, most) = (handle.offset(), handle.max_offset().y);
        let to = (from.y - px(speed * gone)).clamp(-most, px(0.0));
        if to != from.y {
            handle.set_offset(point(from.x, to));
            let mut area = self.area.get();
            area.origin.y += to - from.y;
            self.area.set(area);
            self.look_under();
            self.stretch_marquee(pointer, cx);
        }
        if gone == 0.0 || to != from.y {
            window.request_animation_frame();
        }
    }

    /// The cards that are not in their places, over the list.
    pub(super) fn in_hand(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut hand = div().absolute().top_0().left(WIDE).right(WIDE);
        let Some(mut carry) = self.carry.take() else {
            return hand;
        };
        let area = self.area.get();
        let scrolled = area.origin - area.view.origin;
        let inside = carry.inside.frame(window, cx).clamp(0.0, 1.0);
        if inside > 0.6 {
            carry.back.to(1.0, ARRIVE);
        }
        let back = carry.back.frame(window, cx).clamp(0.0, 1.0);
        let into = carry.into.map(|into| into - area.view.origin);
        let piled = carry.cards.len().saturating_sub(1).min(PEEK) as f32;
        let held = hand_at(&carry, &self.plan, area.view, piled);
        let since = *carry.since.get_or_insert(cx.background_executor().now());
        let waited = cx.background_executor().now().duration_since(since);
        if carry.held {
            carry.thin.to(if carry.over.is_some() { THIN } else { 1.0 }, ARRIVE);
            if carry.all.len() > 1 && waited >= COUNTED {
                carry.count.to(1.0, BOUNCE);
            }
            let mut late = carry.all.len() > 1 && waited < COUNTED;
            for (i, card) in carry.cards.iter_mut().enumerate().filter(|(_, card)| card.out.target() == 0.0) {
                if waited >= TURN * i.saturating_sub(1).min(TURNS) as u32 {
                    card.out.to(1.0, if i == 0 { GLIDE } else { STRETCH });
                } else {
                    late = true;
                }
            }
            if late {
                window.request_animation_frame();
            }
        }
        let thin = carry.thin.frame(window, cx).clamp(0.0, 1.0);
        let count = carry.count.frame(window, cx).max(0.0);
        for (i, card) in carry.cards.iter_mut().enumerate().rev() {
            let out = card.out.frame(window, cx);
            let depth = i.min(PEEK) as f32;
            let in_hand = held + point(px(STEP.0 * depth), px(STEP.1 * depth));
            let (at, here, surface) = match self.shown.place_of(&card.row.trigger) {
                Some(place) => {
                    let mut place = self.plan.place(place).origin + scrolled;
                    // From just out of sight, however far it is.
                    place.y = place.y.clamp(-self.plan.pitch, area.view.size.height);
                    let at = place + (in_hand - place) * out;
                    (at, 1.0, face::lifted(at, place))
                }
                // It went somewhere that is not in this list.
                None => (in_hand, out.clamp(0.0, 1.0), 1.0),
            };
            // Those that nobody would see under the pile are drawn only on their way.
            if carry.held && i > PEEK && card.out.at_rest() && card.out.value() == 1.0 {
                continue;
            }
            if let Some(into) = into {
                let there = self.shown.place_of(&card.row.trigger).map(|place| self.plan.place(place).origin + scrolled);
                hand = hand.children(self.gone_in(i, &card.row, at, into, inside, window, cx));
                hand = hand.children(there.filter(|_| back > 0.0).map(|place| self.seen_again(i, &card.row, place, back, window, cx)));
                continue;
            }
            // Over a row that would take them, the row has to be seen.
            let through = if i == 0 { thin } else { span(thin, THIN, 1.0) };
            let row = card.row.clone();
            let selected = self.khipu.model.read(cx).selected.contains(&row.trigger);
            let dress = Dress { form_tip: None, selected: selected && !carry.held, ..self.dress(&row, window, cx) };
            let number = (i == 0 && count > 0.0).then(|| number(carry.all.len(), count, cx));
            let el = div()
                .absolute()
                .left(at.x)
                .top(at.y)
                .w(self.plan.size.width)
                .h(self.plan.size.height)
                .opacity(here * through)
                .children((surface > 0.0).then(|| face::surface(surface, cx)))
                .child(face::face(&row, &dress, cx))
                .children(number)
                .id(("card", i));
            hand = hand.child(el);
        }
        let going = if into.is_some() { back < 1.0 } else { carry.cards.iter().any(|card| !card.out.at_rest()) };
        if carry.held || going {
            self.carry = Some(carry);
        } else {
            // The rows are drawn in their places from the next frame on.
            window.request_animation_frame();
        }
        hand
    }

    /// A card that was at `at` on its way into `into`: what it says goes first, and then it closes on
    /// the point it was let go on.
    fn gone_in(&mut self, i: usize, row: &Entry, at: Point<Pixels>, into: Point<Pixels>, inside: f32, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if inside >= 1.0 || i > PEEK {
            return None;
        }
        let size = self.plan.size;
        let small = |length: Pixels| length + (px(GONE).min(length) - length) * inside;
        let (width, height) = (small(size.width), small(size.height));
        let from = at + point(size.width / 2.0, size.height / 2.0);
        let middle = from + (into - from) * inside;
        let dress = Dress { form_tip: None, selected: false, ..self.dress(row, window, cx) };
        let words = span(inside, 0.5, 0.0);
        let face = (words > 0.0).then(|| {
            let left = (width - size.width) / 2.0;
            div().absolute().left(left).top((height - size.height) / 2.0).w(size.width).h(size.height).opacity(words).child(face::face(row, &dress, cx))
        });
        let card = div().absolute().left(middle.x - width / 2.0).top(middle.y - height / 2.0).w(width).h(height).opacity(span(inside, 1.0, 0.7));
        Some(card.child(face::surface(1.0, cx)).child(div().absolute().inset_0().overflow_hidden().children(face)).id(("gone", i)))
    }

    fn seen_again(&mut self, i: usize, row: &Entry, place: Point<Pixels>, back: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dress = Dress { form_tip: None, ..self.dress(row, window, cx) };
        let size = self.plan.size;
        div().absolute().left(place.x).top(place.y).w(size.width).h(size.height).opacity(back).child(face::face(row, &dress, cx)).id(("back", i))
    }
}

/// Where the card in the hand is, from the corner of what can be seen of the list: within its sides,
/// and above what is at its foot.
fn hand_at(carry: &Carry, plan: &Plan, view: Bounds<Pixels>, piled: f32) -> Point<Pixels> {
    let at = carry.pointer - carry.hold - view.origin;
    let right = (view.size.width - plan.size.width).max(px(0.0));
    let bottom = view.size.height - plan.foot - plan.size.height - px(STEP.1 * piled);
    point(at.x.clamp(px(0.0), right), at.y.min(bottom))
}

/// How fast the list goes by with the pointer at `y`: up or down, faster the nearer to the end.
fn speed(view: Bounds<Pixels>, y: Pixels) -> f32 {
    if view.size.height < px(BAND * 2.0) {
        return 0.0;
    }
    let deep = |inside: Pixels| {
        let inside = f32::from(inside);
        if !(-FULL..BAND).contains(&inside) {
            return 0.0;
        }
        let share = ((BAND - inside) / (BAND - FULL)).min(1.0);
        SPEED.0 + (SPEED.1 - SPEED.0) * share * share
    };
    deep(view.bottom() - y) - deep(y - view.top())
}

/// How many go, on the corner of the card.
fn number(count: usize, share: f32, cx: &gpui::App) -> impl IntoElement + use<> {
    let p = Theme::of(cx).palette;
    let whole = grown(COUNT, cx);
    let size = whole * share;
    // From its middle.
    div().absolute().top(-whole / 2.0).right(-whole / 2.0).h(whole).min_w(whole).flex().items_center().justify_center().child(
        div()
            .h(size)
            .min_w(size)
            .px(px(6.0 * share.min(1.0)))
            .rounded(whole)
            .bg(p.accent_fill)
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .children((share > 0.5).then(|| Label::new(count.to_string()).face(Face::STRONG).silent().ink(Ink::OnAccent))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn the_ends_of_the_list_move_it() {
        let view = Bounds::new(point(px(0.0), px(100.0)), size(px(500.0), px(400.0)));
        let at = |y: f32| speed(view, px(y));
        assert_eq!((at(300.0), at(146.0), at(454.0)), (0.0, 0.0, 0.0));
        assert_eq!((at(112.0), at(95.0), at(490.0), at(510.0)), (-900.0, -900.0, 900.0, 900.0));
        assert!(at(460.0) > 90.0 && at(460.0) < at(480.0), "faster the nearer to the end");
        assert_eq!((at(80.0), at(520.0)), (0.0, 0.0), "too far out");
        assert_eq!(speed(Bounds::new(view.origin, size(px(500.0), px(90.0))), px(101.0)), 0.0, "too short");
    }
}
