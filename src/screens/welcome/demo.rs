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

//! What an expansion is, without having to be read: a page on which a trigger is typed, a beat goes
//! by, and it becomes the text; three examples, one after another. What appears is lit in the accent
//! for a moment, which is the one thing the eye has to follow.
//!
//! With animations off, the same three in a table.
//!
//! **Not here:** the examples (`crate::app::welcome`).

use gpui::{App, Div, Pixels, Stateful, Window, div, prelude::*, px};
use khipu_kit::metrics::{ROW_GAP, SECTION_PAD, WIDE};
use khipu_kit::motion::{ease_out, span};
use khipu_kit::{Face, Ink, Label, Theme, section};

use super::reel::ease_in_out;
use crate::app::welcome::Example;

/// One example, from the empty page until it has gone.
const SCENE: f32 = 4.4;
/// What it waits for the page to have come in.
const ARRIVING: f32 = 0.32;
const IN: f32 = 0.3;
const OUT: f32 = 0.35;
/// The first key, and between each and the next.
const TYPED_FROM: f32 = 0.45;
const KEY: f32 = 0.085;
/// Between the last key and the text.
const BEAT: f32 = 0.45;
const TURN: f32 = 0.22;
/// How long the text stays lit, and by when it no longer is.
const LIT: (f32, f32) = (0.5, 1.5);
const BLINK: f32 = 0.53;
/// Between a caption and what it is of.
const UNDER: Pixels = px(2.0);

/// When each thing of a scene happens, which depends on how long its trigger is.
struct Times {
    typed: f32,
    turns: f32,
}

fn times(example: &Example) -> Times {
    let typed = TYPED_FROM + example.trigger.chars().count() as f32 * KEY;
    Times { typed, turns: typed + BEAT }
}

/// Which example is on, and for how long it has been.
fn scene(clock: f32, examples: &[Example; 3]) -> (&Example, f32) {
    let round = (clock - ARRIVING).max(0.0) % (SCENE * examples.len() as f32);
    let which = ((round / SCENE) as usize).min(examples.len() - 1);
    (&examples[which], round - which as f32 * SCENE)
}

/// How long nothing will move from now on.
pub fn rest(clock: f32, examples: &[Example; 3]) -> Option<f32> {
    if clock < ARRIVING {
        return Some(ARRIVING - clock);
    }
    let (example, s) = scene(clock, examples);
    let Times { typed, turns } = times(example);
    let fades = [(0.0, IN), (TYPED_FROM, TYPED_FROM + IN), (turns, turns + LIT.1), (SCENE - OUT, SCENE)];
    if fades.iter().any(|(from, to)| (*from..*to).contains(&s)) {
        return None;
    }
    let blink = ((s / BLINK).floor() + 1.0) * BLINK;
    let key = TYPED_FROM + (((s - TYPED_FROM) / KEY).floor() + 1.0) * KEY;
    let next = if s < TYPED_FROM {
        blink.min(TYPED_FROM)
    } else if s < typed {
        key
    } else if s < turns {
        blink.min(turns)
    } else {
        blink.min(SCENE - OUT)
    };
    Some((next - s).max(0.001))
}

/// All of it said at once, for whoever does not see it.
fn told(examples: &[Example; 3]) -> String {
    let lines: Vec<String> = examples.iter().map(|example| format!("{} → {}", example.trigger, example.result)).collect();
    lines.join("\n")
}

fn page(examples: &[Example; 3], cx: &App) -> Stateful<Div> {
    section(cx).w_full().id("demo").role(gpui::Role::Image).aria_label(told(examples))
}

