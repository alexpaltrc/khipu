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

//! Ajustes, a dialog over whatever is behind it: open while `AppState::settings_open`.
//!
//! The theme and the language are two icons beside the cross. Under them, a card for each thing it is
//! about, with a row for each setting: its name, one quiet line and its control. Every change is kept
//! as it is made. What makes it up is made as it opens and goes when it closes, so nothing half
//! written waits for the next time; only a question that is due keeps it open, once.
//!
//! What is said while it is open is said at its foot, by the island's own pill ([`Island::in_settings`]), and the question about a new prefix is
//! asked over it ([`question`]).
//!
//! **Not here:** starting with Windows and the starred ones first, on purpose: Windows has its own
//! switch for the one, and the other is always so. Nor which folders are exported or imported, nor the
//! review of the library ([`super::transfer`]).

mod look;
mod prefix;
mod programs;
pub mod question;
mod shortcut;
#[cfg(test)]
mod tests;

use gpui::{App, ClickEvent, Context, Empty, Entity, Pixels, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::{CARD_X, CARD_Y, GAP, TIGHT};
use khipu_kit::{Button, Card, CardRow, Dialog, Ink, Label, Modal, glyph};

use crate::app::{BannerKind, words};
use crate::install;
use crate::screens::{Khipu, island::Island, keys, trial::Trial};

/// The widest the dialog is: a row of prefixes and the box of the shortcut fit beside their words.
const WIDTH: Pixels = px(528.0);
/// Between one card and the name of the next.
const APART: Pixels = px(20.0);

/// What is in it while it is open.
struct Parts {
    look: Entity<look::Look>,
    prefix: Entity<prefix::Prefix>,
    programs: Entity<programs::Programs>,
    trial: Entity<Trial>,
    shortcut: Entity<shortcut::ShortcutBox>,
    said: Entity<Island>,
}

pub struct Settings {
    khipu: Khipu,
    dialog: Modal<Parts>,
    question: Entity<question::Question>,
    _watching: Subscription,
}

impl Settings {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut settings = Self {
            khipu: khipu.clone(),
            dialog: Modal::default(),
            question: cx.new(|cx| question::Question::new(khipu, window, cx)),
            _watching: cx.observe_in(&khipu.model, window, |settings, _, window, cx| settings.follow(window, cx)),
        };
        settings.follow(window, cx);
        settings
    }

    /// Opens or closes with the model.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.khipu.model.read(cx).settings_open;
        if open && !self.dialog.is_open() {
            let khipu = &self.khipu;
            let parts = Parts {
                look: cx.new(|cx| look::Look::new(khipu, window, cx)),
                prefix: cx.new(|cx| prefix::Prefix::new(khipu, window, cx)),
                programs: cx.new(|cx| programs::Programs::new(khipu, cx)),
                trial: cx.new(|cx| Trial::new(khipu, false, window, cx)),
                shortcut: cx.new(|cx| shortcut::ShortcutBox::new(khipu, window, cx)),
                said: cx.new(|cx| Island::in_settings(khipu, window, cx)),
            };
            let look = parts.look.clone();
            self.dialog.open(parts, window, cx);
            // It has something to point out, and takes the keyboard for it.
            look.update(cx, |look, cx| look.follow(window, cx));
        } else if !open {
            self.dialog.close(window, cx);
        }
        cx.notify();
    }

    /// Closes it, unless what was done to the prefix still has to be asked about, or could not be.
    fn close(&mut self, cx: &mut Context<Self>) {
        let asked = self.dialog.content().is_some_and(|parts| parts.prefix.clone().update(cx, |prefix, cx| prefix.ask(cx)));
        let model = self.khipu.model.read(cx);
        let said = model.prefix_rename.is_some() || model.note(true).is_some_and(|note| note.kind == BannerKind::Error);
        if !(asked && said) {
            self.khipu.change(cx, |model| model.close_settings());
        }
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Nothing is asked with Ajustes closed.
        let Some((parts, stage)) = self.dialog.frame(window, cx) else { return Empty.into_any_element() };
        let model = self.khipu.model.read(cx);
        let t = model.t();
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);

        let trial = div().px(CARD_X).py(CARD_Y).child(parts.trial.clone());
        let typing = Card::new(text("Al escribir", "While you type", "Habang nagta-type", "टाइप करते समय"))
            .child(parts.prefix.clone())
            .child(parts.programs.clone())
            .child(trial);
        let search = model.hotkey.is_some().then(|| Card::new(text("Barra rápida", "Quick bar", "Quick bar", "क्विक बार")).child(parts.shortcut.clone()));

        let run = |f: fn(&mut crate::app::AppState)| {
            let khipu = self.khipu.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| khipu.change(cx, f)
        };
        let export = Button::new("export", text("Exportar", "Export", "I-export", "निर्यात")).on_click(run(|model| model.export_expansions()));
        let import = Button::new("import", text("Importar", "Import", "I-import", "आयात")).on_click(run(|model| model.import_expansions()));
        let mut about = text(
            "Guárdalas en un archivo, o trae las de otra computadora.",
            "Save them to a file, or bring in the ones from another computer.",
            "I-save sa isang file, o kunin ang mula sa ibang computer.",
            "इन्हें फ़ाइल में सहेजें, या दूसरे कंप्यूटर से लाएँ।",
        )
        .to_owned();
        // The portable copy keeps them in its own folder, and there is nothing to uninstall.
        if model.installed {
            about.push(' ');
            about.push_str(text(
                "Si desinstalas Khipu, se borran tus expansiones. Expórtalas antes.",
                "If you uninstall Khipu, your expansions are deleted. Export them first.",
                "Kapag in-uninstall mo ang Khipu, mabubura ang mga expansion mo. I-export muna ang mga ito.",
                "Khipu को अनइंस्टॉल करने पर आपके विस्तार मिट जाते हैं। पहले उन्हें निर्यात करें।",
            ));
        }
        let transfer = CardRow::new(t.transfer_section)
            .about(about)
            .control(div().flex().gap(GAP).child(export).child(import));
        let review = (!model.library_issues.is_empty()).then(|| {
            let review = Button::new("review", text("Revisar", "Review", "Suriin", "देखें"));
            CardRow::new(t.upgrade_review).control(review.on_click(run(|model| model.review_open = true)))
        });
        let yours = Card::new(text("Tus expansiones", "Your expansions", "Ang iyong mga expansion", "आपके विस्तार")).child(transfer).children(review);

        let logs = CardRow::new(text("Registros", "Logs", "Mga log", "लॉग"))
            .about(text(
                "Si algo falla, guárdalos en un archivo y envíalo a quien te ayuda.",
                "If something goes wrong, save them to a file and send it to whoever is helping you.",
                "Kung may mali, i-save sa isang file at ipadala sa tumutulong sa iyo.",
                "कुछ गड़बड़ हो तो इन्हें फ़ाइल में सहेजें और उसे भेजें जो आपकी मदद कर रहा है।",
            ))
            .control(Button::new("logs", text("Guardar", "Save", "I-save", "सहेजें")).on_click(run(|model| model.save_logs())));
        let help = Card::new(text("Ayuda", "Help", "Tulong", "सहायता")).child(logs);

        let foot = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(TIGHT)
            .child(Label::new(install::version_label()).ink(Ink::Secondary))
            .child(Label::caption(t.made_by).ink(Ink::Secondary));
        let page = div().flex().flex_col().gap(APART).child(typing).children(search).child(yours).child(help).child(foot);

        let close = Button::icon("close", glyph::CLOSE, t.banner_close_tip).action(keys::Back);
        let dialog = Dialog::new("settings", t.settings_title, stage)
            .page()
            .width(WIDTH)
            .header(parts.look.clone())
            .header(close.on_click(cx.listener(|settings, _, _, cx| settings.close(cx))))
            .on_dismiss(cx.listener(|settings, _, _, cx| settings.close(cx)))
            .child(page)
            .over(parts.said.clone())
            .into_any_element();
        div().child(dialog).child(self.question.clone()).into_any_element()
    }
}
