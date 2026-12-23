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

//! The text of an expansion, with its questions and its date as pills (see [`super::pills`]): the
//! box, what can be put into it, and the bubble under a pill, which is the only place a question or
//! the date is changed.

use super::dates::date_options;
use super::guess::guessed_question;
use super::pills::{byte_at, highlighted, moved, pills, snapped, whole_markers, Marker, Pill};
use super::*;

pub(super) fn replace_id() -> egui::Id {
    egui::Id::new("editor-replace")
}

/// How long a new pill takes to pop into place, and to fade in as it starts.
const POP_FOR: f32 = 0.45;
const POP_FADE: f32 = 0.08;

/// The markers in the text last frame, with that frame's number, and the pills still popping in
/// with the moment each appeared.
fn pills_seen_key() -> egui::Id {
    egui::Id::new("editor-pills-seen")
}

fn pill_pops_key() -> egui::Id {
    egui::Id::new("editor-pill-pops")
}

/// The pills popping in this frame. A pill pops when the text gains one: put in by a button,
/// pasted, made from a selection, or brought back by undo. Not when one is renamed or moved, where
/// the count stays the same, nor when the editor opens on a text that already has them.
fn pill_pops(ctx: &egui::Context, now: &[Pill]) -> Vec<(Marker, f64)> {
    let time = ctx.input(|i| i.time);
    let frame = ctx.cumulative_frame_nr();
    let current: Vec<Marker> = now.iter().map(|p| p.what.clone()).collect();
    let seen = ctx
        .data(|d| d.get_temp::<(Vec<Marker>, u64)>(pills_seen_key()))
        .filter(|(_, at)| at + 1 >= frame)
        .map(|(seen, _)| seen);
    let mut pops: Vec<(Marker, f64)> = ctx.data(|d| d.get_temp(pill_pops_key())).unwrap_or_default();
    if let Some(seen) = seen.filter(|seen| current.len() > seen.len()) {
        pops.extend(current.iter().filter(|m| !seen.contains(m)).map(|m| (m.clone(), time)));
    }
    pops.retain(|(what, at)| time - at < f64::from(POP_FOR) && current.contains(what));
    ctx.data_mut(|d| {
        d.insert_temp(pills_seen_key(), (current, frame));
        d.insert_temp(pill_pops_key(), pops.clone());
    });
    pops
}

/// How big a popping pill is `t` seconds in: from seven tenths of its size, past it by a few
/// percent, and back, the way a spring lets go.
fn pop_scale(t: f32) -> f32 {
    const OMEGA: f32 = 22.0;
    const DAMPING: f32 = 0.45;
    const FROM: f32 = 0.7;
    let damped = OMEGA * (1.0 - DAMPING * DAMPING).sqrt();
    1.0 - (1.0 - FROM) * (-DAMPING * OMEGA * t).exp() * (damped * t).cos()
}

/// The pill whose bubble is open, and the frame it was opened on: the click that opens it must not
/// also count as a click outside it.
fn bubble_key() -> egui::Id {
    egui::Id::new("editor-bubble")
}

/// The pill being dragged to somewhere else in the text, by the chars it covers.
fn drag_key() -> egui::Id {
    egui::Id::new("editor-drag")
}

/// A blank just made, until its bubble is drawn and its name box takes the caret.
fn naming_key() -> egui::Id {
    egui::Id::new("editor-naming")
}

/// Whether «Preguntar esto» was under the pointer on the last frame. Pressing it takes the
/// focus from the text, and the button has to outlive that press to be clicked.
fn convert_hover_key() -> egui::Id {
    egui::Id::new("editor-convert-hover")
}

/// Whether a pill's bubble is open. It answers its own Esc, which must not also leave the form.
pub(super) fn bubble_is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<(Marker, u64)>(bubble_key())).is_some()
}

/// Lets go of the bubble of the last expansion edited, so the next one opens without it.
pub(super) fn forget_bubble(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<(Marker, u64)>(bubble_key());
        d.remove::<String>(naming_key());
    });
}

/// How wide the bubble is at least: room for a name and its starting value without wrapping.
pub(super) const BUBBLE_MIN_WIDTH: f32 = 280.0;

/// What a new question is called before it is renamed: «Pregunta 1», «Pregunta 2»… Never a name in
/// `taken`, which is every name this editor has seen: one freed by a deleted question still has
/// its answer in the preview and its draft in the name box, and a new question under it read as
/// the old one come back.
fn new_blank_name(state: &AppState, taken: &[String]) -> String {
    let word = studio::text(state, "Pregunta", "Question", "Tanong", "सवाल");
    (1..)
        .map(|n| format!("{word} {n}"))
        .find(|name| !taken.contains(name))
        .unwrap_or_default()
}

