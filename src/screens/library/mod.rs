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

//! The library: the bar with the look, the search and what narrows it, and the expansions as rows or as
//! cards; ticking, dragging, their menus and the dialogs about a folder.
//!
//! What is shown is [`Khipu::list`], cut by `AppState::folder`, `AppState::kind` and
//! `AppState::favorites_only`, which [`filter`] draws inside the search, and kept as [`Shown`] until
//! the model changes. The list is a `uniform_list`: only what is in sight is
//! ever made, and [`plan`] says where everything else is. Whatever is not in its place for a moment
//! has one owner: [`travel`] for rows on their way to another, [`drag`] for those in the hand.
//!
//! The dialogs about a folder are drawn here, whoever asks for them: moving (`AppState::moving`, also
//! from the island), naming one, new or not, and its prefix ([`bar`] asks for them). While one is
//! open, and so while its `khipu_kit::Modal` is, no shortcut is answered.
//!
//! **Not here:** the messages at the foot and where an expansion can be dropped ([`super::island`]),
//! and the question about a new prefix ([`super::settings`]).

mod bar;
mod dialogs;
mod drag;
mod face;
mod filter;
mod header;
mod marquee;
mod menu;
mod pair;
mod plan;
mod rows;
#[cfg(test)]
mod tests;
mod travel;

use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Deref;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ClipboardKind, Context, Entity, FocusHandle, Focusable, Instant, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, SpringConfig, Subscription, Task,
    UniformListScrollHandle, Window, canvas, div, point, prelude::*, px,
};
use khipu_kit::metrics::page_margin;
use khipu_kit::motion::{ARRIVE, Cascade, Spring};
use khipu_kit::{Editor, FieldEvent, Glide, Popup};

use crate::app::{Kind, ListCache, ListRow, seconds_to_next_minute};
use crate::screens::{Khipu, keys};

use plan::{Area, Look, Plan};

/// Between the bars at the top, and between them and the list.
const APART: Pixels = px(20.0);
/// The foot of the list that belongs to the «+» and to the island: the last row scrolls clear of it.
const FOOT: Pixels = px(76.0);
/// Between one row and the next as the list is seen for the first time.
const TURN: Duration = Duration::from_millis(35);
/// How long a row that was just saved stays lit, and how it goes out.
const LIT: Duration = Duration::from_millis(1300);
const GO_OUT: SpringConfig = SpringConfig::new(64.0, 16.0, 1.0);

/// What is kept while the window is closed.
#[derive(Default)]
pub struct Memory {
    /// How far down each folder was left.
    scrolls: HashMap<Option<String>, UniformListScrollHandle>,
    /// The row the arrows move from, which is also the one the editor was opened from.
    current: Option<String>,
    /// The list has made its entrance, which it does once.
    entered: bool,
    /// The dialog that asks for a name, while it is open, and what is written in it.
    naming: Option<(dialogs::Naming, String)>,
}

/// One expansion of the list, which outlives the list it was in.
#[derive(Clone)]
struct Entry(Rc<ListCache>, usize);

impl Deref for Entry {
    type Target = ListRow;

    fn deref(&self) -> &ListRow {
        &self.0.rows[self.1]
    }
}

/// What the list shows: the expansions, and under what filter.
#[derive(Clone)]
struct Shown {
    list: Rc<ListCache>,
    rows: Rc<[usize]>,
    /// Where each trigger is.
    places: Rc<HashMap<String, usize>>,
    folder: Option<String>,
    kind: Option<Kind>,
    favorites: bool,
    search: String,
}

impl Shown {
    fn new(list: Rc<ListCache>, model: &crate::app::AppState) -> Self {
        let rows: Rc<[usize]> = list.shown(model.folder.as_deref(), model.kind, model.favorites_only).into();
        // The first of two with the same trigger, as everywhere.
        let places = rows.iter().enumerate().rev().map(|(place, &row)| (list.rows[row].trigger.clone(), place)).collect();
        let (folder, favorites, search) = (model.folder.clone(), model.favorites_only, model.search.clone());
        Self { list, rows, places: Rc::new(places), folder, kind: model.kind, favorites, search }
    }

    fn len(&self) -> usize {
        self.rows.len()
    }

