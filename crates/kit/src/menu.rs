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

//! Menus: the lines of one, and the keyboard in it.
//!
//! The keyboard is on the menu as a whole, and one line is the lit one. The pointer and the keys move
//! the same light, so going on with either starts from where the other left it, and what is lit is
//! what Enter does: when the pointer goes, its light goes with it. Lines that cannot be chosen are
//! seen and passed over. A menu opened with the keyboard starts on its first line; one opened with
//! the pointer waits for it.
//!
//! [`Line`] is the same line outside a menu, for the lists inside a dialog.

use std::rc::Rc;

use gpui::{
    Action, AnyElement, App, Div, ElementId, FocusHandle, IntoElement, KeyDownEvent, Pixels, RenderOnce, Role, ScrollHandle, SharedString, Stateful, Toggled, Window,
    div, prelude::*, px,
};

use crate::glide::{Glide, Look};
use crate::glyph;
use crate::ground::on;
use crate::icon::Icon;
use crate::keys::{Down, First, Last, Left, NextControl, Pick, PreviousControl, Right, Up, inner_ring, is_keyed, shortcut};
use crate::label::{Ink, Label};
use crate::metrics::{GAP, ROW_GAP, TIGHT, control_height, grown};
use crate::popover::Popup;
use crate::scroll::Scrolling;
use crate::theme::Theme;
use crate::tip::Tipped;

const ICONS: Pixels = px(28.0);
/// Between a name and what is said at the end of its line.
const APART: Pixels = px(32.0);

type Run = Rc<dyn Fn(&mut Window, &mut App)>;

/// What a line says and does.
pub struct Item {
    name: SharedString,
    icon: Option<Icon>,
    checked: Option<bool>,
    detail: Option<SharedString>,
    tip: Option<SharedString>,
    action: Option<Box<dyn Action>>,
    danger: bool,
    disabled: bool,
    stays: bool,
    run: Option<Run>,
}

impl Item {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            icon: None,
            checked: None,
            detail: None,
            tip: None,
            action: None,
            danger: false,
            disabled: false,
            stays: false,
            run: None,
        }
    }

    pub fn icon(self, glyph: &'static str) -> Self {
        self.drawn(Icon::new(glyph))
    }

    /// An icon in a colour or a drawing of its own.
    pub fn drawn(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Makes it one that can be on, with a tick where its icon would be.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    /// Said quietly at the end of the line: a count, a file.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Only for the halves of a pair, whose names are short.
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    /// What it runs, unless [`Self::on_pick`] says otherwise. Its keys show at the end of the line.
    pub fn action(mut self, action: impl Action) -> Self {
        self.action = Some(Box::new(action));
        self
    }

    /// Erases something.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Choosing it leaves the menu open.
    pub fn stays(mut self) -> Self {
        self.stays = true;
        self
    }

    pub fn on_pick(mut self, run: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.run = Some(Rc::new(move |window, cx| run(&(), window, cx)));
        self
    }

    fn ink(&self) -> Ink {
        match self {
            Self { disabled: true, .. } => Ink::Disabled,
            Self { danger: true, .. } => Ink::Danger,
            _ => Ink::Text,
        }
    }

    fn mark(&mut self) -> Option<Icon> {
        match self.checked {
            Some(true) => Some(Icon::new(glyph::CHECK).drawn(0.875).ink(if self.disabled { Ink::Disabled } else { Ink::Accent })),
            _ => self.icon.take(),
        }
    }

    /// The whole of a line, or half of one.
    fn draw(&mut self, half: bool, cx: &App) -> Div {
        let keys = self.action.as_deref().and_then(|action| shortcut(action, cx));
        let line = div().relative().h(control_height(cx)).flex().items_center().px(ROW_GAP).text_color(self.ink().color(cx));
        let mark = self.mark();
        if half {
            return line.flex_1().justify_center().gap(GAP).children(mark).child(Label::new(self.name.clone()).silent());
        }
        let detail = self.detail.clone().or(keys).map(|detail| {
            let ink = if self.disabled { Ink::Disabled } else { Ink::Tertiary };
            div().flex_none().child(Label::caption(detail).silent().ink(ink))
        });
        let words = div().flex_1().min_w_0().flex().items_baseline().gap(APART);
        line.child(div().flex_none().w(grown(ICONS, cx)).children(mark))
            .child(words.child(div().flex_1().min_w_0().child(Label::new(self.name.clone()).silent().truncate().whole("item-name"))).children(detail))
    }
}

