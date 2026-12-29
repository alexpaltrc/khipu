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

//! What opens beside a date's pill: how the date is written. Four ready-made ways, each shown as it
//! reads right now, and one to build ([`super::blocks`]); and the language of the month, where there is
//! one to write out. The pills of an expansion's date all share it.
//!
//! A format that blocks cannot show is written as text. It stays as text while somebody is writing it,
//! though what is written so far could be blocks.
//!
//! **Not here:** the formats and what they write (`crate::yaml::presets`, `crate::datefmt`).

use gpui::{App, Context, Div, Entity, FocusHandle, Focusable, Role, Subscription, Toggled, Window, div, prelude::*, px};
use khipu_kit::keys::{self, Down, Up, focus_ring};
use khipu_kit::metrics::{CHECKBOX, GAP, RADIUS, TIGHT, WIDE, grown};
use khipu_kit::motion::{BOUNCE, LEAVE, Spring};
use khipu_kit::{Editor as Field, Face, FieldEvent, Glide, Ink, Label, Look, Segmented, TextField, Theme, ground};

use super::blocks::Blocks;
use super::{draft, edit, flow};
use crate::app::draft::DateChoice;
use crate::datefmt;
use crate::i18n::{Lang, Strings};
use crate::screens::Khipu;
use crate::yaml::presets::DatePreset;

/// The ways to write it, in the order they are seen. The last is built.
const WAYS: usize = DatePreset::ALL.len() + 1;
/// In the order of the switch, each in its own name.
const LANGS: [(Lang, &str); 4] = [(Lang::En, "English"), (Lang::Es, "Español"), (Lang::Fil, "Filipino"), (Lang::Hi, "हिन्दी")];

pub struct Date {
    khipu: Khipu,
    focus: FocusHandle,
    glide: Glide,
    /// How much of each way's mark there is.
    marks: [Spring; WAYS],
    format: Entity<Field>,
    blocks: Entity<Blocks>,
    _watching: [Subscription; 3],
}

fn way(preset: Option<DatePreset>) -> usize {
    DatePreset::ALL.iter().position(|way| Some(*way) == preset).unwrap_or(WAYS - 1)
}

