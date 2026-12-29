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

//! The list: its rows in their places, what each answers to, and the arrows that walk it. What is over
//! them all, in their same coordinates, is drawn by [`Library::over_rows`]: the rows on their way and
//! the box dragged to choose several.
//!
//! The press on a row is followed here and in [`super::drag`] instead of being a click of GPUI's: it
//! stays a click however long it is held, until it has gone far enough to pull the row out.

use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, Entity, Hsla, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, Role, SharedString, Toggled,
    UniformListDecoration, Window, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, size, uniform_list,
};
use khipu_kit::keys::is_keyed;
use khipu_kit::metrics::{GAP, WIDE, control_height};
use khipu_kit::motion::{ARRIVE, risen};
use khipu_kit::{Button, Icon, Ink, Label, Look as Highlight, Scrolling, Theme, glyph};

use super::face::{self, Dress};
use super::plan::{Area, Look};
use super::{Entry, Library, drag};
use crate::app::{Kind, words};
use crate::screens::keys;

/// The lines that come one by one the first time. Those after them come with the last.
const COMING: usize = 40;
/// How far from its ends the list starts to go out of sight.
const TOP_FADE: Pixels = px(16.0);
const BOTTOM_FADE: Pixels = px(24.0);

impl Library {
    pub(super) fn rows(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Theme::of(cx).palette;
        let model = self.khipu.model.read(cx);
        let text_over = model.text_over;
        let name = words::text(model, "Expansiones", "Expansions", "Mga expansion", "विस्तार");
        self.text_over.to(f32::from(text_over), ARRIVE);
        let text_over = self.text_over.frame(window, cx).clamp(0.0, 1.0);
        let shown = self.fade.frame(window, cx).clamp(0.0, 1.0);
        self.coming = self.entrance.as_mut().map_or_else(Vec::new, |entrance| entrance.frame(COMING, window, cx));
        if self.coming.iter().all(|share| *share == 1.0) {
            self.entrance = None;
        }

        let count = self.shown.len();
        let after = if self.shown.is_searched() { control_height(cx) + GAP } else { px(0.0) };
        let lines = uniform_list("rows", self.plan.lines(count) + self.plan.spare(after), cx.processor(Self::lines))
            .px(WIDE)
            .with_decoration(Over(cx.entity()));
        let mut look = Highlight::rows(&p);
        if self.is_busy() {
            // What is held, or the box, says where it is by itself.
            (look.wash, look.pressed) = (Hsla::transparent_black(), Hsla::transparent_black());
        }
        let scrolling = Scrolling::rows("list", &self.scroll, lines).size_full();
        let above = (-self.scroll.0.borrow().base_handle.offset().y / TOP_FADE).clamp(0.0, 1.0);
        let page = Theme::of(cx).page();
        let fades = (!p.contrast && page.a > 0.0).then(|| [edge(page, above, true), edge(page, 1.0, false)]);
        // Mica has no colour to melt into. The foot of the list is the foot of the window.
        let line = (page.a == 0.0).then(|| div().absolute().top_0().left(WIDE).right(WIDE).h(px(1.0)).bg(p.hairline.opacity(above)));

        div()
            .flex_1()
            .min_h_0()
            .relative()
            .mx(-WIDE)
            .child(
                div()
                    .size_full()
                    .opacity(shown)
                    .child(self.glide.under(look, scrolling))
                    .track_focus(&self.list.clone().tab_stop(count > 0))
                    .id("expansions")
                    .role(Role::ListBox)
                    .aria_label(name)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed_beside)),
            )
            .children(fades.into_iter().flatten())
            .children(line)
            // Whole, over the rows that fade under it.
            .children((text_over > 0.0).then(|| div().absolute().top_0().bottom(WIDE).left(WIDE).right(WIDE).child(face::accent_wash(text_over, true, &p))))
            .children((count == 0).then(|| self.nothing(shown, cx)))
            .child(self.in_hand(window, cx))
    }

    /// Something is held or drawn over the rows, which then answer nothing.
    pub(super) fn is_busy(&self) -> bool {
        self.carry.is_some() || self.marquee.is_open()
    }

    fn lines(&mut self, lines: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let columns = self.plan.columns;
        lines
            .map(|line| {
                let places = line * columns..((line + 1) * columns).min(self.shown.len());
                let whole = div().relative().w_full().h(self.plan.pitch).children(places.map(|place| self.row(place, window, cx)));
                match self.coming.get(line) {
                    Some(share) => risen(whole, *share).into_any_element(),
                    None => whole.into_any_element(),
                }
            })
            .collect()
    }

    fn row(&mut self, place: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let entry = self.shown.entry(place);
        let trigger = entry.trigger.clone();
        // Two may have the same trigger, and then only the first is where its trigger says.
        let copy = if self.shown.place_of(&trigger) == Some(place) { 0 } else { place + 1 };
        let away = copy == 0 && (self.travel.has(&trigger) || self.carry.as_ref().is_some_and(|carry| carry.has(&trigger)));
        let dress = self.dress(&entry, window, cx);
        let model = self.khipu.model.read(cx);
        let (picking, said) = (model.picking, face::spoken(model, &entry));
        let lead = self.lead(cx) == Some(place);
        let light = self.carry.as_mut().map_or(0.0, |carry| carry.light(&trigger, window, cx));
        let pointed = (!self.is_busy() && self.glide.lit(place, cx)) || (light >= 0.5 && Theme::of(cx).palette.contrast);
        let dress = Dress { keyed: lead && is_keyed(&self.list, window), pointed, ..dress };
        let mark = match dress.plan.look {
            Look::Grid => None,
            // Its line goes with it.
            _ if self.travel.has(&trigger) => None,
            _ if self.coming.get(place).is_some_and(|share| *share < 1.0) => (place > 0).then(|| line_above(cx).into_any_element()),
            _ if dress.is_filled() && !self.carry.as_ref().is_some_and(|carry| carry.is_held() && carry.has(&trigger)) => Some(self.glide.filled(place).into_any_element()),
            _ => Some(self.glide.target(place).into_any_element()),
        };
        let light = (light > 0.0 && !Theme::of(cx).palette.contrast).then(|| face::accent_wash(light, true, &Theme::of(cx).palette));
        let naming = self.pairing.as_ref().is_some_and(|pairing| pairing.is_on(&trigger));
        let content = match naming {
            true => Some(self.pairing_row(&entry, &dress, window, cx)),
            false => (!away).then(|| face::face(&entry, &dress, cx).into_any_element()),
        };
        let at = self.plan.place(place);
        div()
            .absolute()
            .left(at.left())
            .top_0()
            .w(at.size.width)
            .h(at.size.height)
            .children(mark)
            .children(content)
            .children(light)
            .id((SharedString::from(&trigger), copy))
            .role(if picking { Role::CheckBox } else { Role::ListBoxOption })
            .aria_label(said)
            .aria_position_in_set(place + 1)
            .aria_size_of_set(self.shown.len())
            .map(|el| match dress.ticked {
                Some(on) => el.aria_toggled(if on { Toggled::True } else { Toggled::False }),
                None => el.aria_selected(dress.current > 0.0),
            })
            .when(lead && self.list.is_focused(window), |el| el.aria_active_descendant())
            .when(dress.plan.look == Look::Grid, |el| {
                let trigger = trigger.clone();
                el.on_hover(cx.listener(move |library, over: &bool, _, cx| {
                    if *over {
                        library.over = Some(trigger.clone());
                    } else if library.over.as_ref() == Some(&trigger) {
                        library.over = None;
                    }
                    cx.notify();
                }))
            })
            .when(!naming, |el| {
                let (held, asked) = (entry.clone(), trigger.clone());
                el.on_mouse_down(MouseButton::Left, cx.listener(move |library, event: &MouseDownEvent, _, _| library.press_row(&held, place, event)))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |library, event: &MouseDownEvent, window, cx| library.ask_row(&asked, event.position, window, cx)))
                    // Narrator's own click, which has no press before it.
                    .on_click(cx.listener(move |library, event: &ClickEvent, _, cx| {
                        if !matches!(event, ClickEvent::Mouse(_)) {
                            library.use_row(place, cx);
                        }
                    }))
            })
            .into_any_element()
    }

    /// What is to be said of a row in this frame, besides what it says itself.
    pub(super) fn dress(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) -> Dress {
        let trigger = &entry.trigger;
        let busy = self.is_busy();
        let subject = self.subject(cx);
        let model = self.khipu.model.read(cx);
        let selected = model.selected.contains(trigger);
        let ticked = model.picking.then_some(selected);
        let query = model.search.trim().to_lowercase();
        let form_tip = (!busy).then(|| super::filter::kind_name(model, Kind::Questions));
        let current = match &subject {
            Some(subject) => subject == trigger,
            None => self.khipu.memory.library.read(cx).current.as_ref() == Some(trigger),
        };
        let raised = self.over.as_ref() == Some(trigger) && !busy;
        let current = self.marks.level(trigger, current, window, cx);
        let raised = self.raised.level(trigger, raised, window, cx);
        let lit = self.lit(trigger, window, cx);
        Dress { plan: self.plan, query, ticked, selected, current, lit, raised, pointed: false, keyed: false, form_tip }
    }

    /// The row that something open is about. It is marked as the current one, which gives its mark up.
    fn subject(&self, cx: &App) -> Option<String> {
        self.menu_of.clone().filter(|_| self.menu.is_open(cx)).or_else(|| self.dialogs.subject())
    }

    /// Where Tab comes into the list: the current row, or the first.
    pub(super) fn lead(&self, cx: &App) -> Option<usize> {
        let current = self.khipu.memory.library.read(cx).current.as_ref().and_then(|trigger| self.shown.place_of(trigger));
        current.or((self.shown.len() > 0).then_some(0))
    }

    /// Three kinds of nothing, which must not be taken for each other.
    fn nothing(&self, shown: f32, cx: &Context<Self>) -> impl IntoElement + use<> {
        let model = self.khipu.model.read(cx);
        let (t, now) = (model.t(), &self.shown);
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);
        let (title, hint) = if now.list.total_entries == 0 {
            (t.empty_title, Some(t.empty_hint))
        } else if now.is_searched() {
            (t.no_matches, None)
        } else if now.kind.is_some() {
            (
                text("Aquí no hay ninguna de este tipo.", "There are none of this kind here.", "Walang ganitong uri rito.", "यहाँ इस तरह का कोई नहीं है।"),
                None,
            )
        } else if now.favorites {
            (
                text("Aquí no hay favoritos todavía.", "No favorites here yet.", "Wala pang paborito rito.", "यहाँ अभी कोई पसंदीदा नहीं है।"),
                Some(text(
                    "Abre una expansión y toca su estrella.",
                    "Open an expansion and click its star.",
                    "Buksan ang isang expansion at i-click ang bituin nito.",
                    "कोई विस्तार खोलें और उसके तारे पर क्लिक करें।",
                )),
            )
        } else {
            match now.folder.as_deref() {
                Some("") => (
                    text(
                        "Todas tus expansiones están en alguna carpeta.",
                        "Every expansion is filed in a folder.",
                        "Nasa folder na ang lahat ng expansion mo.",
                        "आपके सभी विस्तार किसी फ़ोल्डर में हैं।",
                    ),
                    None,
                ),
                Some(_) => (
                    text("Esta carpeta está vacía.", "This folder is empty.", "Walang laman ang folder na ito.", "यह फ़ोल्डर खाली है।"),
                    Some(text(
                        "Con todas a la vista, arrastra una expansión y suéltala en esta carpeta, o usa Mover en su clic derecho.",
                        "With all of them in view, drag an expansion and drop it on this folder, or right-click it and choose Move.",
                        "Habang nakikita ang lahat, i-drag ang isang expansion at bitawan ito sa folder na ito, o i-right-click ito at piliin ang Ilipat.",
                        "जब सभी दिख रहे हों, किसी विस्तार को खींचकर इस फ़ोल्डर पर छोड़ें, या उस पर दायाँ क्लिक करके “ले जाएँ” चुनें।",
                    )),
                ),
                None => (t.no_matches, None),
            }
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .opacity(shown)
            .py(px(48.0))
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(px(8.0))
            // A folder found by its name says more than that no expansion was.
            .when(now.is_searched() && self.is_offering(cx), |el| el.invisible())
            .child(div().max_w(px(440.0)).child(Label::new(title).ink(Ink::Secondary).wrap().spoken("nothing")))
            .children(hint.map(|hint| div().max_w(px(440.0)).child(Label::caption(hint).ink(Ink::Secondary).wrap().spoken("hint"))))
            .children(now.is_searched().then(|| self.clear_button(cx)))
    }

    /// After the last that was found, or in place of them all.
    fn clear_button(&self, cx: &Context<Self>) -> Div {
        let button = Button::new("clear results", self.clear_name(cx))
            .subtle()
            .focus(&self.clear.0)
            .leading(Icon::new(glyph::CLOSE).size(px(12.0)))
            .on_click(cx.listener(|library, _, window, cx| library.clear_search(window, cx)));
        // Its press does not start a box.
        let button = div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(button);
        div().flex().justify_center().child(button)
    }

    // What the pointer does.

    fn press_row(&mut self, entry: &Entry, place: usize, event: &MouseDownEvent) {
        let corner = self.area.get().origin + self.plan.place(place).origin;
        self.press = Some(drag::Press { row: entry.clone(), place, at: event.position, hold: event.position - corner, clicks: event.click_count });
    }

    /// The same press reaches the list from its rows: only one between them is its own.
    fn pressed_beside(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let at = event.position - self.area.get().origin;
        if self.press.is_none() && self.plan.at(at, self.shown.len()).is_none() {
            self.set_current(None, cx);
            self.start_marquee(at, event.modifiers.control, cx);
        }
    }

    pub(super) fn click(&mut self, press: drag::Press, event: &MouseUpEvent, cx: &mut Context<Self>) {
        let (ctrl, shift) = (event.modifiers.control, event.modifiers.shift);
        if self.shown.place_of(&press.row.trigger).is_none() {
            return;
        }
        if press.clicks >= 2 {
            self.open(&press.row.trigger, cx);
        } else if ctrl || shift {
            self.tick(&press.row.trigger, ctrl, shift, cx);
        } else {
            self.use_row(press.place, cx);
        }
    }

    fn tick(&mut self, trigger: &str, ctrl: bool, shift: bool, cx: &mut Context<Self>) {
        self.set_current(None, cx);
        let order = if shift { self.shown.triggers() } else { Vec::new() };
        self.khipu.change(cx, |model| model.click_select(trigger, ctrl, shift, &order));
    }

    fn open(&mut self, trigger: &str, cx: &mut Context<Self>) {
        self.set_current(Some(trigger.to_owned()), cx);
        self.khipu.change(cx, |model| model.start_editing(trigger));
    }

    /// Ticks it while several are being chosen, and otherwise opens it.
    fn use_row(&mut self, place: usize, cx: &mut Context<Self>) {
        if place >= self.shown.len() {
            return;
        }
        let trigger = self.shown.entry(place).trigger.clone();
        if self.khipu.model.read(cx).picking {
            self.khipu.change(cx, |model| model.click_select(&trigger, true, false, &[]));
        } else {
            self.open(&trigger, cx);
        }
    }

    // What the keyboard does.

    pub(super) fn open_current(&mut self, _: &keys::Open, window: &mut Window, cx: &mut Context<Self>) {
        let on = if self.list.is_focused(window) { self.lead(cx) } else { self.current(cx).and_then(|trigger| self.shown.place_of(&trigger)) };
        if let Some(place) = on {
            self.use_row(place, cx);
        }
    }

    /// Goes to the row beside the current one. In a grid, up and down are a whole line.
    pub(super) fn walk(&mut self, across: isize, down: isize, cx: &mut Context<Self>) {
        let (count, columns) = (self.shown.len(), self.plan.columns as isize);
        if count == 0 || (across != 0 && self.plan.look != Look::Grid) {
            return;
        }
        let last = count as isize - 1;
        let to = match self.current(cx).and_then(|trigger| self.shown.place_of(&trigger)) {
            None if down < 0 => last,
            None => 0,
            Some(place) => {
                let (place, to) = (place as isize, place as isize + across + down * columns);
                match to {
                    ..0 => place,
                    // Under it there is no card, but there is still a line.
                    to if to > last && place / columns < last / columns => last,
                    to if to > last => place,
                    to => to,
                }
            }
        };
        self.go_to(to as usize, cx);
    }

    /// What goes over the rows and moves with them. Told where they are, it goes to the one asked for.
    fn over_rows(&mut self, rows: Bounds<Pixels>, scrolled: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.area.set(Area { view: Bounds::new(rows.origin - scrolled, rows.size), origin: rows.origin });
        if let Some(place) = self.reveal.take() {
            let at = self.plan.place(place);
            // Clear of what floats over the foot, if there is room for it.
            let height = (at.size.height + self.plan.foot).min(rows.size.height).max(at.size.height);
            window.request_autoscroll(Bounds::new(rows.origin + at.origin, size(at.size.width, height)));
        }
        let going = self.travel.frame(&self.plan, window, cx);
        let mut over = div().size_full().relative();
        for going in going {
            let dress = Dress { form_tip: None, ..self.dress(&going.row, window, cx) };
            let lined = self.plan.look != Look::Grid && going.surface == 0.0 && !dress.is_filled() && self.shown.place_of(&going.row.trigger) != Some(0);
            let row = div()
                .absolute()
                .left(going.at.x)
                .top(going.at.y)
                .w(self.plan.size.width)
                .h(self.plan.size.height)
                .opacity(going.here)
                .children((going.surface > 0.0).then(|| face::surface(going.surface, cx)))
                .children(lined.then(|| line_above(cx)))
                .child(face::face(&going.row, &dress, cx))
                .id((SharedString::from(&going.row.trigger), 0usize));
            over = over.child(row);
        }
        let count = self.shown.len();
        let keyed = count > 0 && is_keyed(&self.clear.0, window);
        let came = keyed && !std::mem::replace(&mut self.clear.1, keyed);
        self.clear.1 = keyed;
        let clear = (count > 0 && self.shown.is_searched()).then(|| {
            // It asks after the button's own ring, which would leave it under what floats over the foot.
            let ask = came.then(|| canvas(|at, window, _| window.request_autoscroll(at), |_, _, _, _| {}).absolute().inset_0());
            let whole = self.clear_button(cx).absolute().top(self.plan.end(count)).left_0().right_0();
            whole.pt(GAP).pb(self.plan.foot).children(ask)
        });
        over.children(clear).children(self.box_drawn(window, cx)).into_any_element()
    }
}

struct Over(Entity<Library>);

impl UniformListDecoration for Over {
    fn compute(
        &self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        scrolled: Point<Pixels>,
        _: Pixels,
        _: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.0.update(cx, |library, cx| library.over_rows(bounds, scrolled, window, cx))
    }
}

/// The line between a row that is on its way and the one above.
fn line_above(cx: &App) -> Div {
    div().absolute().top_0().left_0().right_0().h(px(1.0)).bg(Theme::of(cx).palette.hairline)
}

/// The list goes out of sight little by little, instead of with half a word at the edge.
fn edge(window: Hsla, share: f32, top: bool) -> impl IntoElement {
    let height = if top { TOP_FADE } else { BOTTOM_FADE };
    let fade = linear_gradient(if top { 180.0 } else { 0.0 }, linear_color_stop(window.opacity(share), 0.0), linear_color_stop(window.opacity(0.0), 1.0));
    div().absolute().left(WIDE).right(WIDE).h(height).bg(fade).map(|el| if top { el.top_0() } else { el.bottom_0() })
}