/// What a menu remembers while it is open.
#[derive(Default)]
pub(crate) struct Lines {
    lit: Option<usize>,
    /// It is the pointer that lit it, and it is still there.
    pointed: bool,
    /// The keyboard has opened it, and it has not been drawn yet.
    keyed: bool,
    drawn: bool,
    glide: Glide,
    pub scroll: ScrollHandle,
}

impl Lines {
    pub fn opened(keyed: bool) -> Self {
        Self { keyed, ..Self::default() }
    }

    #[cfg(test)]
    pub fn lit(&self) -> Option<usize> {
        self.lit
    }
}

enum Entry {
    Item(Item),
    Pair(Item, Item),
    Line,
    Own(AnyElement),
}

/// The lines of a menu, in the order they are said.
pub struct Menu {
    popup: Popup,
    name: Option<SharedString>,
    /// One of its lines is the chosen one: it is the list of a drop-down.
    choices: bool,
    entries: Vec<Entry>,
    /// How many of the first ones scroll, and up to what height.
    scrolls: Option<(usize, Pixels)>,
    /// Where the keyboard starts, if not on the first.
    start: Option<usize>,
}

/// A line the keyboard can be on.
struct Stop {
    letter: Option<char>,
    enabled: bool,
    paired: bool,
    /// Which of the things that scroll holds it.
    child: Option<usize>,
    run: Run,
}

impl Menu {
    pub(crate) fn new(popup: &Popup) -> Self {
        Self { popup: popup.clone(), name: None, choices: false, entries: Vec::new(), scrolls: None, start: None }
    }

    /// What Narrator calls it. One that a button opens is already called like its button.
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub(crate) fn choices(mut self) -> Self {
        self.choices = true;
        self
    }

    pub fn item(mut self, item: Item) -> Self {
        self.entries.push(Entry::Item(item));
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = Item>) -> Self {
        self.entries.extend(items.into_iter().map(Entry::Item));
        self
    }

    /// Two short ones side by side.
    pub fn pair(mut self, left: Item, right: Item) -> Self {
        self.entries.push(Entry::Pair(left, right));
        self
    }

    pub fn separator(mut self) -> Self {
        self.entries.push(Entry::Line);
        self
    }

    /// Anything else, such as a field that takes the place of a line.
    pub fn child(mut self, element: impl IntoElement) -> Self {
        self.entries.push(Entry::Own(element.into_any_element()));
        self
    }

    /// Everything said so far scrolls past `height`, and what comes after stays in sight.
    pub fn scrolling(mut self, height: Pixels) -> Self {
        self.scrolls = Some((self.entries.len(), height));
        self
    }

    /// The line the keyboard starts on.
    pub(crate) fn start(mut self, line: Option<usize>) -> Self {
        self.start = line;
        self
    }

    fn stops(&self) -> Vec<Stop> {
        let last = self.scrolls.map_or(usize::MAX, |(last, _)| last);
        let mut stops = Vec::new();
        for (i, entry) in self.entries.iter().enumerate() {
            let child = (i < last).then_some(i);
            let mut stop = |item: &Item, paired| {
                stops.push(Stop {
                    letter: item.name.chars().flat_map(char::to_lowercase).next(),
                    enabled: !item.disabled,
                    paired,
                    child,
                    run: run(&self.popup, item),
                });
            };
            match entry {
                Entry::Item(item) => stop(item, false),
                Entry::Pair(left, right) => {
                    stop(left, true);
                    stop(right, true);
                }
                Entry::Line | Entry::Own(_) => {}
            }
        }
        stops
    }

