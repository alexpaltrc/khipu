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

//! «No expandir en»: the programs where Khipu keeps quiet, each with its cross, and the ones that are
//! open to choose from. Those are looked for once, as the menu opens, and forgotten with it.
//!
//! **Not here:** which windows are programs, and what keeping quiet is (`crate::exclusions`).

use gpui::{Context, FocusHandle, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::{CARD_X, GAP, control_height, grown};
use khipu_kit::motion::{LEAVE, SETTLE, Spring, span};
use khipu_kit::{Button, CardRow, Icon, Ink, Item, Label, Place, Popup, Unfold, glyph};

use crate::app::words;
use crate::exclusions::ExcludedApp;
use crate::screens::Khipu;

const MENU: gpui::Pixels = px(300.0);
const LONGEST: gpui::Pixels = px(320.0);
/// Under the last of them: with the air of its own line, what every row of a card has.
const FOOT: gpui::Pixels = px(7.0);

pub struct Programs {
    khipu: Khipu,
    menu: Popup,
    add: FocusHandle,
    open: Vec<ExcludedApp>,
    lines: Vec<Listed>,
    _watching: Subscription,
}

/// One on the list. Taken off, it stays until its line has closed.
struct Listed {
    app: ExcludedApp,
    /// How much of its line there is.
    share: Spring,
    cross: FocusHandle,
}

impl Programs {
    pub fn new(khipu: &Khipu, cx: &mut Context<Self>) -> Self {
        let mut programs = Self {
            khipu: khipu.clone(),
            menu: Popup::new(cx),
            add: cx.focus_handle(),
            open: Vec::new(),
            lines: Vec::new(),
            _watching: cx.observe(&khipu.model, |programs, _, cx| programs.follow(cx)),
        };
        programs.follow(cx);
        programs.lines.iter_mut().for_each(|line| line.share.jump(1.0));
        programs
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let listed = self.khipu.model.read(cx).settings.excluded_apps.clone();
        for line in &mut self.lines {
            if listed.contains(&line.app) { line.share.to(1.0, SETTLE) } else { line.share.to(0.0, LEAVE) }
        }
        for app in listed {
            if !self.lines.iter().any(|line| line.app == app) {
                let mut share = Spring::phase(0.0);
                share.to(1.0, SETTLE);
                self.lines.push(Listed { app, share, cross: cx.focus_handle() });
            }
        }
        self.lines.sort_by_key(|line| line.app.name.to_lowercase());
        cx.notify();
    }

    /// Takes it off, and leaves the keyboard on the next one, or on what there is.
    fn remove(&mut self, exe: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.khipu.change(cx, |model| model.include_app(exe));
        let at = self.lines.iter().position(|line| line.app.exe == exe).unwrap_or(0);
        let (before, after) = self.lines.split_at(at);
        let next = after.iter().skip(1).chain(before.iter().rev()).find(|line| line.share.target() > 0.0);
        window.focus(next.map_or(&self.add, |line| &line.cross), cx);
    }

    /// Opens the menu on these.
    pub(super) fn offer(&mut self, open: Vec<ExcludedApp>, window: &mut Window, cx: &mut Context<Self>) {
        self.open = open;
        self.menu.open(window, cx);
    }

    fn line(&self, Listed { app, cross, .. }: &Listed, share: f32, cx: &Context<Self>) -> Unfold {
        let remove = words::text(self.khipu.model.read(cx), "Quitar", "Remove", "Alisin", "हटाएँ");
        let exe = app.exe.clone();
        let cross = Button::icon("remove", glyph::CLOSE, format!("{remove}: {}", app.name))
            .tip(remove)
            .focus(cross)
            .on_click(cx.listener(move |programs, _, window, cx| programs.remove(&exe, window, cx)));
        let names = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_baseline()
            .gap(GAP)
            .child(div().min_w_0().child(Label::new(app.name.clone()).truncate().spoken("name")))
            .child(div().flex_1().min_w_0().child(Label::caption(app.exe.clone()).ink(Ink::Secondary).truncate()));
        let line = div().h(control_height(cx)).flex().items_center().gap(GAP).opacity(span(share, 0.55, 1.0)).child(names).child(cross);
        Unfold::new(app.exe.clone(), share).child(line)
    }
}

impl Render for Programs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shares: Vec<f32> = self.lines.iter_mut().map(|line| line.share.frame(window, cx).max(0.0)).collect();
        let foot = FOOT * shares.iter().copied().fold(0.0, f32::max).min(1.0);
        let lines: Vec<_> = self.lines.iter().zip(shares).map(|(line, share)| self.line(line, share, cx)).collect();
        self.lines.retain(|line| line.share.target() > 0.0 || !line.share.at_rest());

        let model = self.khipu.model.read(cx);
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);
        let title = text("No expandir en", "Don't expand in", "Huwag mag-expand sa", "इनमें विस्तार न करें");
        let about = text(
            "Programas donde tus expansiones no se activan. Un navegador cuenta entero, con todas sus páginas.",
            "Programs where your expansions don't work. A browser counts whole, every page in it.",
            "Mga program kung saan hindi gagana ang mga expansion mo. Buo ang browser, kasama ang lahat ng page nito.",
            "वे प्रोग्राम जिनमें आपके विस्तार काम नहीं करते। ब्राउज़र पूरा गिना जाता है, उसके सभी पेज समेत।",
        );
        let none = text("No hay otros programas abiertos", "No other programs are open", "Walang ibang bukas na program", "कोई अन्य प्रोग्राम खुला नहीं है");
        let add = Button::new("add", text("Añadir", "Add", "Magdagdag", "जोड़ें"))
            .focus(&self.add)
            .subtle()
            .leading(Icon::new(glyph::ADD))
            .trailing(Icon::new(glyph::CHEVRON_DOWN).size(px(12.0)).ink(Ink::Secondary))
            .expanded(self.menu.is_open(cx))
            .on_click(cx.listener(|programs, _, window, cx| {
                let open = programs.khipu.model.read(cx).open_apps();
                programs.offer(open, window, cx);
            }));
        let (open, khipu) = (self.open.clone(), self.khipu.clone());
        let menu = self.menu.menu(Place::below().end().width(MENU), window, cx, move |menu, _, cx| {
            let menu = menu.named(title);
            if open.is_empty() {
                return menu.item(Item::new(none).disabled(true));
            }
            let items = open.into_iter().map(|app| {
                let khipu = khipu.clone();
                Item::new(app.name.clone()).detail(app.exe.clone()).on_pick(move |_, _, cx| khipu.change(cx, |model| model.exclude_app(app.clone())))
            });
            menu.items(items).scrolling(grown(LONGEST, cx))
        });
        let add = div().relative().child(self.menu.anchor(cx)).child(add).children(menu);
        div()
            .child(CardRow::new(title).about(about).control(add))
            .child(div().px(CARD_X).pb(foot).flex().flex_col().children(lines))
    }
}