/// Puts `what` over `chars` in the text, leaves the caret after it and the focus in the box.
fn put(ctx: &egui::Context, text: &mut String, chars: std::ops::Range<usize>, what: &str) {
    let range = byte_at(text, chars.start)..byte_at(text, chars.end);
    text.replace_range(range, what);
    let mut field = egui::TextEdit::load_state(ctx, replace_id()).unwrap_or_default();
    let after = egui::text::CCursor::new(chars.start + what.chars().count());
    field.cursor.set_char_range(Some(egui::text::CCursorRange::one(after)));
    field.store(ctx, replace_id());
    ctx.memory_mut(|m| m.request_focus(replace_id()));
}

/// The selection the box last had, as chars in order, or where its caret was; the end of the text
/// if it never had one.
fn selection(ctx: &egui::Context, text: &str) -> std::ops::Range<usize> {
    let chars = text.chars().count();
    egui::TextEdit::load_state(ctx, replace_id())
        .and_then(|field| field.cursor.char_range())
        .map_or(chars..chars, |range| {
            let (a, b) = (range.primary.index.0.min(chars), range.secondary.index.0.min(chars));
            a.min(b)..a.max(b)
        })
}

/// Fills an empty box with a short text that asks two questions, one typed and one picked from
/// options, in the interface's language: the quickest way to see what a question is.
fn write_example(ctx: &egui::Context, state: &AppState, edit: &mut EditState, text: &mut String) {
    let lang = state.settings.lang;
    let ask = |es, en, fil, hi| studio::in_lang(lang, es, en, fil, hi);
    let who = ask("¿A quién?", "Who to?", "Para kanino?", "किसे?").to_string();
    let day = ask("¿Qué día?", "Which day?", "Anong araw?", "कौन-सा दिन?").to_string();
    let days: Vec<String> = ask(
        "lunes / martes / miércoles / jueves / viernes",
        "Monday / Tuesday / Wednesday / Thursday / Friday",
        "Lunes / Martes / Miyerkules / Huwebes / Biyernes",
        "सोमवार / मंगलवार / बुधवार / गुरुवार / शुक्रवार",
    )
    .split(" / ")
    .map(String::from)
    .collect();
    let template = ask(
        "Hola {who}, te confirmo nuestra reunión del {day}. ¡Saludos!",
        "Hi {who}, confirming our meeting on {day}. Best!",
        "Hi {who}, kinukumpirma ko ang meeting natin sa {day}. Salamat!",
        "नमस्ते {who}, {day} की हमारी मीटिंग पक्की है। धन्यवाद!",
    );
    let who_marker = edit.new_blank(who.clone());
    let day_marker = edit.new_blank(day.clone());
    *edit.field_mut(&who) = FormField { name: who.clone(), ..Default::default() };
    *edit.field_mut(&day) = FormField { name: day.clone(), kind: FieldKind::Choice, default: days[0].clone(), options: days };
    let written = template.replace("{who}", &who_marker).replace("{day}", &day_marker);
    put(ctx, text, 0..text.chars().count(), &written);
}

/// What a selection turned into a blank is called, and what kind of blank it makes.
///
/// The name is the question the selection plainly answers ([`guessed_question`]), or else its first
/// line, so the pill still reads like the text it replaced until it is renamed. Several lines make a long text; options split by « / » make a list, the
/// first one chosen; anything else is a short text that starts as what was selected. A list is
/// not named after its options, which would read as one more of them: it gets «Pregunta 1» unless
/// they all say what they answer.
fn blank_from(state: &AppState, taken: &[String], picked: &str) -> FormField {
    let options: Vec<String> = picked.split(" / ").map(|o| o.trim().to_string()).collect();
    let is_list = !picked.contains('\n') && options.len() > 1 && options.iter().all(|o| !o.is_empty());
    let first = if is_list { "" } else { picked.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("") };
    let asked: Vec<&str> = if is_list { options.iter().map(String::as_str).collect() } else { vec![picked] };
    let first = guessed_question(&asked, state.settings.lang).unwrap_or(first);
    let cleaned: String = first.chars().filter(|c| !matches!(c, '[' | ']')).take(form::NAME_MAX).collect();
    let base = cleaned.trim();
    let name = if base.is_empty() {
        None
    } else if !taken.iter().any(|n| n == base) {
        Some(base.to_string())
    } else {
        (2..100)
            .map(|n| format!("{base} {n}"))
            .find(|n| n.chars().count() <= form::NAME_MAX && !taken.contains(n))
    };
    let name = name.unwrap_or_else(|| new_blank_name(state, taken));
    if picked.contains('\n') {
        FormField { name, kind: FieldKind::Long, default: picked.to_string(), options: Vec::new() }
    } else if is_list {
        FormField { name, kind: FieldKind::Choice, default: options[0].clone(), options }
    } else {
        FormField { name, kind: FieldKind::Short, default: picked.trim().to_string(), options: Vec::new() }
    }
}