impl Date {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let date = draft(khipu, cx).map(|draft| draft.date.clone()).unwrap_or_default();
        let format = cx.new(|cx| Field::line(window, cx).with_text(&date.custom_format));
        let chosen = way(date.preset);
        let blocks = cx.new(|cx| Blocks::new(khipu, cx));
        Self {
            _watching: [
                khipu.watch(cx),
                cx.observe(&blocks, |_, _, cx| cx.notify()),
                cx.subscribe(&format, |this, field, event, cx| {
                    if *event == FieldEvent::Changed {
                        let text = field.read(cx).text().to_owned();
                        edit(&this.khipu, cx, |draft| draft.date.custom_format = text);
                    }
                }),
            ],
            khipu: khipu.clone(),
            focus: cx.focus_handle(),
            glide: Glide::default(),
            marks: std::array::from_fn(|i| Spring::phase(f32::from(i == chosen))),
            format,
            blocks,
        }
    }

    fn choose(&mut self, way: usize, cx: &mut Context<Self>) {
        edit(&self.khipu, cx, |draft| draft.date.choose(DatePreset::ALL.get(way).copied()));
    }

    fn ways(&mut self, date: &DateChoice, t: &'static Strings, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Theme::of(cx).palette;
        let chosen = way(date.preset);
        let keyed = keys::is_keyed(&self.focus, window);
        let row = Face::BODY.line_height(cx) + px(12.0);
        let mut cells = Vec::with_capacity(WAYS * 2);
        let mut lines = Vec::with_capacity(WAYS);
        for (i, mark) in self.marks.iter_mut().enumerate() {
            let here = i == chosen;
            mark.to(f32::from(here), if here { BOUNCE } else { LEAVE });
            let share = mark.frame(window, cx);
            let (name, sample) = match DatePreset::ALL.get(i) {
                Some(preset) => (preset.label(t), preset.sample(date.month_lang)),
                None => (t.preset_custom, if here { date.custom_sample() } else { String::new() }),
            };
            let lit = self.glide.lit(i, cx);
            let named = ground::on(lit, || {
                let p = Theme::of(cx).palette;
                let dot = div().flex_none().size(px(8.0) * share.max(0.0)).rounded_full().bg(p.on_accent);
                let circle = div()
                    .absolute()
                    .left(GAP)
                    .top((row - CHECKBOX) / 2.0)
                    .size(CHECKBOX)
                    .rounded_full()
                    .bg(p.melt(p.control, p.accent_fill, share.clamp(0.0, 1.0)))
                    .border_1()
                    .border_color(p.melt(p.stroke, p.accent_fill, share.clamp(0.0, 1.0)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(dot);
                div().py(px(6.0)).relative().pl(GAP + CHECKBOX + GAP).text_color(p.text).child(circle).child(Label::new(name).silent())
            });
            let sampled = Label::code(sample.clone()).silent().ink(Ink::Secondary).truncate();
            cells.push(named);
            cells.push(ground::on(lit, || div().py(px(6.0)).pl(px(30.0)).pr(GAP).min_w_0().child(sampled)));
            // Across both columns, over what it says.
            let line = div()
                .absolute()
                .left_0()
                .right_0()
                .top(row * i as f32)
                .h(row)
                .child(self.glide.target(i))
                .id(("way", i))
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_description(sample)
                .aria_toggled(if here { Toggled::True } else { Toggled::False })
                .aria_position_in_set(i + 1)
                .aria_size_of_set(WAYS)
                .when(here && self.focus.is_focused(window), |el| el.aria_active_descendant())
                .children((here && keyed).then(|| focus_ring(RADIUS, cx)))
                .on_click(cx.listener(move |this, _, _, cx| this.choose(i, cx)));
            lines.push(line);
        }
        let grid = div().relative().grid().grid_cols_max_content(2).items_baseline().children(cells).children(lines);
        div()
            .id("ways")
            .key_context("Choices")
            .role(Role::RadioGroup)
            .aria_label(crate::app::words::in_lang(self.khipu.model.read(cx).settings.lang, "Fecha", "Date", "Petsa", "तारीख़"))
            .track_focus(&self.focus.clone().tab_stop(true))
            .on_action(cx.listener(move |this, _: &Up, _, cx| this.choose((chosen + WAYS - 1) % WAYS, cx)))
            .on_action(cx.listener(move |this, _: &Down, _, cx| this.choose((chosen + 1) % WAYS, cx)))
            .child(self.glide.under(Look::controls(&p), grid))
    }

    fn month(&self, date: &DateChoice, t: &'static Strings, cx: &mut Context<Self>) -> Div {
        let chosen = LANGS.iter().position(|(lang, _)| *lang == date.month_lang);
        let langs = Segmented::new("month-language", t.month_language_label, LANGS.map(|(_, name)| name), chosen).on_change(cx.listener(
            |this, lang: &usize, _, cx| {
                edit(&this.khipu, cx, |draft| draft.date.month_lang = LANGS[*lang].0);
            },
        ));
        div()
            .flex()
            .flex_col()
            .gap(GAP)
            .child(Label::strong(t.month_language_label).ink(Ink::Secondary).silent())
            .child(langs)
            .child(flow().child(Label::caption(t.month_language_hint).ink(Ink::Tertiary).wrap()))
    }

    /// What there is to do for a format of one's own.
    fn build(&mut self, date: &DateChoice, t: &'static Strings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let written = self.format.focus_handle(cx).is_focused(window);
        let month = datefmt::needs_locale(&date.custom_format).then(|| self.month(date, t, cx));
        let part = div().flex().flex_col().gap(WIDE);
        if date.blocks().is_some() && !written {
            // Emptied by going to a ready-made way and back, or built from blocks since.
            let format = date.custom_format.clone();
            if self.format.read(cx).text() != format {
                self.format.update(cx, |field, cx| field.set_text(&format, cx));
            }
            let (row, pieces) = self.blocks.update(cx, |blocks, cx| (blocks.row(t, window, cx), blocks.pieces(t, window, cx)));
            return part.child(flow().child(row)).children(month).child(flow().child(pieces));
        }
        part.child(flow().child(Label::new(t.blocks_advanced).ink(Ink::Secondary).wrap()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(TIGHT)
                    .child(Label::new(t.format_label).silent())
                    .child(div().w(grown(px(220.0), cx)).child(TextField::new(&self.format, t.format_label).code())),
            )
            .children(month)
    }
}

impl Focusable for Date {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Date {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(date) = draft(&self.khipu, cx).map(|draft| draft.date.clone()) else { return div() };
        let t = self.khipu.model.read(cx).t();
        let more = match date.preset {
            None => Some(self.build(&date, t, window, cx)),
            Some(preset) => datefmt::needs_locale(preset.format()).then(|| self.month(&date, t, cx)),
        };
        div()
            .flex()
            .flex_col()
            .gap(WIDE)
            .child(self.ways(&date, t, window, cx))
            // Under the words of what it belongs to.
            .children(more.map(|more| more.pl(GAP + CHECKBOX + GAP)))
    }
}
