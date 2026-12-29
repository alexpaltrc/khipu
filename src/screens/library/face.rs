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

//! How one expansion is drawn: a comfortable row, a compact one or a card. The same drawing is used in
//! its place, on its way to another and in the hand, so nothing changes as it goes from one to the next.
//!
//! **Not here:** what it answers to ([`super::rows`]) and where it is ([`super::plan`]).

use gpui::{AnyElement, App, BoxShadow, Div, Hsla, Pixels, Point, black, div, prelude::*, px, relative};
use khipu_kit::ground::{self, Grounded};
use khipu_kit::metrics::{CARD_X, CARD_Y, GAP, RADIUS, TIGHT, WIDE, grown};
use khipu_kit::{Face, Icon, Ink, Label, Palette, Theme, Tick, Tipped, glyph, mix};

use super::Entry;
use super::plan::{CARD_LINES, Look, Plan};
use crate::app::{AppState, markers, search, words};
use crate::screens::live;

/// The trigger of a compact row: a share of the row, within reason.
const TRIGGER: (f32, f32, f32) = (0.28, 92.0, 210.0);
const MARK: f32 = 14.0;
/// How far from its place a row starts to lose the surface it travels on.
const MELTS: f32 = 10.0;

/// What there is to say of one besides what it says itself.
#[derive(Clone, Default)]
pub struct Dress {
    pub plan: Plan,
    /// What is being looked for, in small letters.
    pub query: String,
    /// Whether it is ticked, while several are being chosen.
    pub ticked: Option<bool>,
    pub selected: bool,
    /// From 0 to 1: it is the current one, it was just saved, the pointer has raised its card.
    pub current: f32,
    pub lit: f32,
    pub raised: f32,
    /// The pointer is on it, or something is about to be let go on it, in a contrast theme.
    pub pointed: bool,
    /// The keyboard is on it, and is what is being used.
    pub keyed: bool,
    /// What the mark of a question means, for its tooltip. None while nothing is to be read.
    pub form_tip: Option<&'static str>,
}

impl Dress {
    /// It covers the line between it and its neighbours.
    pub fn is_filled(&self) -> bool {
        self.selected || self.current > 0.0 || self.lit > 0.0
    }
}

/// Whether all of it is drawn as what is chosen, in a contrast theme. There or not: anything in between
/// would be a colour the user did not choose.
fn is_whole(dress: &Dress) -> bool {
    dress.selected || dress.pointed || [dress.current, dress.raised, dress.lit].iter().any(|share| *share >= 0.5)
}

/// The words Narrator reads.
pub fn spoken(model: &AppState, row: &Entry) -> String {
    let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);
    let spans = markers::pill_spans(&row.preview);
    let mut preview = String::new();
    let mut done = 0;
    for span in spans {
        preview += &row.preview[done..span.start];
        preview += &row.preview[span.start + 2..span.end - 2];
        done = span.end;
    }
    preview += &row.preview[done..];
    let marks = [
        row.favorite.then(|| text("favorita", "starred", "paborito", "पसंदीदा")),
        row.form.then(|| text("con preguntas", "with questions", "may mga tanong", "सवालों के साथ")),
        row.off.then(|| text("apagada", "off", "naka-off", "बंद")),
    ];
    let said = [Some(row.trigger.as_str()), row.name.as_deref(), Some(preview.as_str())];
    said.into_iter().chain(marks).flatten().collect::<Vec<_>>().join(", ")
}

/// Fills the place it is put in.
pub fn face(row: &Entry, dress: &Dress, cx: &App) -> Grounded {
    ground::on(Theme::of(cx).palette.contrast && is_whole(dress), || drawn(row, dress, cx))
}