/// Turns the chars in `chars` into a blank and opens its bubble with the name ready to type over.
fn make_blank(ctx: &egui::Context, state: &AppState, edit: &mut EditState, text: &mut String, chars: std::ops::Range<usize>) {
    let picked = text[byte_at(text, chars.start)..byte_at(text, chars.end)].to_string();
    let mut taken = form::names(text);
    taken.extend(edit.fields.iter().map(|f| f.name.clone()));
    let field = if picked.trim().is_empty() {
        FormField { name: new_blank_name(state, &taken), ..Default::default() }
    } else {
        blank_from(state, &taken, &picked)
    };
    let marker = edit.new_blank(field.name.clone());
    let name = field.name.clone();
    *edit.field_mut(&name) = field;
    // An empty selection is a caret: the blank goes in beside it, and takes nothing with it.
    let over = if picked.trim().is_empty() { chars.end..chars.end } else { chars };
    put(ctx, text, over, &marker);
    open_bubble(ctx, Marker::Blank(name.clone()));
    ctx.data_mut(|d| d.insert_temp(naming_key(), name));
}

fn open_bubble(ctx: &egui::Context, what: Marker) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(bubble_key(), (what, frame)));
}

/// The text box with its pills and its right-click menu, the buttons that put a marker in it, and
/// the bubble of the blank, or of the date, being changed.
pub(super) fn text_with_blanks(ui: &mut egui::Ui, state: &AppState, edit: &mut EditState, text: &mut String, is_light: bool) {
    let ctx = ui.ctx().clone();
    // A floor, not a box: the field gets at least this much and grows past it as the text does,
    // with the page scrolling rather than the words being cut off.
    let height = ui.text_style_height(&egui::TextStyle::Body) * TEXT_AREA_ROWS + 16.0;
    let ink = ui.visuals().widgets.inactive.text_color();
    let date = edit.date.name.clone();
    let before = text.clone();
    let before_pills = pills(&before, &date);
    let last = egui::TextEdit::load_state(&ctx, replace_id()).and_then(|field| field.cursor.char_range());
    let from = last.map(|range| range.primary.index.0);
    let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, wrap: f32| {
        ui.painter().layout_job(highlighted(ui, buffer.as_str(), &date, ink, wrap))
    };
    let carrying = ctx.data(|d| d.get_temp::<std::ops::Range<usize>>(drag_key())).is_some();
    let layout = egui::Layout::centered_and_justified(ui.layout().main_dir());
    let mut output = ui
        .allocate_ui_with_layout(egui::vec2(ui.available_width(), height), layout, |ui| {
            controls::multiline_field(text).id(replace_id()).layouter(&mut layouter).interactive(!carrying).show(ui)
        })
        .inner;
    let response = output.response.response.clone();
    controls::say_as(&response, studio::text(state, "Texto", "Text", "Teksto", "टेक्स्ट"));

    // A right click inside the selection keeps it, as in every Windows text box, so the menu it
    // opens acts on it; the box itself would have dropped it for a caret under the pointer.
    let right_press = response.hovered() && ctx.input(|i| i.pointer.secondary_pressed());
    if let (true, Some(last), Some(at)) = (right_press, last, ctx.input(|i| i.pointer.interact_pos())) {
        let (a, b) = (last.primary.index.0, last.secondary.index.0);
        let under = output.galley.cursor_from_pos(at - output.galley_pos).index.0;
        if a != b && (a.min(b)..=a.max(b)).contains(&under) {
            output.state.cursor.set_char_range(Some(last));
            output.state.clone().store(&ctx, replace_id());
        }
    }

    // The galley is this frame's only while nothing below has to change the text it was laid out
    // from; when something does, the pills wait a frame for the new one.
    let mut fresh = true;
    if *text != before {
        let caret = output
            .state
            .cursor
            .char_range()
            .filter(|r| r.primary == r.secondary)
            .map(|r| r.primary.index.0);
        if let Some((kept, caret)) = whole_markers(&before, text, caret, &before_pills) {
            *text = kept;
            let at = egui::text::CCursor::new(caret);
            output.state.cursor.set_char_range(Some(egui::text::CCursorRange::one(at)));
            output.state.clone().store(&ctx, replace_id());
            fresh = false;
        }
    }
    let now = pills(text, &date);
    if let Some(range) = output.state.cursor.char_range() {
        let (primary, secondary) = (range.primary.index.0, range.secondary.index.0);
        let pointer = response.is_pointer_button_down_on() || response.clicked() || response.drag_stopped();
        let (p, s) = snapped(primary, secondary, from.unwrap_or(primary), pointer, &now);
        if (p, s) != (primary, secondary) {
            let range = egui::text::CCursorRange::two(egui::text::CCursor::new(s), egui::text::CCursor::new(p));
            output.state.cursor.set_char_range(Some(range));
            output.state.clone().store(&ctx, replace_id());
            ctx.request_repaint();
        }
    }
    if !fresh {
        ctx.request_repaint();
    }

    let mut open = ctx.data(|d| d.get_temp::<(Marker, u64)>(bubble_key()));
    let mut anchor = None;
    let mut convert = None;
    if fresh {
        let painter = ui.painter_at(output.text_clip_rect);
        let hover = response.hover_pos();
        let accent = crate::app::accent(ui.visuals());
        let mut on_pill = false;
        let pops = pill_pops(&ctx, &now);
        let time = ctx.input(|i| i.time);
        for pill in &now {
            let rects = controls::pill_rects(&output.galley, output.galley_pos, &pill.chars);
            let hovered = hover.is_some_and(|p| rects.iter().any(|r| r.contains(p)));
            if hovered && response.clicked() {
                let opened = (pill.what.clone(), ctx.cumulative_frame_nr());
                ctx.data_mut(|d| d.insert_temp(bubble_key(), opened.clone()));
                open = Some(opened);
            }
            let is_open = open.as_ref().is_some_and(|(what, _)| *what == pill.what);
            if is_open && anchor.is_none() {
                anchor = rects.first().copied();
            }
            on_pill |= hovered;
            let strength = match (is_open || hovered, is_light) {
                (false, true) => 0.14,
                (false, false) => 0.24,
                (true, true) => 0.24,
                (true, false) => 0.36,
            };
            let popped = pops.iter().find(|(what, _)| *what == pill.what).map(|(_, at)| (time - at) as f32);
            for rect in rects {
                let mut rect = rect.shrink2(egui::vec2(0.0, 1.0));
                let mut fill = accent.gamma_multiply(strength);
                if let Some(t) = popped {
                    rect = egui::Rect::from_center_size(rect.center(), rect.size() * pop_scale(t));
                    fill = fill.gamma_multiply((t / POP_FADE).min(1.0));
                }
                painter.rect_filled(rect, rect.height() * 0.5, fill);
            }
        }
        if !pops.is_empty() {
            ctx.request_repaint();
        }
        if on_pill && !carrying {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        // A pill can be picked up and put somewhere else: dragged, it leaves a caret where it
        // would land, and goes there when let go. Meanwhile the box stops answering the pointer,
        // so the drag does not also paint a selection across the text.
        let mut held = ctx.data(|d| d.get_temp::<std::ops::Range<usize>>(drag_key()));
        if response.drag_started() {
            let origin = ctx.input(|i| i.pointer.press_origin());
            held = origin.and_then(|origin| {
                now.iter()
                    .find(|p| controls::pill_rects(&output.galley, output.galley_pos, &p.chars).iter().any(|r| r.contains(origin)))
                    .map(|p| p.chars.clone())
            });
            if held.is_some() {
                ctx.data_mut(|d| d.remove::<(Marker, u64)>(bubble_key()));
                open = None;
            }
        }
        if let Some(chars) = held.filter(|c| c.end <= text.chars().count()) {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            let drop = ctx.input(|i| i.pointer.latest_pos()).map(|p| {
                let at = output.galley.cursor_from_pos(p - output.galley_pos).index.0;
                match now.iter().find(|q| q.chars.start < at && at < q.chars.end) {
                    Some(q) if at - q.chars.start < q.chars.end - at => q.chars.start,
                    Some(q) => q.chars.end,
                    None => at,
                }
            });
            let drop = drop.filter(|at| *at < chars.start || *at > chars.end);
            if let Some(at) = drop {
                let caret = output.galley.pos_from_cursor(egui::text::CCursor::new(at));
                let caret = caret.translate(output.galley_pos.to_vec2());
                painter.vline(caret.left(), caret.y_range(), egui::Stroke::new(2.0, accent));
            }
            if ctx.input(|i| i.pointer.any_down()) {
                ctx.data_mut(|d| d.insert_temp(drag_key(), chars));
                ctx.request_repaint();
            } else {
                ctx.data_mut(|d| d.remove::<std::ops::Range<usize>>(drag_key()));
                let (moved_text, caret) = match drop {
                    Some(at) => moved(text, chars, at),
                    None => (text.clone(), chars.end),
                };
                *text = moved_text;
                output.state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(caret))));
                output.state.clone().store(&ctx, replace_id());
                ctx.memory_mut(|m| m.request_focus(replace_id()));
                ctx.request_repaint();
            }
        }

        // A selection can become a blank where it stands. The button floats over its first line
        // while the text has the focus, and survives the press that takes the focus away.
        let hovered_before = ctx.data(|d| d.get_temp::<bool>(convert_hover_key())).unwrap_or(false);
        let mut hovered_now = false;
        if let Some(range) = output.state.cursor.char_range().filter(|_| (response.has_focus() || hovered_before) && !response.context_menu_opened()) {
            let (a, b) = (range.primary.index.0, range.secondary.index.0);
            let chars = a.min(b)..a.max(b);
            let whole = !now.iter().any(|p| p.chars.start < chars.end && chars.start < p.chars.end);
            if !chars.is_empty() && whole {
                let first = output.galley.pos_from_cursor(egui::text::CCursor::new(chars.start));
                let at = output.galley_pos + first.left_top().to_vec2() - egui::vec2(0.0, controls::GAP_TIGHT);
                let label = studio::text(state, "Preguntar esto", "Ask for this", "Itanong ito", "यह पूछें");
                let button = egui::Area::new(egui::Id::new("editor-convert"))
                    .order(egui::Order::Foreground)
                    .pivot(egui::Align2::LEFT_BOTTOM)
                    .fixed_pos(at)
                    .show(&ctx, |ui| {
                        egui::Frame::popup(ui.style())
                            .show(ui, |ui| controls::subtle_button(ui, Some(Glyph::Rename), label, None))
                            .inner
                    })
                    .inner;
                hovered_now = button.hovered();
                if button.clicked() {
                    convert = Some(chars);
                }
            }
        }
        ctx.data_mut(|d| d.insert_temp(convert_hover_key(), hovered_now));
    }

    let mut add_blank = false;
    let mut add_date = false;
    // The right-click menu: the box's own commands, and a selection made a question right there.
    let mut cut = false;
    let mut copy = false;
    let mut paste = false;
    let mut example = false;
    let lang = state.settings.lang;
    let picked = selection(&ctx, text);
    let picked_whole = !now.iter().any(|p| p.chars.start < picked.end && picked.start < p.chars.end);
    // As wide as the list's own flyouts.
    egui::Popup::context_menu(&response).width(240.0).show(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let some = !picked.is_empty();
        let label = studio::text(state, "Cortar", "Cut", "I-cut", "काटें");
        let keys_text = keys::text(keys::CUT, lang);
        cut = controls::menu_item(ui, Some(Glyph::Cut), label, Some(&keys_text), Tone::Normal, some).clicked();
        let label = studio::text(state, "Copiar", "Copy", "Kopyahin", "कॉपी करें");
        let keys_text = keys::text(keys::COPY, lang);
        copy = controls::menu_item(ui, Some(Glyph::Copy), label, Some(&keys_text), Tone::Normal, some).clicked();
        let label = studio::text(state, "Pegar", "Paste", "I-paste", "चिपकाएँ");
        let keys_text = keys::text(keys::PASTE, lang);
        paste = controls::menu_item(ui, Some(Glyph::Paste), label, Some(&keys_text), Tone::Normal, true).clicked();
        if some && picked_whole {
            controls::menu_separator(ui);
            let label = studio::text(state, "Preguntar esto", "Ask for this", "Itanong ito", "यह पूछें");
            if controls::menu_item(ui, Some(Glyph::Rename), label, None, Tone::Normal, true).clicked() {
                convert = Some(picked.clone());
            }
        }
    });

    // What can go into the text, each one button away.
    ui.add_space(controls::GAP);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = controls::GAP;
        let blank = studio::text(state, "Pregunta", "Question", "Tanong", "सवाल");
        let blank_tip = studio::text(
            state,
            "Khipu te la hace cada vez que usas la expansión, y tu respuesta se escribe aquí. Si hay texto seleccionado, se convierte en la pregunta.",
            "Khipu asks it each time you use the expansion, and your answer is written here. Selected text becomes the question.",
            "Itatanong ito ng Khipu tuwing gagamitin mo ang expansion, at dito isusulat ang sagot mo. Ang napiling teksto ang magiging tanong.",
            "हर बार विस्तार उपयोग करने पर Khipu यह पूछता है, और आपका जवाब यहाँ लिखा जाता है। चुना हुआ टेक्स्ट सवाल बन जाता है।",
        );
        add_blank = controls::subtle_button(ui, Some(Glyph::Add), blank, None).on_hover_text(blank_tip).clicked();
        let date = studio::text(state, "Fecha", "Date", "Petsa", "दिनांक");
        let date_tip = studio::text(
            state,
            "La fecha o la hora del momento en que uses la expansión",
            "The date or time at the moment you use the expansion",
            "Ang petsa o oras sa sandaling gamitin mo ang expansion",
            "विस्तार उपयोग करते समय की दिनांक या समय",
        );
        add_date = controls::subtle_button(ui, Some(Glyph::Calendar), date, None).on_hover_text(date_tip).clicked();
        // With nothing written yet, a whole example shows what the buttons are for.
        if text.trim().is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = studio::text(state, "Ver un ejemplo", "See an example", "Tingnan ang halimbawa", "उदाहरण देखें");
                example = controls::subtle_button(ui, None, label, None).clicked();
            });
        }
    });
    if example {
        write_example(&ctx, state, edit, text);
    }
    // «Pregunta» does what «Preguntar esto» does to a selection, and makes an
    // empty blank at the caret when there is none.
    if add_blank {
        convert = Some(if picked_whole { picked.clone() } else { picked.end..picked.end });
    }
    if let Some(chars) = convert {
        make_blank(&ctx, state, edit, text, chars);
    }
    // The date goes in at the caret with its bubble open, so how it is written is chosen right
    // there. One written in words starts out in the interface's language.
    if add_date {
        if !edit.date_in(text) && edit.date == DateChoice::default() {
            edit.date.month_lang = state.settings.lang;
        }
        let at = selection(&ctx, text).end;
        put(&ctx, text, at..at, &format!("{{{{{}}}}}", edit.date.name));
        open_bubble(&ctx, Marker::Date);
    }
    if cut || copy {
        ctx.copy_text(text[byte_at(text, picked.start)..byte_at(text, picked.end)].to_string());
        if cut {
            put(&ctx, text, picked.clone(), "");
        }
    }
    if paste {
        let pasted = crate::paste::clipboard_text();
        if !pasted.is_empty() {
            put(&ctx, text, picked.clone(), &pasted);
        }
    }

    match (open, anchor) {
        (Some((what, opened)), Some(anchor)) => {
            let fresh_click = opened == ctx.cumulative_frame_nr();
            let kept = match what {
                Marker::Blank(name) => {
                    bubble(ui, state, edit, text, &name, anchor, fresh_click, is_light).map(Marker::Blank)
                }
                Marker::Date => date_bubble(ui, state, edit, anchor, fresh_click).then_some(Marker::Date),
            };
            ctx.data_mut(|d| match kept {
                Some(what) => {
                    d.insert_temp(bubble_key(), (what, opened));
                }
                None => d.remove::<(Marker, u64)>(bubble_key()),
            });
        }
        // Its pill went from the text, or is waiting a frame for the new layout.
        (Some(_), None) if fresh => {
            ctx.data_mut(|d| d.remove::<(Marker, u64)>(bubble_key()));
        }
        _ => {}
    }
}

