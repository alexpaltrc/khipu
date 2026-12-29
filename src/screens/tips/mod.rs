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

//! Consejos: how each thing is done, to be read once and gone back to. What an expansion is comes
//! first, with a way to make one, and under it the [`mod@topics`], closed: the page is as long as its
//! titles, and whoever comes looks for theirs. One that opens past the foot of the window is gone to.
//!
//! The arrows pressed here can lead to the hidden theme. Nothing says so.
//!
//! The picture of the taskbar is [`tray`]'s, and the welcome's too.
//!
//! **Not here:** which arrows (`crate::app::secret`).

mod topics;
pub mod tray;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use gpui::{
    AnyElement, App, Context, Div, FocusHandle, Focusable, KeyDownEvent, Pixels, Role, ScrollHandle, Subscription, Window, canvas, div, prelude::*, px,
};
use khipu_kit::metrics::{GAP, ROW_GAP, STACK_GAP, TIGHT, WIDE, grown, page_margin};
use khipu_kit::motion::{SETTLE, Spring};
use khipu_kit::{Button, Expander, Face, Glide, Icon, Ink, Label, Look, Scrolling, Theme, glyph, heading, inset};

use self::topics::{Part, Topic, lead, topics};
use self::tray::{Moment, Tray};
use crate::app::secret::{Arrow, Secret};
use crate::app::View;
use crate::screens::{Khipu, keys};

/// Beyond it, lines are too long to read.
const COLUMN: Pixels = px(820.0);

/// What is kept while the window is closed.
#[derive(Default)]
pub struct Memory {
    /// The topics that are open, by their place.
    open: BTreeSet<usize>,
    scroll: ScrollHandle,
    /// How much of the way to the hidden theme has been pressed.
    secret: Secret,
}

pub struct Tips {
    khipu: Khipu,
    root: FocusHandle,
    glide: Glide,
    /// The topic that is opening, which is being gone to, and how far it has got.
    opening: (usize, Spring),
    _watching: [Subscription; 2],
}

impl Tips {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        // The arrows are heard from the first one.
        window.focus(&root, cx);
        Self {
            khipu: khipu.clone(),
            root,
            glide: Glide::default(),
            opening: (0, Spring::phase(1.0)),
            _watching: [khipu.watch(cx), cx.observe(&khipu.memory.tips, |_, _, cx| cx.notify())],
        }
    }

    fn pressed(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.is_held || self.khipu.model.read(cx).covered() {
            return;
        }
        let arrow = match event.keystroke.key.as_str() {
            "up" => Some(Arrow::Up),
            "down" => Some(Arrow::Down),
            "left" => Some(Arrow::Left),
            "right" => Some(Arrow::Right),
            _ => None,
        };
        let arrow = arrow.filter(|_| !event.keystroke.modifiers.modified());
        if self.khipu.memory.tips.update(cx, |memory, _| memory.secret.press(arrow)) {
            self.khipu.change(cx, |model| model.find_khipu_theme());
        }
    }

    /// Whoever comes back later starts at the top.
    fn back_to_top(&self, cx: &mut Context<Self>) {
        self.khipu.memory.tips.update(cx, |memory, _| memory.scroll = ScrollHandle::new());
    }

    fn back(&mut self, _: &keys::Back, _: &mut Window, cx: &mut Context<Self>) {
        self.back_to_top(cx);
        self.khipu.change(cx, |model| model.view = View::List);
    }

    fn create(&mut self, _: &keys::New, _: &mut Window, cx: &mut Context<Self>) {
        self.back_to_top(cx);
        self.khipu.change(cx, |model| model.start_creating(model.folder.clone()));
    }

    fn header(&self, cx: &Context<Self>) -> Div {
        let t = self.khipu.model.read(cx).t();
        let back = Button::new("back", t.back).subtle().leading(Icon::new(glyph::BACK)).action(keys::Back);
        let title = div().id("title").role(Role::Heading).aria_label(t.tips_button_tip).child(Label::title(t.tips_button_tip).silent());
        let side = || div().flex_1().flex();
        div().flex().items_center().child(side().child(back)).child(title).child(side())
    }

    /// What an expansion is: said, shown and named.
    fn lead(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let model = self.khipu.model.read(cx);
        let (lead, new) = (lead(model), model.t().new_expansion);
        let [typed, shown] = lead.heads;
        let first = Face::CODE.width(&lead.trigger, window, cx).max(Face::CAPTION.width(typed, window, cx));
        let arrow = Face::BODY.width("→", window, cx);
        let head = |text: &'static str| Label::caption(text).ink(Ink::Secondary);
        let sample = inset(cx)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .flex()
                    .gap(WIDE)
                    .child(div().w(first).child(head(typed).spoken("typed")))
                    .child(div().w(arrow))
                    .child(head(shown).spoken("shown")),
            )
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(WIDE)
                    .child(div().flex_none().w(first).child(Label::code(lead.trigger).ink(Ink::Accent).spoken("trigger")))
                    .child(div().flex_none().w(arrow).child(Label::new("→").ink(Ink::Secondary)))
                    .child(div().flex_1().min_w_0().child(Label::new(lead.result).wrap().spoken("result"))),
            );
        div()
            .flex()
            .flex_col()
            .gap(ROW_GAP)
            .child(div().flex().flex_col().gap(TIGHT).child(heading(lead.title)).child(Label::new(lead.text).ink(Ink::Secondary).wrap().spoken("what")))
            .child(sample)
            .child(Label::caption(lead.note).ink(Ink::Secondary).wrap().spoken("names"))
            .child(div().flex().child(Button::new("new", new).accent().action(keys::New)))
    }

    fn topic(&self, place: usize, topic: Topic, going: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let memory = &self.khipu.memory.tips;
        let open = memory.read(cx).open.contains(&place);
        let toggle = cx.listener(move |tips: &mut Self, open: &bool, _, cx| {
            tips.khipu.memory.tips.update(cx, |memory, _| if *open { memory.open.insert(place) } else { memory.open.remove(&place) });
            if *open {
                tips.opening = (place, Spring::phase(0.0));
                tips.opening.1.to(1.0, SETTLE);
            }
            cx.notify();
        });
        let said: Vec<AnyElement> = topic.parts.into_iter().enumerate().map(|(i, part)| self::part(i == 0, part, window, cx)).collect();
        // Asked for in every frame of the way, while there is more of it to see each time.
        let ask = going.then(|| canvas(|at, window, _| window.request_autoscroll(at), |_, _, _, _| {}).absolute().inset_0());
        div().relative().child(Expander::new(("topic", place), topic.title, open, &self.glide, place).on_toggle(toggle).children(said)).children(ask)
    }
}