    fn is_searched(&self) -> bool {
        !self.search.trim().is_empty()
    }

    fn entry(&self, place: usize) -> Entry {
        Entry(self.list.clone(), self.rows[place])
    }

    fn place_of(&self, trigger: &str) -> Option<usize> {
        self.places.get(trigger).copied()
    }

    fn triggers(&self) -> Vec<String> {
        self.list.triggers(&self.rows)
    }
}

/// Something that is on in a few rows at a time, each on its own way there or back.
#[derive(Default)]
struct Levels(HashMap<String, Spring>);

impl Levels {
    fn level(&mut self, trigger: &str, on: bool, window: &Window, cx: &App) -> f32 {
        if !on && !self.0.contains_key(trigger) {
            return 0.0;
        }
        let spring = self.0.entry(trigger.to_owned()).or_insert(Spring::phase(0.0));
        if spring.target() != f32::from(on) {
            spring.to(f32::from(on), ARRIVE);
        }
        let level = spring.frame(window, cx);
        if !on && spring.at_rest() {
            self.0.remove(trigger);
        }
        level.clamp(0.0, 1.0)
    }
}

/// The row that was just saved, and what is left of its light.
struct Flash {
    trigger: String,
    light: Spring,
    /// Counts from the first frame that shows it: saving to a slow disk does not eat its time.
    waiting: Option<Task<()>>,
}

pub struct Library {
    khipu: Khipu,
    root: FocusHandle,
    /// The list is one stop for Tab. The arrows walk it from there.
    list: FocusHandle,
    search: Entity<Editor>,
    filter: filter::Filter,
    /// How much there is of the cross that empties the search.
    crossed: Spring,

    shown: Shown,
    plan: Plan,
    /// Where the list was drawn last.
    area: Rc<Cell<Area>>,
    scroll: UniformListScrollHandle,
    /// The row to bring into sight.
    reveal: Option<usize>,
    glide: Glide,
    /// How much each row is marked as the current one, and how much the pointer has raised each card.
    marks: Levels,
    raised: Levels,
    over: Option<String>,
    flash: Option<Flash>,
    /// How much there is of the list, which comes anew with another folder.
    fade: Spring,
    entrance: Option<Cascade>,
    coming: Vec<f32>,
    travel: travel::Travel,
    press: Option<drag::Press>,
    carry: Option<drag::Carry>,
    /// When the list last went by itself, with the pointer at one of its ends.
    rolled: Option<Instant>,
    pairing: Option<pair::Pairing>,
    marquee: marquee::Marquee,
    text_over: Spring,
    menu: Popup,
    menu_of: Option<String>,
    dialogs: dialogs::Dialogs,
    /// Until the minute turns, while a date is shown.
    minute: Option<Task<()>>,
    _watching: [Subscription; 5],
}