    /// Puts it all in `root`, which is what has the keyboard.
    pub(crate) fn fill(self, root: Div, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let (popup, left, stops) = (self.popup.clone(), self.popup.clone(), Rc::new(self.stops()));
        let (lit, glide, scroll) = popup.0.update(cx, |state, _| {
            let lines = &mut state.lines;
            if !std::mem::replace(&mut lines.drawn, true) {
                let start = self.start.or_else(|| lines.keyed.then(|| walk(&stops, None, 1)).flatten());
                lines.lit = start;
                if let Some(child) = start.and_then(|start| stops.get(start)?.child) {
                    lines.scroll.scroll_to_item(child);
                }
            }
            if lines.pointed && !window.last_input_was_keyboard() {
                lines.lit = lines.glide.at(window.mouse_position());
            }
            // The menu is made anew in every frame: the line may no longer be there.
            lines.lit = lines.lit.filter(|lit| *lit < stops.len());
            (lines.lit, lines.glide.clone(), lines.scroll.clone())
        });
        glide.tell(lit);

        let count = stops.len();
        let (whole, part) = if self.choices { (Role::ListBox, Role::ListBoxOption) } else { (Role::Menu, Role::MenuItem) };
        let mut key = 0;
        let mut line = |mut item: Item, half: bool, cx: &App| {
            let (i, stop) = (key, stops.get(key));
            key += 1;
            let line = on(glide.lit(i, cx), || {
                item.draw(half, cx)
                    .children(stop.filter(|stop| stop.enabled).map(|_| glide.target(i)))
                    .id(("line", i))
                    .map(|el| describe(el, &item, part))
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(count)
                    .when(lit == Some(i), |el| el.aria_active_descendant())
                    .when_some(stop.filter(|stop| stop.enabled).map(|stop| stop.run.clone()), |el, run| el.on_click(move |_, window, cx| run(window, cx)))
            });
            match item.tip {
                Some(tip) => Tipped::new(("tip", i), tip).flex_1().flex().child(line).into_any_element(),
                None => line.into_any_element(),
            }
        };
        let hairline = Theme::of(cx).palette.hairline;
        let mut drawn: Vec<AnyElement> = Vec::new();
        for entry in self.entries {
            drawn.push(match entry {
                Entry::Item(item) => line(item, false, cx),
                Entry::Pair(left, right) => {
                    let (left, right) = (line(left, true, cx), line(right, true, cx));
                    div().flex().gap(TIGHT).child(left).child(right).into_any_element()
                }
                Entry::Line => div().py(TIGHT).px(px(2.0)).child(div().h(px(1.0)).bg(hairline)).into_any_element(),
                Entry::Own(element) => element,
            });
        }
        let pinned = drawn.split_off(self.scrolls.map_or(drawn.len(), |(first, _)| first));
        let most = self.scrolls.map(|(_, height)| height);
        let scrolled = Scrolling::new("lines", &scroll).when_some(most, |el, most| el.max_h(most)).children(drawn);
        let group = div().flex().flex_col().min_h_0().child(scrolled).children(pinned.into_iter().map(|line| div().flex_none().child(line)));

        keyboard(root, &popup, &stops)
            .p(TIGHT)
            .id("menu")
            .role(whole)
            .when_some(self.name, |el, name| el.aria_label(name))
            .on_mouse_move(move |_, _, cx| point(&popup, true, cx))
            .on_hover(move |over, _, cx| {
                if !over {
                    point(&left, false, cx);
                }
            })
            .child(glide.under(Look::controls(&Theme::of(cx).palette), group))
    }
}