/// The kit leaves [`TIGHT`] between one part and the next.
fn part(first: bool, part: Part, window: &Window, cx: &App) -> AnyElement {
    let apart = |el: Div, gap: Pixels| if first { el } else { el.pt(gap - TIGHT) };
    match part {
        Part::Text(text) => apart(div(), GAP).child(Label::new(text).wrap()).into_any_element(),
        Part::About(name, text) => apart(div(), STACK_GAP)
            .flex()
            .flex_col()
            .gap(TIGHT)
            .child(Label::strong(name).wrap())
            .child(Label::new(text).wrap())
            .into_any_element(),
        Part::Tray => apart(div(), WIDE).child(Tray::new(Moment::STILL)).into_any_element(),
        Part::Keys(rows) => {
            let widest = rows.iter().map(|(keys, _)| Face::CODE.width(keys, window, cx)).max().unwrap_or_default();
            let rows = rows.into_iter().map(|(keys, does)| {
                div()
                    .flex()
                    .items_baseline()
                    .gap(WIDE)
                    .child(div().flex_none().w(widest).child(Label::code(keys).ink(Ink::Accent)))
                    .child(div().flex_1().min_w_0().child(Label::new(does).wrap()))
            });
            div().flex().flex_col().gap(TIGHT).children(rows).into_any_element()
        }
    }
}

impl Focusable for Tips {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for Tips {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let margin = page_margin(window.viewport_size().width);
        let going = (!self.opening.1.at_rest()).then_some(self.opening.0);
        self.opening.1.frame(window, cx);
        let said = topics(self.khipu.model.read(cx), cx);
        let said: Vec<Div> = said.into_iter().enumerate().map(|(i, topic)| self.topic(i, topic, going == Some(i), window, cx)).collect();
        let said = self.glide.under(Look::controls(&Theme::of(cx).palette), div().flex().flex_col().children(said));
        let column = div().w_full().max_w(grown(COLUMN, cx)).flex().flex_col().gap(px(28.0)).child(self.lead(window, cx)).child(said);
        let scroll = self.khipu.memory.tips.read(cx).scroll.clone();
        div()
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .px(margin)
            .pt(margin - TIGHT)
            .on_action(cx.listener(Self::back))
            .on_action(cx.listener(Self::create))
            .on_key_down(cx.listener(Self::pressed))
            .child(self.header(cx).flex_none().pb(STACK_GAP - TIGHT))
            // The bar and the rings of the keyboard go in the margin.
            .child(Scrolling::new("tips", &scroll).melting(Theme::of(cx).page()).flex_1().mx(-WIDE).child(div().px(WIDE).pt(TIGHT).pb(margin).flex().flex_col().items_center().child(column)))
    }
}
