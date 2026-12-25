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

//! The search: a field that always has the keyboard, and under it what it finds.
//!
//! One line is always lit, and it is the one Enter takes, so pointing at another lights it. Only a
//! pointer that moves does: the list may open or scroll under one that is still.
//!
//! **Not here:** what is found and in what order (`crate::app::search`).

use gpui::{
    AnyElement, App, Context, Entity, MouseMoveEvent, Pixels, Point, Role, SharedString, Subscription, UniformListScrollHandle, Window, div, point,
    prelude::*, px, uniform_list,
};
use khipu_kit::metrics::{CARD_X, CONTROL, GAP, TIGHT, WIDE};
use khipu_kit::motion::{ARRIVE, Spring};
use khipu_kit::{Editor, Face, FieldEvent, Glide, Icon, Ink, Label, Lit, Look, Scrolling, TextField, Theme, glyph};

use crate::app::launcher::Session;
use crate::app::markers::pill_spans;
use crate::app::search::find_ignoring_case;
use crate::screens::keys;
use crate::screens::questions::width_of;

const PAD: Pixels = px(8.0);
const UNDER_FIELD: Pixels = px(6.0);
const ROW: Pixels = px(36.0);
const MOST_ROWS: usize = 5;
/// The triggers have a column of their own, as wide as the longest within these.
const COLUMN: (Pixels, Pixels) = (px(92.0), px(174.0));

/// The line that says there is nothing, and the one that offers to create, are as tall as a row.
pub fn height(session: &Session) -> Pixels {
    PAD * 2.0 + CONTROL + UNDER_FIELD + ROW * session.hits().len().clamp(1, MOST_ROWS)
}

/// What a row says.
struct Said {
    trigger: SharedString,
    name: Option<SharedString>,
    text: SharedString,
    /// `text` is what a date writes right now.
    live: bool,
}

impl Said {
    fn whole(&self) -> String {
        let text = self.text.replace(['[', ']', '{', '}'], "");
        [Some(self.trigger.as_ref()), self.name.as_deref(), Some(&text)].into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ")
    }
}

pub struct Search {
    session: Entity<Session>,
    editor: Entity<Editor>,
    glide: Glide,
    scroll: UniformListScrollHandle,
    /// The way down to a row the keyboard went to, and where it last left the list.
    way: Spring,
    left_at: Pixels,
    column: Pixels,
    pointer: Option<Point<Pixels>>,
    /// The words of the lit row are now the title of what comes in place of this.
    handed: bool,
    _told: [Subscription; 2],
}