/// The popup every bubble of this screen is: under what it is about, or over it with no room below,
/// and open until its caller lets go of it.
pub(super) fn bubble_popup(ui: &egui::Ui, id: egui::Id, anchor: egui::Rect) -> egui::Popup<'static> {
    egui::Popup::new(id, ui.ctx().clone(), anchor, ui.layer_id())
        .open(true)
        .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
        .align(egui::RectAlign::BOTTOM_START)
        .align_alternatives(&[egui::RectAlign::TOP_START, egui::RectAlign::BOTTOM_END, egui::RectAlign::TOP_END])
        .gap(controls::GAP_TIGHT)
        // A menu's 4-point padding is for rows that carry their own; boxes need room around them.
        .frame(egui::Frame::popup(&ui.ctx().global_style()).inner_margin(egui::Margin::same(controls::GAP_WIDE as i8)))
}

/// The bubble under a question's pill: what is asked, whether the answer is typed or picked from
/// options, and what it starts as. Returns the name the question goes by now, or `None` once the
/// bubble is closed.
fn bubble(
    ui: &mut egui::Ui,
    state: &AppState,
    edit: &mut EditState,
    text: &mut String,
    name: &str,
    anchor: egui::Rect,
    fresh_click: bool,
    is_light: bool,
) -> Option<String> {
    let ctx = ui.ctx().clone();
    let field = edit.form(text)?.fields.into_iter().find(|f| f.name == name)?;
    // A short and a long answer are one kind now: the box in the form grows with what is typed.
    let kinds = [
        studio::text(state, "Respuesta escrita", "Typed answer", "Isusulat na sagot", "लिखा हुआ जवाब"),
        studio::text(state, "Opciones", "Options", "Mga pagpipilian", "विकल्प"),
    ];
    let width = controls::segmented_natural_width(ui, &kinds).max(BUBBLE_MIN_WIDTH);
    let mut kept = Some(name.to_string());
    let shown = bubble_popup(ui, egui::Id::new("editor-bubble-popup"), anchor)
        .show(|ui| {
            ui.set_width(width);
            let is_choice = field.kind == FieldKind::Choice;

            // The question is typed into a copy and written back only while it is a name the text
            // can hold: not empty, not another question's, nothing that would end the marker
            // early. The copy is kept with the name it was typed over, and dropped as soon as the
            // box lets go of the focus.
            let name_id = egui::Id::new("editor-blank-name");
            let draft_id = name_id.with("draft");
            let mut draft = if ctx.memory(|m| m.has_focus(name_id)) {
                ctx.data(|d| d.get_temp::<(String, String)>(draft_id))
                    .filter(|(over, _)| *over == field.name)
                    .map_or_else(|| field.name.clone(), |(_, draft)| draft)
            } else {
                ctx.data_mut(|d| d.remove::<(String, String)>(draft_id));
                field.name.clone()
            };
            // A question just made goes straight to its words, chosen whole, so the first thing
            // typed is the question: «Pregunta 1», or the words it was made from, are a starting
            // point. The box starts over, too: its undo must not bring back an earlier question.
            // Not on the bubble's first, unseen pass: what is drawn there cannot take the focus.
            let naming = !ui.is_sizing_pass()
                && ctx.data(|d| d.get_temp::<String>(naming_key())).is_some_and(|n| n == field.name);
            if naming {
                ctx.data_mut(|d| {
                    d.remove::<String>(naming_key());
                    d.remove::<(String, String)>(draft_id);
                });
                draft = field.name.clone();
                let mut name_box = egui::text_edit::TextEditState::default();
                let all = egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(draft.chars().count()),
                );
                name_box.cursor.set_char_range(Some(all));
                name_box.store(&ctx, name_id);
                ctx.memory_mut(|m| m.request_focus(name_id));
            }
            let hint = studio::text(state, "Qué preguntar", "What to ask", "Ano ang itatanong", "क्या पूछना है");
            ui.label(controls::small_muted(hint, is_light));
            ui.add_space(controls::GAP_TIGHT);
            let example = studio::text(state, "¿Qué día?", "Which day?", "Anong araw?", "कौन-सा दिन?");
            let named = ui.add(
                controls::text_field(&mut draft)
                    .id(name_id)
                    .hint_text(example)
                    .desired_width(f32::INFINITY),
            );
            if named.changed() {
                let new = draft.trim();
                let valid = !new.is_empty()
                    && new.chars().count() <= form::NAME_MAX
                    && !new.contains(['[', ']', '\n', '\r'])
                    && !form::names(text).iter().any(|n| n == new);
                let over = if valid { new.to_string() } else { field.name.clone() };
                ctx.data_mut(|d| d.insert_temp(draft_id, (over, draft.clone())));
                if valid {
                    *text = form::rename(text, &field.name, new);
                    edit.fields.retain(|f| f.name != new);
                    if let Some(f) = edit.fields.iter_mut().find(|f| f.name == field.name) {
                        f.name = new.to_string();
                    }
                    kept = Some(new.to_string());
                }
            }
            // Enter is done: back to the text, where the caret was.
            if named.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                kept = None;
                ctx.memory_mut(|m| m.request_focus(replace_id()));
            }
            let current = kept.clone().unwrap_or_else(|| field.name.clone());

            ui.add_space(controls::GAP);
            if let Some(picked) = controls::segmented(ui, "editor-blank-kind", &kinds, Some(usize::from(is_choice))) {
                let f = edit.field_mut(&current);
                if picked == 1 && f.kind != FieldKind::Choice {
                    f.kind = FieldKind::Choice;
                    // Options start from the answer it already had, or from one empty row that
                    // takes the caret, so there is never a blank list to wonder about.
                    if f.options.iter().all(|o| o.trim().is_empty()) {
                        f.options = vec![std::mem::take(&mut f.default)];
                        let row = egui::Id::new(("editor-option", 0usize));
                        ctx.memory_mut(|m| m.request_focus(row));
                    }
                } else if picked == 0 && f.kind == FieldKind::Choice {
                    f.kind = FieldKind::Short;
                }
            }

            ui.add_space(controls::GAP);
            if is_choice {
                options(ui, state, edit, &current, &field.options, is_light);
            } else {
                let mut value = field.default.clone();
                let hint = studio::text(
                    state,
                    "Respuesta inicial (opcional)",
                    "Starting answer (optional)",
                    "Panimulang sagot (opsyonal)",
                    "शुरुआती जवाब (वैकल्पिक)",
                );
                ui.label(controls::small_muted(hint, is_light));
                ui.add_space(controls::GAP_TIGHT);
                let input = controls::multiline_field(&mut value).desired_rows(1).desired_width(f32::INFINITY);
                if ui.add(input).changed() {
                    edit.field_mut(&current).default = value;
                }
            }
        })?;

    // The bubble answers Esc and a click anywhere outside it — but not the click that opened it,
    // which a click on another pill also is.
    let outside = !fresh_click && shown.response.clicked_elsewhere();
    if shown.response.should_close() || outside {
        kept = None;
    }
    kept
}