fn drawn(row: &Entry, dress: &Dress, cx: &App) -> Div {
    let theme = Theme::of(cx);
    let p = theme.palette;
    let grid = dress.plan.look == Look::Grid;
    let face = div()
        .absolute()
        .inset_0()
        .flex()
        .text_color(if row.off { p.disabled } else { p.text })
        .when(grid, |el| {
            let shadow = black().opacity(dress.raised * p.by_depth(22.0, 70.0) / 255.0);
            let shadow = (!p.contrast && dress.raised > 0.0).then(|| BoxShadow::new(px(0.0), px(2.0), shadow).blur_radius(px(8.0)));
            // Whole once it is up: its shadow is under it.
            el.rounded(RADIUS).bg(mix(theme.laid(p.card), p.card, dress.raised)).border_1().border_color(p.hairline).shadow(shadow.into_iter().collect())
        })
        .children(washes(dress, &p));
    match dress.plan.look {
        Look::Comfortable => face
            .items_center()
            .gap(WIDE)
            .px(CARD_X)
            .children(tick(dress))
            .child(div().flex_1().min_w_0().flex().flex_col().gap(TIGHT).child(first_line(row, dress)).child(preview(row, dress, 1, cx))),
        Look::Grid => {
            let line = div().flex().items_center().gap(WIDE).children(tick(dress)).child(first_line(row, dress));
            face.flex_col().gap(GAP).px(CARD_X).py(CARD_Y).child(line).child(preview(row, dress, CARD_LINES, cx))
        }
        Look::Compact => {
            let (share, least, most) = TRIGGER;
            let trigger = (dress.plan.size.width * share).clamp(grown(px(least), cx), grown(px(most), cx));
            let words = div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_baseline()
                .gap(GAP)
                .children(name(row, dress).map(|name| div().flex_none().max_w(relative(0.5)).flex().child(name)))
                .child(div().flex_1().min_w_0().flex().child(preview(row, dress, 1, cx)));
            face.items_center()
                .gap(WIDE)
                .px(CARD_X)
                .children(tick(dress))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_baseline()
                        .gap(WIDE)
                        .child(div().flex_none().w(trigger).flex().child(self::trigger(row, dress)))
                        .child(words),
                )
                .children(marks(row, dress))
        }
    }
}

/// What it floats on where it is not in its place: `share` of it, so that it can melt into the list.
pub fn surface(share: f32, cx: &App) -> Div {
    let p = Theme::of(cx).palette;
    let shadow = p.popup_shadow().into_iter().map(|shadow| BoxShadow { color: shadow.color.opacity(share), ..shadow }).collect();
    let share = if p.contrast { share.ceil() } else { share };
    div().absolute().inset_0().rounded(RADIUS).bg(p.card.opacity(share)).border_1().border_color(p.hairline.opacity(share)).shadow(shadow)
}

/// How much surface there is under a row on its way to its place. It melts at the very end, when there
/// is no other row left under its words.
pub fn lifted(at: Point<Pixels>, place: Point<Pixels>) -> f32 {
    ((at - place).magnitude() as f32 / MELTS).min(1.0)
}

/// Something in the accent over the whole of a row: it was just saved, or it takes what is let go on it.
pub fn accent_wash(share: f32, edge: bool, p: &Palette) -> Div {
    let wash = div().absolute().inset_0().rounded(RADIUS);
    if p.contrast {
        return wash.when(share >= 0.5, |el| el.border_2().border_color(p.accent_fill));
    }
    wash.bg(p.accent.opacity(share * p.by_depth(0.11, 0.20))).when(edge, |el| el.border_1().border_color(p.accent.opacity(0.6 * share)))
}