fn run(popup: &Popup, item: &Item) -> Run {
    let (popup, stays, run) = (popup.clone(), item.stays, item.run.clone());
    let action = item.action.as_ref().map(|action| action.boxed_clone());
    Rc::new(move |window, cx| {
        // First, so that whatever it opens knows who had the keyboard.
        if !stays {
            popup.close(window, cx);
        }
        match (&run, &action) {
            (Some(run), _) => run(window, cx),
            (None, Some(action)) => window.dispatch_action(action.boxed_clone(), cx),
            (None, None) => {}
        }
    })
}

/// The pointer has come over the menu, or gone. What the keyboard lit stays when it goes.
fn point(popup: &Popup, on: bool, cx: &mut App) {
    popup.0.update(cx, |state, cx| {
        if std::mem::replace(&mut state.lines.pointed, on) != on {
            state.lines.lit = None;
            cx.notify();
        }
    });
}

/// What Narrator says of a line.
fn describe(el: Stateful<Div>, item: &Item, role: Role) -> Stateful<Div> {
    let el = el
        .aria_label(item.tip.clone().unwrap_or_else(|| item.name.clone()))
        .when_some(item.detail.clone(), |el, detail| el.aria_description(detail))
        .aria_disabled(item.disabled);
    match (role, item.checked) {
        (Role::ListBoxOption, checked) => el.role(role).aria_selected(checked.unwrap_or_default()),
        (role, None) => el.role(role),
        (role, Some(on)) => {
            let role = if role == Role::MenuItem { Role::MenuItemCheckBox } else { role };
            el.role(role).aria_toggled(if on { Toggled::True } else { Toggled::False })
        }
    }
}

/// The next line that can be chosen, coming round again. `None` if there is none.
fn walk(stops: &[Stop], from: Option<usize>, step: isize) -> Option<usize> {
    let count = stops.len() as isize;
    let from = from.map_or(if step > 0 { -1 } else { count }, |from| from as isize);
    (1..=count).map(|i| (from + step * i).rem_euclid(count) as usize).find(|i| stops[*i].enabled)
}

fn keyboard(root: Div, popup: &Popup, stops: &Rc<Vec<Stop>>) -> Div {
    // While a field inside the menu has the keyboard, its keys are its own.
    let go = |to: fn(&[Stop], Option<usize>) -> Option<usize>| {
        let (popup, stops) = (popup.clone(), stops.clone());
        move |window: &mut Window, cx: &mut App| {
            if !popup.focus(cx).is_focused(window) {
                return cx.propagate();
            }
            light(&popup, &stops, |lit| to(&stops, lit), cx);
        }
    };
    // Tab goes on like the arrows: there is nowhere else to go while it is open.
    let (up, back) = (go(|stops, lit| walk(stops, lit, -1)), go(|stops, lit| walk(stops, lit, -1)));
    let (down, on) = (go(|stops, lit| walk(stops, lit, 1)), go(|stops, lit| walk(stops, lit, 1)));
    let (first, last) = (go(|stops, _| walk(stops, None, 1)), go(|stops, _| walk(stops, None, -1)));
    let (left, right) = (go(|stops, lit| across(stops, lit, -1)), go(|stops, lit| across(stops, lit, 1)));
    let (picking, picked) = (popup.clone(), stops.clone());
    let (typing, typed) = (popup.clone(), stops.clone());
    root.on_action(move |_: &Up, window, cx| up(window, cx))
        .on_action(move |_: &Down, window, cx| down(window, cx))
        .on_action(move |_: &PreviousControl, window, cx| back(window, cx))
        .on_action(move |_: &NextControl, window, cx| on(window, cx))
        .on_action(move |_: &First, window, cx| first(window, cx))
        .on_action(move |_: &Last, window, cx| last(window, cx))
        .on_action(move |_: &Left, window, cx| left(window, cx))
        .on_action(move |_: &Right, window, cx| right(window, cx))
        .on_action(move |_: &Pick, window, cx| {
            if !picking.focus(cx).is_focused(window) {
                return cx.propagate();
            }
            let lit = picking.0.read(cx).lines.lit;
            if let Some(stop) = lit.and_then(|lit| picked.get(lit)).filter(|stop| stop.enabled) {
                let run = stop.run.clone();
                run(window, cx);
            }
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let stroke = &event.keystroke;
            let letter = stroke.key_char.as_ref().and_then(|typed| typed.chars().flat_map(char::to_lowercase).next());
            if letter.is_none() || stroke.modifiers.control || stroke.modifiers.alt || !typing.focus(cx).is_focused(window) {
                return;
            }
            let next = |lit: Option<usize>| {
                let from = lit.map_or(0, |lit| lit + 1);
                (0..typed.len()).map(|i| (from + i) % typed.len()).find(|i| typed[*i].enabled && typed[*i].letter == letter).or(lit)
            };
            light(&typing, &typed, next, cx);
            cx.stop_propagation();
        })
}