/// A list's options, one box each with a way to take it out, and a way to add one more. Enter in a
/// box adds the next one below it, so a list can be typed straight through.
fn options(ui: &mut egui::Ui, state: &AppState, edit: &mut EditState, name: &str, current: &[String], is_light: bool) {
    let ctx = ui.ctx().clone();
    let row_id = |i: usize| egui::Id::new(("editor-option", i));
    let hint = studio::text(
        state,
        "La primera sale elegida",
        "The first one starts selected",
        "Nakapili na ang una",
        "पहला पहले से चुना रहता है",
    );
    ui.label(controls::small_muted(hint, is_light));
    ui.add_space(controls::GAP_TIGHT);
    let remove_tip = studio::text(state, "Quitar opción", "Remove option", "Alisin ang pagpipilian", "विकल्प हटाएँ");
    let mut list = current.to_vec();
    if list.is_empty() {
        list.push(String::new());
    }
    let mut changed = false;
    let mut remove = None;
    let mut insert_after = None;
    for i in 0..list.len() {
        if i > 0 {
            ui.add_space(controls::GAP_TIGHT);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = controls::GAP_TIGHT;
            let room = ui.available_width() - controls::FIELD_HEIGHT - controls::GAP_TIGHT;
            let row = ui.add(controls::text_field(&mut list[i]).id(row_id(i)).desired_width(room));
            changed |= row.changed();
            if row.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter)) && !list[i].trim().is_empty() {
                insert_after = Some(i);
            }
            // The last box cannot go: a list always has a row to type into.
            if controls::icon_button(ui, Glyph::Close, remove_tip, list.len() > 1).clicked() {
                remove = Some(i);
            }
        });
    }
    ui.add_space(controls::GAP_TIGHT);
    let add = studio::text(state, "Añadir opción", "Add option", "Magdagdag ng pagpipilian", "विकल्प जोड़ें");
    if controls::subtle_button(ui, Some(Glyph::Add), add, None).clicked() {
        insert_after = Some(list.len() - 1);
    }
    if let Some(i) = remove {
        list.remove(i);
        changed = true;
    }
    if let Some(i) = insert_after {
        list.insert(i + 1, String::new());
        ctx.memory_mut(|m| m.request_focus(row_id(i + 1)));
        changed = true;
    }
    if changed {
        edit.field_mut(name).options = list;
    }
    if current.iter().all(|o| o.trim().is_empty()) {
        ui.add_space(controls::GAP_TIGHT);
        let missing = studio::text(
            state,
            "Escribe al menos una opción para poder guardar.",
            "Write at least one option to be able to save.",
            "Sumulat ng kahit isang pagpipilian para makapag-save.",
            "सहेजने के लिए कम से कम एक विकल्प लिखें।",
        );
        ui.label(egui::RichText::new(missing).color(crate::app::caution(is_light)));
    }
}

/// The bubble under the date's pill: how the date is written. Every date pill in the text is the
/// same date, so it holds for all of them. Returns whether it is still open.
fn date_bubble(ui: &mut egui::Ui, state: &AppState, edit: &mut EditState, anchor: egui::Rect, fresh_click: bool) -> bool {
    let date = &mut edit.date;
    let Some(shown) = bubble_popup(ui, egui::Id::new("editor-bubble-popup"), anchor)
        .show(|ui| {
            ui.set_min_width(BUBBLE_MIN_WIDTH);
            date_options(ui, state.t(), &mut date.preset, &mut date.custom_format, &mut date.custom_tz, &mut date.month_lang);
        })
    else {
        return false;
    };
    // Esc, or a click anywhere outside it — but not the click that opened it.
    let outside = !fresh_click && shown.response.clicked_elsewhere();
    !(shown.response.should_close() || outside)
}
