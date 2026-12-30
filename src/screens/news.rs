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

//! «Novedades», the card over the list after an update: open while `AppState::news_in_front`.
//!
//! It comes up from under the window and stays until somebody says they have seen it: with the ×, with
//! its button or with Enter. Neither Esc nor a press outside takes it away, because it comes only once.
//!
//! **Not here:** what it says, and of which release (`crate::app::news`).

use gpui::{App, Context, Div, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::{SECTION_GAP, TIGHT, WIDE, grown};
use khipu_kit::{Button, Dialog, Face, Icon, Ink, Label, Modal, glyph, tag};

use crate::app::news::{Item, RELEASE, items};
use crate::app::words;
use crate::screens::Khipu;

/// How far below its place it starts, as a share of the window: out of sight.
const FROM: f32 = 0.6;

pub struct News {
    khipu: Khipu,
    card: Modal<()>,
    _watching: Subscription,
}

impl News {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let watching = cx.observe_in(&khipu.model, window, |news: &mut Self, _, window, cx| news.follow(window, cx));
        let mut news = Self { khipu: khipu.clone(), card: Modal::default(), _watching: watching };
        news.follow(window, cx);
        news
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.khipu.model.read(cx).news_in_front();
        match (wanted, self.card.is_open()) {
            (true, false) => self.card.open((), window, cx),
            (false, true) => self.card.close(window, cx),
            _ => {}
        }
        cx.notify();
    }

    fn seen(&mut self, cx: &mut Context<Self>) {
        self.khipu.change(cx, |model| model.dismiss_whats_new());
    }
}

impl Render for News {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.khipu.model.read(cx);
        let (lang, items) = (model.settings.lang, items(model));
        let say = |es, en, fil, hi| words::in_lang(lang, es, en, fil, hi);
        let card = self.card.frame(window, cx).map(|(_, stage)| {
            Dialog::new("news", say("Novedades", "What's new", "Mga bago", "नया क्या है"), stage)
                .heading(Face::TITLE)
                .about(format!("Khipu {RELEASE}"))
                .rise(window.viewport_size().height * FROM)
                .header(
                    Button::icon("close", glyph::CLOSE, lang.strings().banner_close_tip).on_click(cx.listener(|news, _, _, cx| news.seen(cx))),
                )
                .child(div().flex().flex_col().gap(SECTION_GAP).children(items.into_iter().map(|new| item(new, cx))))
                .action(Button::new("great", say("¡Genial!", "Great!", "Ayos!", "बढ़िया!")).accent().on_click(cx.listener(|news, _, _, cx| news.seen(cx))))
                .on_accept(cx.listener(|news, _, _, cx| news.seen(cx)))
        });
        div().children(card)
    }
}

/// One new thing: its icon, what it is and where to start.
fn item(new: Item, cx: &App) -> Div {
    let way = (!new.path.is_empty()).then(|| {
        let steps = new.path.into_iter().enumerate().map(|(i, (icon, name))| {
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .children((i > 0).then(|| Icon::new(glyph::CHEVRON_RIGHT).size(px(10.0)).ink(Ink::Tertiary)))
                .children(icon.map(|icon| Icon::new(icon).size(px(14.0)).ink(Ink::Secondary)))
                .child(Label::new(name).ink(Ink::Secondary))
        });
        div().pt(TIGHT).flex().child(tag(cx).flex_wrap().gap(px(6.0)).children(steps))
    });
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(TIGHT)
        .child(Label::strong(new.title).wrap())
        .child(Label::new(new.line).ink(Ink::Secondary).wrap())
        .children(way);
    let icon = div().flex_none().size(grown(px(32.0), cx)).flex().items_center().justify_center().child(Icon::new(new.icon).size(px(22.0)).ink(Ink::Accent));
    div().flex().items_start().gap(WIDE).child(icon).child(words)
}

#[cfg(test)]
mod tests;
