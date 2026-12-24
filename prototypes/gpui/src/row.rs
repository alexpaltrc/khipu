//! One expansion in the list: its name and trigger on one line, what it writes on the next, or all
//! of it on one line in the compact view.

use gpui::{AnyElement, Window, div, prelude::*, px};
use khipu_i18n::Lang;

use crate::demo::{Body, Expansion};
use crate::main_view::say;
use crate::palette::Palette;
use crate::type_scale::{BODY, CODE, STRONG, icon};
use crate::words::Words;

pub const TALL: f32 = 68.0;
pub const SHORT: f32 = 35.0;
const PAD: f32 = 14.0;

const STAR: &str = "\u{E735}";
const ASKS: &str = "\u{E8AC}";
const CLOCK: &str = "\u{E121}";

/// How a row is being shown.
pub struct Shown<'a> {
    pub needle: &'a str,
    pub compact: bool,
    pub width: f32,
    pub lang: Lang,
}

pub fn row(e: &Expansion, shown: &Shown, p: &Palette, window: &Window) -> AnyElement {
    let (text, second, accent) =
        if e.off { (p.disabled, p.disabled, p.disabled) } else { (p.text, p.secondary, p.accent) };
    let marks = usize::from(e.favorite) + usize::from(e.asks());
    let mark = |glyph: &'static str, ink, tall: f32| icon(14.0).line(tall, window).text_color(ink).child(glyph);
    let trigger = |most: f32, tall: f32, beside: bool| {
        let words = Words::new(e.trigger.to_string(), CODE, tall, accent).found(shown.needle, p.text);
        let words = if beside { words.on_baseline_of(STRONG) } else { words };
        words.hug(px(most), window)
    };

    if shown.compact {
        let column = (shown.width * 0.28).clamp(92.0, 210.0);
        return div()
            .h(px(SHORT))
            .px(px(PAD))
            .flex()
            .items_center()
            .child(div().w(px(column)).flex_none().child(trigger(column - 12.0, 20.0, true)))
            .when_some(e.name.as_ref(), |el, name| {
                let most = (shown.width - column) * 0.5;
                el.child(Words::new(name.to_string(), STRONG, 20.0, text).found(shown.needle, p.accent).hug(px(most), window))
                    .child(div().w(px(8.0)).flex_none())
            })
            .child(div().flex_1().min_w_0().child(what_it_writes(e, second, shown, p, window)))
            .when(e.asks(), |el| el.child(mark(ASKS, second, 20.0).ml(px(12.0))))
            .when(e.favorite, |el| el.child(mark(STAR, accent, 20.0).ml(px(12.0))))
            .into_any_element();
    }

    let inner = shown.width - PAD * 2.0;
    let most = inner * 0.45 - marks as f32 * 22.0;
    let first = div().h(px(20.0)).flex().items_center();
    let first = match &e.name {
        Some(name) => first
            .child(div().flex_1().min_w_0().child(Words::new(name.to_string(), STRONG, 20.0, text).found(shown.needle, p.accent)))
            .child(div().w(px(12.0)).flex_none()),
        None => first.child(trigger(most, 20.0, false)).child(div().flex_1()),
    };
    let first = first
        .when(e.asks(), |el| el.child(mark(ASKS, second, 20.0).ml(px(8.0))))
        .when(e.favorite, |el| el.child(mark(STAR, accent, 20.0).ml(px(8.0))))
        .when(e.name.is_some(), |el| el.child(div().w(px(8.0)).flex_none()).child(trigger(most, 20.0, true)));
    div()
        .h(px(TALL))
        .px(px(PAD))
        .pt(px(12.0))
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(first)
        .child(what_it_writes(e, second, shown, p, window))
        .into_any_element()
}

/// The text on one line, or the date as it would be written now.
fn what_it_writes(e: &Expansion, ink: gpui::Hsla, shown: &Shown, p: &Palette, window: &Window) -> AnyElement {
    let (on, pill) = if e.off { (p.disabled, p.disabled.opacity(0.16)) } else { (p.accent, p.pill()) };
    match &e.body {
        Body::Text(text) => {
            let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
            Words::new(flat, BODY, 20.0, ink).questions(on, pill).found(shown.needle, p.accent).into_any_element()
        }
        Body::Date(format) => div()
            .h(px(20.0))
            .flex()
            .items_center()
            .child(
                div()
                    .h(px(18.0))
                    .rounded_full()
                    .bg(pill)
                    .pl(px(8.0))
                    .pr(px(9.0))
                    .flex()
                    .gap(px(5.0))
                    .text_color(on)
                    .child(icon(12.0).line(18.0, window).child(CLOCK))
                    .child(BODY.line(18.0, window).child(date(format, shown.lang))),
            )
            .into_any_element(),
    }
}

/// What a screen reader says for a row: its trigger, its name, what it writes, and what is
/// particular about it.
pub fn said(e: &Expansion, lang: Lang) -> String {
    let mut said = vec![e.trigger.to_string()];
    said.extend(e.name.as_ref().map(ToString::to_string));
    said.push(match &e.body {
        Body::Text(text) => text.split_whitespace().take(40).collect::<Vec<_>>().join(" "),
        Body::Date(format) => date(format, lang),
    });
    if e.favorite {
        said.push(say(lang, "favorita", "starred", "paborito", "पसंदीदा").into());
    }
    if e.asks() {
        said.push(say(lang, "con preguntas", "with questions", "may mga tanong", "सवालों के साथ").into());
    }
    if e.off {
        said.push(say(lang, "apagada", "off", "naka-off", "बंद").into());
    }
    said.join(", ")
}

pub fn date(format: &str, lang: Lang) -> String {
    khipu_datefmt::sample(format, None, lang)
}