impl Library {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = khipu.model.read(cx).search.clone();
        let search = cx.new(|cx| Editor::line(window, cx).with_text(&search));
        let shown = Shown::new(khipu.list(cx), khipu.model.read(cx));
        let letters = search.focus_handle(cx);
        let entered = khipu.memory.library.update(cx, |memory, _| std::mem::replace(&mut memory.entered, true));
        let entrance = (!entered).then(|| {
            let mut entrance = Cascade::new(TURN);
            entrance.show(Duration::ZERO);
            entrance
        });
        let mut library = Self {
            root: cx.focus_handle(),
            list: cx.focus_handle().tab_stop(true),
            plan: Plan::default(),
            area: Rc::default(),
            scroll: UniformListScrollHandle::new(),
            reveal: None,
            glide: Glide::default(),
            marks: Levels::default(),
            raised: Levels::default(),
            over: None,
            flash: None,
            fade: Spring::phase(1.0),
            entrance,
            coming: Vec::new(),
            travel: travel::Travel::default(),
            press: None,
            carry: None,
            rolled: None,
            pairing: None,
            marquee: marquee::Marquee::default(),
            text_over: Spring::phase(0.0),
            menu: Popup::new(cx),
            menu_of: None,
            dialogs: dialogs::Dialogs::new(window, cx),
            minute: None,
            _watching: [
                cx.observe_in(&khipu.model, window, |library, _, window, cx| library.follow(window, cx)),
                cx.observe(&khipu.memory.library, |_, _, cx| cx.notify()),
                cx.subscribe_in(&search, window, |library: &mut Self, search, event: &FieldEvent, window, cx| match event {
                    FieldEvent::Changed => {
                        let text = search.read(cx).text().to_owned();
                        library.khipu.change(cx, |model| model.search_for(&text));
                        library.offer(window, cx);
                    }
                    FieldEvent::Enter { .. } => library.take_lit(window, cx),
                    _ => {}
                }),
                cx.on_blur(&letters, window, |library, window, cx| {
                    if !library.filter.bar.has_keyboard(window, cx) {
                        library.stop_offering(window, cx);
                    }
                }),
                cx.observe_window_activation(window, |library, window, cx| {
                    // Let go of in another window, nobody would say so.
                    if !window.is_window_active() {
                        library.press = None;
                        library.let_go(cx);
                    }
                }),
            ],
            khipu: khipu.clone(),
            filter: filter::Filter::new(window, cx),
            crossed: Spring::phase(0.0),

            search,
            shown,
        };
        library.scroll = library.scroll_of_folder(cx);
        library.reveal = library.current(cx).and_then(|trigger| library.shown.place_of(&trigger));
        library.crossed.jump(f32::from(library.is_narrowed() || !library.shown.search.is_empty()));
        library.follow_tokens(true, cx);
        library.follow(window, cx);
        library.recall_name(window, cx);
        library
    }

    fn scroll_of_folder(&self, cx: &mut Context<Self>) -> UniformListScrollHandle {
        let folder = self.shown.folder.clone();
        self.khipu.memory.library.update(cx, |memory, _| memory.scrolls.entry(folder).or_insert_with(UniformListScrollHandle::new).clone())
    }

    fn current(&self, cx: &App) -> Option<String> {
        self.khipu.memory.library.read(cx).current.clone()
    }

    fn set_current(&self, current: Option<String>, cx: &mut Context<Self>) {
        self.khipu.memory.library.update(cx, |memory, cx| {
            if memory.current != current {
                memory.current = current;
                cx.notify();
            }
        });
    }

    /// Goes to a row and makes it the current one.
    fn go_to(&mut self, place: usize, cx: &mut Context<Self>) {
        self.reveal = Some(place);
        let trigger = self.shown.entry(place).trigger.clone();
        self.set_current(Some(trigger), cx);
        cx.notify();
    }

    /// The model has changed.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let model = self.khipu.model.read(cx);
        let gone = model.folder.as_ref().is_some_and(|folder| !folder.is_empty() && !model.settings.all_folder_names().contains(folder));
        if gone {
            // Its notice brings this here again.
            return self.khipu.change(cx, |model| model.show_folder(None));
        }
        let (text, held) = (model.search.clone(), model.dragging.is_some());
        if self.search.read(cx).text() != text {
            self.search.update(cx, |search, cx| search.set_text(&text, cx));
        }
        if !held {
            self.carry_home(cx);
        }
        self.follow_list(cx);
        if self.current(cx).is_some_and(|trigger| self.shown.place_of(&trigger).is_none()) {
            self.set_current(None, cx);
        }
        self.follow_tokens(false, cx);
        self.follow_offer(window, cx);
        self.follow_dialogs(window, cx);
        if let Some(trigger) = self.khipu.model.read(cx).saved.clone() {
            if self.shown.place_of(&trigger).is_none() && (self.shown.kind.is_some() || self.shown.favorites) {
                // What was just saved is seen, whatever was being shown. Its notice brings this here again.
                return self.khipu.change(cx, |model| {
                    model.show_kind(None);
                    model.show_favorites(false);
                });
            }
            self.khipu.model.update(cx, |model, _| model.saved = None);
            self.light(trigger, cx);
        }
        self.minute = self.shown.list.live.then(|| {
            cx.spawn_in(window, async move |library, cx| {
                cx.background_executor().timer(seconds_to_next_minute()).await;
                let _ = library.update_in(cx, |library, window, cx| library.follow(window, cx));
            })
        });
    }

    fn follow_list(&mut self, cx: &mut Context<Self>) {
        let list = self.khipu.list(cx);
        let model = self.khipu.model.read(cx);
        // A tick or a dialog changes the model without moving a single row.
        if Rc::ptr_eq(&list, &self.shown.list)
            && model.folder == self.shown.folder
            && model.kind == self.shown.kind
            && model.favorites_only == self.shown.favorites
        {
            return;
        }
        let now = Shown::new(list, model);
        let before = std::mem::replace(&mut self.shown, now);
        if before.folder != self.shown.folder || before.kind != self.shown.kind || before.favorites != self.shown.favorites {
            self.scroll = self.scroll_of_folder(cx);
            self.travel = Default::default();
            self.fade.jump(0.0);
            self.fade.to(1.0, ARRIVE);
        } else if before.search != self.shown.search {
            self.travel = Default::default();
            self.scroll.0.borrow().base_handle.set_offset(Point::default());
        } else {
            let carried = |trigger: &str| self.carry.as_ref().is_some_and(|carry| carry.has(trigger));
            self.travel.set_off(&before, &self.shown, &self.plan, self.area.get(), carried);
        }
    }

    /// Goes to a row that was just saved and says which it is.
    fn light(&mut self, trigger: String, cx: &mut Context<Self>) {
        if let Some(place) = self.shown.place_of(&trigger) {
            self.go_to(place, cx);
            self.flash = Some(Flash { trigger, light: Spring::phase(1.0), waiting: None });
        }
    }

    /// How much of its light a row has in this frame.
    fn lit(&mut self, trigger: &str, window: &mut Window, cx: &mut Context<Self>) -> f32 {
        let Some(flash) = self.flash.as_mut().filter(|flash| flash.trigger == trigger) else {
            return 0.0;
        };
        flash.waiting.get_or_insert_with(|| {
            cx.spawn(async move |library, cx| {
                cx.background_executor().timer(LIT).await;
                let _ = library.update(cx, |library, cx| {
                    if let Some(flash) = &mut library.flash {
                        flash.light.to(0.0, GO_OUT);
                    }
                    cx.notify();
                });
            })
        });
        let light = flash.light.frame(window, cx);
        if light == 0.0 {
            self.flash = None;
        }
        light
    }

    /// The list as it has to be for this window and the look that is chosen.
    fn lay_out(&mut self, window: &Window, cx: &mut Context<Self>) {
        let width = window.viewport_size().width;
        let settings = &self.khipu.model.read(cx).settings;
        let plan = Plan::new(Look::of(settings), width - page_margin(width) * 2.0, cx);
        if plan == self.plan {
            return;
        }
        // What was at the top stays there.
        let handle = self.scroll.0.borrow().base_handle.clone();
        if self.plan.columns > 0 {
            let first = self.plan.line_at(-handle.offset().y) * self.plan.columns;
            handle.set_offset(point(px(0.0), -plan.pitch * (first / plan.columns) as f32));
            if self.plan.look != plan.look {
                self.travel = Default::default();
                self.fade.jump(0.0);
                self.fade.to(1.0, ARRIVE);
            }
        }
        self.plan = plan;
    }

    // Shortcuts.

    fn new_one(&mut self, _: &keys::New, _: &mut Window, cx: &mut Context<Self>) {
        self.khipu.change(cx, |model| model.start_creating(model.folder.clone()));
    }

    fn paste(&mut self, _: &keys::Paste, _: &mut Window, cx: &mut Context<Self>) {
        let text = cx.read_clipboard(ClipboardKind::Standard).and_then(|item| item.text()).filter(|text| !text.trim().is_empty());
        if let Some(text) = text {
            self.khipu.change(cx, |model| model.start_from_text(model.folder.clone(), &text));
        }
    }

    fn find(&mut self, _: &keys::Find, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| {
            search.focus(window, cx);
            search.select_all(window, cx);
        });
        self.offer(window, cx);
    }

    /// One layer at a time: what is in the hand, what is offered, the search, the current row, the ticks.
    fn back(&mut self, _: &keys::Back, window: &mut Window, cx: &mut Context<Self>) {
        let search = self.search.read(cx);
        if self.carry.as_ref().is_some_and(|carry| carry.is_held()) {
            self.let_go(cx);
        } else if self.marquee.is_open() {
            self.drop_marquee(true, cx);
        } else if self.pairing.is_some() {
            self.stop_pairing(window, cx);
        } else if search.focus_handle(cx).is_focused(window) {
            if self.is_offering(cx) {
                self.stop_offering(window, cx);
            } else if search.text().is_empty() {
                window.focus(&self.root, cx);
            } else {
                self.khipu.change(cx, |model| model.search_for(""));
            }
        } else if self.current(cx).is_some() {
            self.set_current(None, cx);
        } else if self.khipu.model.read(cx).picking {
            self.khipu.change(cx, |model| model.stop_picking());
        }
    }

    fn delete(&mut self, _: &keys::Delete, _: &mut Window, cx: &mut Context<Self>) {
        if !self.khipu.model.read(cx).selected.is_empty() {
            self.khipu.change(cx, |model| model.delete_selected());
        } else if let Some(trigger) = self.current(cx) {
            self.delete_one(&trigger, cx);
        }
    }

    fn delete_one(&mut self, trigger: &str, cx: &mut Context<Self>) {
        self.khipu.change(cx, |model| {
            if let Some(index) = model.entry_index(trigger) {
                model.delete(index);
            }
        });
    }

    fn rename_folder(&mut self, _: &keys::Rename, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.shown.folder.clone().filter(|folder| !folder.is_empty());
        if let Some(folder) = folder {
            self.stop_offering(window, cx);
            self.ask_name(dialogs::Naming::Rename(folder), window, cx);
        }
    }

    fn select_all(&mut self, _: &keys::SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        if self.shown.len() > 0 {
            self.set_current(None, cx);
            let shown = self.shown.clone();
            self.khipu.change(cx, |model| {
                model.start_picking();
                model.select_all(&shown.list, &shown.rows);
            });
        }
    }

    // The pointer, wherever it goes once it is pressed.

    fn pointer_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.press = None;
            if self.carry.as_ref().is_some_and(|carry| carry.is_held()) {
                self.let_go(cx);
            }
            self.drop_marquee(false, cx);
            return;
        }
        self.pull(event.position, cx);
        self.stretch_marquee(event.position, cx);
    }

    fn pointer_released(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(press) = self.press.take() {
            self.click(press, event, cx);
        }
        self.drop_carried(event, window, cx);
        self.drop_marquee(false, cx);
    }

    fn follow_pointer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let library = cx.entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let moved = library.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        moved.update(cx, |library, cx| library.pointer_moved(event, cx));
                    }
                });
                // On the way up, after whatever it was let go on.
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase.bubble() && event.button == MouseButton::Left {
                        library.update(cx, |library, cx| library.pointer_released(event, window, cx));
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }
}

