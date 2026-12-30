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

//! The shortcut that opens the launcher: a box with the keys, which listens for others when it is
//! pressed, and a button that brings the first ones back.
//!
//! While it listens every key goes to the thread of the shortcut, before Windows or this window see it,
//! so nothing here reads one: it shows what `AppState::shortcut_capture` says is held.
//!
//! **Not here:** which keys can be a shortcut, and taking it (`crate::hotkey`).

use gpui::{Context, CursorStyle, FocusHandle, Role, SharedString, Subscription, Window, div, prelude::*, px};
use khipu_kit::keys::{focus_ring, is_keyed};
use khipu_kit::metrics::{CARD_X, CARD_Y, GAP, RADIUS, WIDE, control_height, grown};
use khipu_kit::motion::{ARRIVE, LEAVE, Presence, Spring};
use khipu_kit::{Button, CardRow, Face, Ink, Label, Theme, Unfold, glyph, ground};

use crate::app::words;
use crate::hotkey;
use crate::i18n::fill;
use crate::screens::Khipu;

/// The box is at least this wide, and as wide as the longest thing it says.
const BOX: gpui::Pixels = px(200.0);

pub struct ShortcutBox {
    khipu: Khipu,
    focus: FocusHandle,
    over: bool,
    listening: Spring,
    /// Another program has the keys that were asked for.
    taken: Presence<SharedString>,
    _watching: [Subscription; 3],
}

impl ShortcutBox {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        Self {
            khipu: khipu.clone(),
            over: false,
            listening: Spring::phase(0.0),
            taken: Presence::default(),
            _watching: [
                khipu.watch(cx),
                // Said in the middle of a frame, when nobody would be told of a change.
                cx.on_blur(&focus, window, |_, window, cx| cx.defer_in(window, |shortcut, _, cx| shortcut.stop(cx))),
                cx.observe_window_activation(window, |shortcut, window, cx| {
                    if !window.is_window_active() {
                        shortcut.stop(cx);
                    }
                }),
            ],
            focus,
        }
    }

    /// Whoever looks elsewhere has changed their mind, and gets their keys back.
    fn stop(&mut self, cx: &mut Context<Self>) {
        if self.khipu.model.read(cx).shortcut_capture.is_some() {
            self.khipu.change(cx, |model| model.cancel_shortcut_capture());
        }
    }
}

impl Render for ShortcutBox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.khipu.model.read(cx);
        let (t, lang) = (model.t(), model.settings.lang);
        let (label, first) = (model.search_shortcut.label(lang), hotkey::DEFAULT);
        let is_first = model.search_shortcut == first;
        let ask = t.launcher_shortcut_prompt;
        let (said, ink) = match model.shortcut_capture {
            None => (label.clone(), Ink::Text),
            Some(0) => (ask.to_owned(), Ink::Tertiary),
            Some(held) => (format!("{}…", hotkey::mods_text(held, lang)), Ink::Text),
        };
        let listens = model.shortcut_capture.is_some();
        match model.shortcut_taken {
            Some(taken) => self.taken.show(fill(t.launcher_shortcut_taken, &[("keys", &taken.label(lang))]).into()),
            None => self.taken.hide(),
        }
        let about = words::text(
            model,
            "Abre la barra rápida desde cualquier programa.",
            "Opens the quick bar from any program.",
            "Binubuksan ang quick bar mula sa kahit anong program.",
            "किसी भी प्रोग्राम से क्विक बार खोलता है।",
        );

        let widest = |text: &str| Face::BODY.width(text, window, cx);
        let width = widest(&label).max(widest(ask)) + WIDE * 2.0;
        self.listening.to(f32::from(listens), if listens { ARRIVE } else { LEAVE });
        let lit = self.listening.frame(window, cx).clamp(0.0, 1.0);
        let p = Theme::of(cx).palette;
        let layer = || div().absolute().inset_0().rounded(RADIUS);
        let surface = if self.over && !listens { p.control_hover } else { p.paper };
        let edge = if p.contrast { p.text } else { p.line_strong };
        let outline = (p.contrast && listens).then(|| layer().border_2().border_color(p.accent_fill));
        let underline = (!p.contrast && lit > 0.0).then(|| layer().border_b_2().border_color(p.accent_fill.opacity(lit)));
        let section = t.launcher_shortcut_section;
        let ring = (is_keyed(&self.focus, window) && !listens).then(|| focus_ring(RADIUS, cx));
        let keys = ground::on(p.contrast && self.over && !listens, || {
            let p = Theme::of(cx).palette;
            let (surface, edge) = if p.contrast { (p.paper, p.text) } else { (surface, edge) };
            div()
                .id("keys")
                .relative()
                .flex_none()
                .w(width.max(grown(BOX, cx)))
                .h(control_height(cx))
                .px(WIDE)
                .flex()
                .items_center()
                .child(layer().bg(surface).border_1().border_color(edge))
                .child(div().relative().min_w_0().child(Label::new(said.clone()).silent().ink(ink).truncate()))
                .children(outline)
                .children(underline)
                .children(ring)
                .key_context("Button")
                .role(Role::Button)
                .aria_label(section)
                .aria_value(said)
                .aria_description(about)
                .track_focus(&self.focus)
                .cursor(CursorStyle::PointingHand)
                .on_hover(cx.listener(|shortcut, over: &bool, _, cx| {
                    shortcut.over = *over;
                    cx.notify();
                }))
                .on_mouse_down_out(cx.listener(|shortcut, _, _, cx| shortcut.stop(cx)))
                .on_click(cx.listener(|shortcut, _, _, cx| shortcut.khipu.change(cx, |model| model.begin_shortcut_capture())))
        });
        let back = Button::icon("reset", glyph::UNDO, fill(t.launcher_shortcut_reset_tip, &[("keys", &first.label(lang))]))
            .disabled(is_first)
            .on_click(cx.listener(move |shortcut, _, _, cx| shortcut.khipu.change(cx, |model| model.set_launcher_shortcut(first))));
        let taken = self.taken.frame(window, cx).map(|(taken, share)| {
            let taken = Label::new(taken.clone()).ink(Ink::Danger).wrap().spoken("taken");
            Unfold::new("taken", share).child(div().px(CARD_X).pb(CARD_Y).opacity(share).child(taken))
        });
        div().child(CardRow::new(section).about(about).control(div().flex().gap(GAP).child(keys).child(back))).children(taken)
    }
}