impl Search {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| Editor::line(window, cx).with_text(&session.read(cx).query));
        editor.update(cx, |editor, cx| editor.focus(window, cx));
        // Of the whole library and not of what was found, so that it stays still while typing. In a
        // face whose letters are all as wide, the longest is the widest.
        let longest = session.read(cx).entries.iter().map(|hit| &hit.trigger).max_by_key(|trigger| trigger.chars().count()).cloned().unwrap_or_default();
        let column = (width_of(&longest.into(), Face::CODE, window, cx) + WIDE).ceil().clamp(COLUMN.0, COLUMN.1);
        let told = [
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.subscribe(&editor, |search: &mut Self, editor, event, cx| match event {
                FieldEvent::Changed => search.look_for(editor.read(cx).text().to_owned(), cx),
                FieldEvent::Enter { .. } => search.accept(cx),
                _ => {}
            }),
        ];
        Self {
            session,
            editor,
            glide: Glide::default(),
            scroll: UniformListScrollHandle::new(),
            way: Spring::length(0.0),
            left_at: px(0.0),
            column,
            pointer: None,
            handed: false,
            _told: told,
        }
    }

    /// Leaves the words of the lit row to be a title somewhere else, and says where they are.
    pub fn hand_over(&mut self, cx: &mut Context<Self>) -> Point<Pixels> {
        self.handed = true;
        cx.notify();
        let session = self.session.read(cx);
        let named = session.hits().get(session.selected).is_some_and(|hit| hit.name.is_some());
        let row = PAD + CONTROL + UNDER_FIELD + ROW * session.selected - self.top();
        let x = PAD + CARD_X + if named { self.column } else { px(0.0) };
        point(x, row + (ROW - Face::BODY.line_height(cx)) / 2.0)
    }

    fn accept(&self, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| cx.emit(session.accept()));
    }

    fn look_for(&mut self, query: String, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| {
            session.set_query(&query);
            cx.notify();
        });
        self.glide.jump();
        self.go_to(px(0.0));
    }

    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let (round, row) = self.session.update(cx, |session, cx| {
            cx.notify();
            (session.go(down), session.selected)
        });
        // Just far enough for the row to be whole.
        let (from, page) = (if self.way.at_rest() { self.top() } else { px(self.way.target()) }, ROW * MOST_ROWS);
        let to = from.clamp(ROW * (row + 1) - page, ROW * row).max(px(0.0));
        if round {
            self.glide.jump();
            self.go_to(to);
        } else if to != from {
            self.left_at = self.top();
            self.way.jump(self.left_at.into());
            self.way.to(to.into(), ARRIVE);
        }
    }

    fn top(&self) -> Pixels {
        -self.scroll.0.borrow().base_handle.offset().y
    }

    fn go_to(&mut self, top: Pixels) {
        self.way.jump(top.into());
        self.scroll.0.borrow().base_handle.set_offset(point(px(0.0), -top));
    }

    /// Moves the list on its way. The wheel or the bar, if they moved it meanwhile, win.
    fn travel(&mut self, window: &Window, cx: &App) {
        if self.way.at_rest() {
            return;
        }
        if (self.top() - self.left_at).abs() > px(0.5) {
            self.way.jump(self.top().into());
            return;
        }
        let at = self.way.frame(window, cx);
        self.scroll.0.borrow().base_handle.set_offset(point(px(0.0), px(-at)));
        self.left_at = px(at);
    }

    /// Windows says that the pointer moved when it is the window that came.
    fn point_at(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let before = self.pointer.replace(event.position);
        if before.is_none_or(|before| before == event.position) {
            return;
        }
        if let Some(row) = self.glide.at(event.position).filter(|row| *row != self.session.read(cx).selected) {
            self.light(row, cx);
        }
    }

    fn light(&self, row: usize, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| {
            session.selected = row;
            cx.notify();
        });
    }

    /// What was found from `from` to `to`, or the one line that offers to make it.
    fn said(session: &Session, range: std::ops::Range<usize>) -> Vec<Said> {
        if let Some(trigger) = session.new_trigger() {
            return vec![Said { trigger: trigger.into(), name: None, text: session.lang.strings().new_expansion.into(), live: false }];
        }
        let said = |hit: &&crate::app::search::Hit| Said {
            trigger: hit.trigger.clone().into(),
            name: hit.name.clone().map(Into::into),
            text: hit.preview.clone().into(),
            live: hit.live,
        };
        session.hits().get(range).unwrap_or_default().iter().map(said).collect()
    }

    fn row(&self, i: usize, said: Said, needle: &str, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let lit = self.session.read(cx).selected == i;
        let handed = self.handed && lit;
        let whole = said.whole();
        let found = |text: &str| find_ignoring_case(text, needle);
        let trigger = Label::code(said.trigger.clone()).truncate().silent().marked(found(&said.trigger));
        let named = said.name.is_some();
        let name = said.name.map(|name| Label::new(name.clone()).truncate().silent().marked(found(&name)));
        let text = if said.live {
            live(said.text, cx).into_any_element()
        } else {
            let marks = found(&said.text);
            let pills = pill_spans(&said.text);
            div().flex_1().min_w_0().flex().child(Label::new(said.text).truncate().silent().ink(Ink::Secondary).marked(marks).pills(pills)).into_any_element()
        };
        let hidden = |el: gpui::Div, hidden: bool| if hidden { el.opacity(0.0) } else { el };
        div()
            .id(("row", i))
            .role(Role::ListBoxOption)
            .aria_label(whole)
            .aria_selected(lit)
            .aria_position_in_set(i + 1)
            .aria_size_of_set(count)
            .relative()
            .w_full()
            .h(ROW)
            .px(CARD_X)
            .flex()
            .items_center()
            .child(self.glide.target(i))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_baseline()
                    .child(hidden(div(), handed && !named).flex_none().w(self.column).pr(WIDE).flex().child(trigger))
                    .children(name.map(|name| hidden(div(), handed).flex_initial().min_w_0().flex().pr(GAP).child(name)))
                    .child(text),
            )
            .on_click(cx.listener(move |search, _, _, cx| {
                search.light(i, cx);
                search.accept(cx);
            }))
            .into_any_element()
    }
}