fn washes(dress: &Dress, p: &Palette) -> Vec<Div> {
    let layer = || div().absolute().inset_0().rounded(RADIUS);
    let wash = |color: Hsla, share: f32| layer().bg(color.opacity(share));
    let grid = dress.plan.look == Look::Grid;
    let mut washes = Vec::new();
    if p.contrast {
        // On its ground already.
        if is_whole(dress) {
            washes.push(layer().bg(p.window));
        }
    } else {
        if grid && dress.raised > 0.0 {
            washes.push(wash(p.hover, dress.raised));
        }
        let chosen = if dress.selected { 1.0 } else { dress.current };
        if chosen > 0.0 {
            washes.push(wash(p.selected, chosen));
        }
        if dress.lit > 0.0 {
            washes.push(accent_wash(dress.lit, false, p));
        }
    }
    if dress.keyed {
        // It says all that the mark says.
        washes.push(layer().border_2().border_color(p.text));
    } else if dress.current > 0.0 && !(grid && p.contrast) {
        washes.push(if grid {
            layer().inset(px(-1.0)).border_2().border_color(p.melt(p.accent.opacity(0.0), p.accent, dress.current))
        } else {
            // It grows from its middle.
            let bar = div().w(px(3.0)).h(px(16.0 * dress.current)).rounded_full().bg(p.accent);
            div().absolute().left(px(2.0)).top_0().bottom_0().flex().items_center().child(bar)
        });
    }
    washes
}

fn tick(dress: &Dress) -> Option<Tick> {
    dress.ticked.map(|on| Tick::new("tick", on))
}

fn name(row: &Entry, dress: &Dress) -> Option<Label> {
    let name = row.name.as_ref()?;
    Some(Label::strong(name).silent().truncate().marked(search::find_ignoring_case(name, &dress.query)))
}

fn trigger(row: &Entry, dress: &Dress) -> Label {
    let found = search::find_ignoring_case(&row.trigger, &dress.query);
    // It is in the accent already: the rest of it steps back for what was found.
    let ink = match (row.off, found.is_empty()) {
        (true, _) => Ink::Disabled,
        (_, true) => Ink::Accent,
        _ => Ink::Secondary,
    };
    Label::code(&row.trigger).silent().ink(ink).truncate().marked(found).whole("trigger")
}

/// The name and, at the other end, the trigger. Without a name the trigger takes its place.
fn first_line(row: &Entry, dress: &Dress) -> Div {
    let line = div().flex_1().min_w_0().flex().items_baseline().gap(WIDE);
    let start = |label: AnyElement| div().flex_1().min_w_0().flex().child(label);
    match name(row, dress) {
        Some(name) => {
            let trigger = div().max_w((dress.plan.size.width - CARD_X * 2.0) * 0.45).flex().child(trigger(row, dress));
            let end = div().flex_none().flex().items_baseline().gap(GAP).children(marks(row, dress)).child(trigger);
            line.child(start(name.into_any_element())).child(end)
        }
        None => line.child(start(trigger(row, dress).into_any_element())).children(marks(row, dress)),
    }
}

/// It asks something before it writes; it is a favourite.
fn marks(row: &Entry, dress: &Dress) -> Option<Div> {
    let form = row.form.then(|| {
        let mark = Icon::new(glyph::RENAME).size(px(MARK)).ink(if row.off { Ink::Disabled } else { Ink::Secondary });
        match dress.form_tip {
            Some(tip) => Tipped::new("form", tip).child(mark).into_any_element(),
            None => mark.into_any_element(),
        }
    });
    let star = row.favorite.then(|| Icon::new(glyph::STAR_FILLED).size(px(MARK)).ink(if row.off { Ink::Disabled } else { Ink::Accent }));
    (row.form || row.favorite).then(|| div().flex_none().self_center().flex().items_center().gap(GAP).children(form).children(star))
}

fn preview(row: &Entry, dress: &Dress, lines: usize, cx: &App) -> AnyElement {
    let ink = if row.off { Ink::Disabled } else { Ink::Secondary };
    let found = search::find_ignoring_case(&row.preview, &dress.query);
    if row.live {
        let ink = if row.off { Ink::Disabled } else { Ink::Accent };
        let words = Label::new(&row.preview).silent().truncate().whole("preview");
        return div().min_w_0().flex().h(Face::BODY.line_height(cx)).child(live(words, ink, found, cx)).into_any_element();
    }
    let label = Label::new(&row.preview).silent().ink(ink).pills(markers::pill_spans(&row.preview)).marked(found).whole("preview");
    if lines == 1 { label.truncate() } else { label.lines(lines) }.into_any_element()
}