/// `heads` are what the trigger and the text are called.
pub fn playing(examples: &[Example; 3], heads: [&'static str; 2], clock: f32, cx: &App) -> Stateful<Div> {
    let p = Theme::of(cx).palette;
    let line = Face::BODY.line_height(cx);
    let head = Face::CAPTION.line_height(cx) + UNDER;
    // An example that starts on the first line has room for its caption over it; the other has it in
    // the blank line before.
    let over = |example: &Example| if example.before.contains('\n') { px(0.0) } else { head };
    // As tall as the tallest, so that nothing round it ever moves.
    let rows = |example: &Example| example.before.matches('\n').count() + example.result.lines().count();
    let tallest = examples.iter().map(|example| over(example) + line * rows(example) as f32).fold(px(0.0), Pixels::max);

    let (example, s) = scene(clock, examples);
    let Times { typed, turns } = times(example);
    let turned = ease_out(span(s, turns, turns + TURN));
    let there = ease_out(span(s, 0.0, IN)).min(1.0 - ease_out(span(s, SCENE - OUT, SCENE)));
    let lit = 1.0 - ease_in_out(span(s, turns + LIT.0, turns + LIT.1));
    let solid = (TYPED_FROM..typed).contains(&s) || clock < ARRIVING || (s / BLINK) as usize % 2 == 0;

    let caret = || {
        let bar = div().absolute().left(px(1.0)).top(px(2.0)).bottom(px(2.0)).w(px(1.5)).when(solid, |el| el.bg(p.text));
        div().flex_none().relative().self_stretch().w(px(0.0)).h(line).child(bar)
    };
    let caption = |word: &'static str, share: f32| {
        div().absolute().bottom_full().left_0().pb(UNDER).opacity(share).child(Label::caption(word).ink(Ink::Secondary).silent())
    };
    // One goes before the other comes: they are in the same place.
    let half = turns + TURN / 2.0;
    let named = ease_out(span(s, TYPED_FROM, TYPED_FROM + IN));
    let written = div().relative().child(caption(heads[0], named * (1.0 - span(s, turns, half)))).child(caption(heads[1], span(s, half, turns + TURN)));
    let written = if s < turns {
        let keys = if s < TYPED_FROM { 0 } else { ((s - TYPED_FROM) / KEY) as usize + 1 };
        let trigger: String = example.trigger.chars().take(keys).collect();
        // With no letter yet there is no baseline to be on, and the line starts where the others do.
        written.flex().items_baseline().when(keys == 0, |el| el.self_start()).child(Label::code(trigger).silent().ink(Ink::Accent)).child(caret())
    } else {
        let (wash, ink) = p.selection();
        let lit = if p.contrast { lit.round() } else { lit };
        let last = example.result.lines().count() - 1;
        written.flex().flex_col().children(example.result.lines().enumerate().map(|(i, words)| {
            let words = div().relative().child(div().absolute().inset_0().mx(px(-2.0)).rounded(px(3.0)).bg(wash.opacity(lit))).child(
                div().relative().opacity(turned).when_some(ink.filter(|_| lit == 1.0), |el, ink| el.text_color(ink)).child(Label::new(words.to_owned()).silent()),
            );
            div().flex().child(words).children((i == last).then(caret))
        }))
    };

    let mut before: Vec<&str> = example.before.split('\n').collect();
    let beside = before.pop().unwrap_or_default();
    let quiet = |words: &str| Label::new(words.to_owned()).silent().ink(Ink::Secondary);
    let page_of = div()
        .h(tallest)
        .pt(over(example))
        .opacity(there)
        .flex()
        .flex_col()
        .children(before.into_iter().map(|words| div().h(line).flex().child(quiet(words))))
        .child(div().flex().items_baseline().min_h(line).children((!beside.is_empty()).then(|| quiet(beside))).child(written));
    page(examples, cx).child(page_of)
}

pub fn still(examples: &[Example; 3], heads: [&'static str; 2], window: &Window, cx: &App) -> Stateful<Div> {
    let widest = examples.iter().map(|example| Face::CODE.width(&example.trigger, window, cx)).max().unwrap_or_default();
    let widest = widest.max(Face::CAPTION.width(heads[0], window, cx));
    let arrow = Face::BODY.width("→", window, cx);
    let head = |word: &'static str| Label::caption(word).silent().ink(Ink::Secondary);
    let heads = div().flex().gap(WIDE).child(div().w(widest).child(head(heads[0]))).child(div().w(arrow)).child(head(heads[1]));
    let rows = examples.iter().map(|example| {
        div()
            .flex()
            .items_baseline()
            .gap(WIDE)
            .child(div().flex_none().w(widest).child(Label::code(example.trigger.clone()).silent().ink(Ink::Accent)))
            .child(div().flex_none().w(arrow).child(Label::new("→").silent().ink(Ink::Secondary)))
            .child(div().flex_1().min_w_0().child(Label::new(example.result.clone()).silent().wrap()))
    });
    page(examples, cx).child(div().flex().flex_col().gap(UNDER).child(heads).child(div().flex().flex_col().gap(ROW_GAP).children(rows))).p(SECTION_PAD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::welcome::examples;
    use crate::i18n::Lang;

    /// It sleeps until the next thing there is to see, and every letter has its moment.
    #[test]
    fn it_wakes_for_every_key_and_every_scene() {
        let examples = examples(Lang::Es, ";");
        let (mut clock, mut woken, mut keys) = (0.0, 0, std::collections::BTreeSet::new());
        while clock < ARRIVING + SCENE * 3.0 {
            let (example, s) = scene(clock, &examples);
            if (TYPED_FROM..times(example).typed).contains(&s) {
                keys.insert((example.trigger.clone(), ((s - TYPED_FROM) / KEY) as usize));
            }
            clock += rest(clock, &examples).map_or(1.0 / 60.0, |wait| wait + 0.001);
            woken += 1;
        }
        assert_eq!(keys.len(), examples.iter().map(|example| example.trigger.chars().count()).sum::<usize>());
        // At sixty a second it would have been drawn 800 times.
        assert!(woken < 560, "{woken}");
    }
}