/// What a date writes today, on a pill led by a clock.
fn live(text: SharedString, cx: &App) -> impl IntoElement {
    const CLOCK: Pixels = px(12.0);
    let p = Theme::of(cx).palette;
    div()
        .relative()
        .flex_initial()
        .min_w_0()
        .flex()
        .pl(GAP + CLOCK + TIGHT)
        .pr(GAP)
        // As tall as the pills in a text, which are inside of its line.
        .child(div().absolute().left_0().right_0().top(px(1.0)).bottom(px(1.0)).rounded_full().bg(p.pill()).when(p.contrast, |el| el.border_1().border_color(p.accent)))
        .child(div().absolute().left(GAP).top_0().bottom_0().flex().items_center().child(Icon::new(glyph::CLOCK).size(CLOCK).ink(Ink::Accent)))
        .child(Label::new(text).truncate().silent().ink(Ink::Accent))
}

impl Render for Search {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.travel(window, cx);
        let p = Theme::of(cx).palette;
        let session = self.session.read(cx);
        let words = session.lang.strings();
        let (selected, found) = (session.selected, session.hits().len());
        let count = if session.new_trigger().is_some() { 1 } else { found };
        let lit = Self::said(session, selected..selected + 1).pop().map(|said| Lit::new(said.whole(), selected, count));
        self.glide.tell(lit.is_some().then_some(selected));

        let field = TextField::new(&self.editor, words.search_window_hint)
            .placeholder(words.search_window_hint)
            .leading(Icon::new(glyph::SEARCH).size(px(14.0)))
            .lit(lit);
        let rows = if count == 0 {
            let empty = SharedString::from(words.search_window_empty);
            let line = div().id("empty").role(Role::Status).aria_label(empty.clone()).h(ROW).flex().items_center().justify_center();
            line.child(Label::new(empty).ink(Ink::Tertiary).silent()).into_any_element()
        } else {
            let draw = cx.processor(move |search: &mut Self, range: std::ops::Range<usize>, _, cx| {
                let session = search.session.read(cx);
                let said = Self::said(session, range.clone());
                // In what it offers to make, nothing was found.
                let needle = if found > 0 { session.query.trim().to_lowercase() } else { String::new() };
                said.into_iter().zip(range).map(|(said, i)| search.row(i, said, &needle, count, cx)).collect()
            });
            let list = Scrolling::rows("results", &self.scroll, uniform_list("rows", count, draw)).by_rows(ROW).h(ROW * count.min(MOST_ROWS));
            let look = Look { wash: p.selected, mark: Some(p.accent), ..Look::rows(&p) };
            let list = div().id("found").role(Role::ListBox).aria_label(words.search_window_hint).child(list);
            self.glide.under(look, list).into_any_element()
        };
        div()
            .key_context("Search")
            .on_action(cx.listener(|search, _: &keys::Up, _, cx| search.step(false, cx)))
            .on_action(cx.listener(|search, _: &keys::Down, _, cx| search.step(true, cx)))
            .on_mouse_move(cx.listener(|search, event, _, cx| search.point_at(event, cx)))
            .size_full()
            .flex()
            .flex_col()
            .p(PAD)
            .gap(UNDER_FIELD)
            .child(field)
            .child(rows)
    }
}