impl Focusable for Library {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for Library {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.lay_out(window, cx);
        self.roll(window, cx);
        let margin = page_margin(window.viewport_size().width);
        div()
            .track_focus(&self.root)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .gap(APART)
            .px(margin)
            .py(margin - px(4.0))
            .on_action(cx.listener(Self::new_one))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::find))
            .on_action(cx.listener(Self::back))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::rename_folder))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::open_current))
            .on_action(cx.listener(Self::open_menu))
            .on_action(cx.listener(|library, _: &keys::Undo, _, cx| library.khipu.change(cx, |model| model.undo(false))))
            .on_action(cx.listener(|library, _: &keys::Redo, _, cx| library.khipu.change(cx, |model| model.redo())))
            .on_action(cx.listener(|library, _: &keys::Up, _, cx| library.walk(0, -1, cx)))
            .on_action(cx.listener(|library, _: &keys::Down, _, cx| library.walk(0, 1, cx)))
            .on_action(cx.listener(|library, _: &keys::Left, _, cx| library.walk(-1, 0, cx)))
            .on_action(cx.listener(|library, _: &keys::Right, _, cx| library.walk(1, 0, cx)))
            .child(self.header(window, cx))
            .child(self.search_row(window, cx))
            .children(self.offered(window, cx))
            .children(self.folder_bar(window, cx))
            .child(self.rows(window, cx))
            .child(self.follow_pointer(cx))
            .children(self.row_menu(window, cx))
            .children(self.move_dialog(window, cx))
            .children(self.name_dialog(window, cx))
    }
}