/// The other one of a pair. Anywhere else, left and right say nothing.
fn across(stops: &[Stop], lit: Option<usize>, step: isize) -> Option<usize> {
    let to = lit.filter(|lit| stops.get(*lit).is_some_and(|stop| stop.paired)).and_then(|lit| lit.checked_add_signed(step));
    to.filter(|to| stops.get(*to).is_some_and(|stop| stop.paired && stop.enabled)).or(lit)
}

fn light(popup: &Popup, stops: &[Stop], to: impl FnOnce(Option<usize>) -> Option<usize>, cx: &mut App) {
    popup.0.update(cx, |state, cx| {
        let lines = &mut state.lines;
        lines.lit = to(lines.lit);
        lines.pointed = false;
        if let Some(child) = lines.lit.and_then(|lit| stops.get(lit)?.child) {
            lines.scroll.scroll_to_item(child);
        }
        cx.notify();
    });
}

/// A line of a list inside a dialog, with the look of a menu's.
#[derive(IntoElement)]
pub struct Line {
    id: ElementId,
    item: Item,
    glide: (Glide, usize),
    lit: bool,
    tabbed: bool,
}

impl Line {
    /// Line `key` of the group that shares this highlight.
    pub fn new(id: impl Into<ElementId>, item: Item, glide: &Glide, key: usize) -> Self {
        Self { id: id.into(), item, glide: (glide.clone(), key), lit: false, tabbed: false }
    }

    /// The one the arrows are on while the keyboard is on what holds the list, or in the field that
    /// filters it. Light it with [`Glide::set_keyed`]. Narrator goes with it in the first case, and
    /// in the second with what [`crate::TextField::lit`] says.
    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    /// Lets Tab stop at it.
    pub fn tabbed(mut self) -> Self {
        self.tabbed = true;
        self
    }
}

impl RenderOnce for Line {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (glide, key) = self.glide;
        let focus: Option<FocusHandle> =
            self.tabbed.then(|| window.use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone().tab_stop(!self.item.disabled));
        let keyed = focus.as_ref().is_some_and(|focus| is_keyed(focus, window));
        let beside = self.lit && !focus.as_ref().is_some_and(|focus| focus.is_focused(window));
        let role = if self.item.checked.is_some() { Role::CheckBox } else { Role::ListBoxOption };
        on(glide.lit(key, cx), || {
            self.item.draw(false, cx).children((!self.item.disabled).then(|| glide.target(key)))
                .id(self.id)
                .children(keyed.then(|| inner_ring(cx)))
                .map(|el| describe(el, &self.item, role))
                .aria_selected(self.lit)
                .when(beside, |el| el.aria_active_descendant())
                // So that Enter is this line's, and not the dialog's.
                .when_some(focus, |el, focus| el.track_focus(&focus).key_context("Button"))
                .when_some(self.item.run.filter(|_| !self.item.disabled), |el, run| el.on_click(move |_, window, cx| run(window, cx)))
        })
    }
}
