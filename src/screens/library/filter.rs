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

//! The field over the list: what is looked for, and in which folder, of which kind and whether only the
//! starred. Everything that narrows the list is in it.
//!
//! What can narrow it further is offered under the field while it is written in ([`Library::offer`]), and
//! what already does stands inside, ahead of the letters, until it is let go of. The model has the last
//! word on it: a token is only how `AppState::folder`, `AppState::kind` and `AppState::favorites_only` are
//! drawn, whoever changed them.
//!
//! The keyboard stays in the field. Down goes into what is offered, the arrows walk it, Enter takes
//! what is lit, and Backspace with nothing written lets go of the last token. Only Tab leaves it, from a
//! folder to what can be done with it ([`super::bar`]).

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

use gpui::{AnyElement, Bounds, Context, MouseButton, MouseDownEvent, Pixels, Point, ScrollHandle, Window, anchored, canvas, deferred, div, point, prelude::*, px};
use khipu_kit::metrics::{GAP, ROW_GAP, TIGHT, WIDE, control_height, grown, page_margin};
use khipu_kit::motion::{ARRIVE, LEAVE, Presence};
use khipu_kit::{Button, Chip, Face, Glide, Icon, Ink, Label, Lit, Look, Place, Popup, Scrolling, TextField, Theme, Tipped, glyph};

use super::Library;
use super::bar::Bar;
use crate::app::search::{Narrow, Narrowed};
use crate::app::{AppState, Kind, words};
use crate::screens::{keys, tokens};
use crate::yaml::model::MatchEntry;

const FIELD: (f32, f32) = (180.0, 480.0);
/// What is always left to write in, however long the name of the folder.
const WRITING: Pixels = px(120.0);
/// How high the folders are before they scroll: five lines and a half.
const FOLDERS: Pixels = px(196.0);
/// Over the panel it comes out of.
pub(super) const FLYING: usize = 60;

/// Something that can be picked under the field.
#[derive(Clone, PartialEq)]
enum What {
    Only(Narrow),
    NewFolder,
}

struct Choice {
    what: What,
    /// How many it would leave. Not while something is written, which goes when it is taken.
    count: Option<usize>,
    /// The folder that is being looked at.
    here: bool,
    /// A folder with nothing on in it.
    off: bool,
}

impl Choice {
    /// With the folders, or with what narrows whatever they show. Found by its name, it is all one.
    fn is_first_group(&self) -> bool {
        self.count.is_none() || matches!(self.what, What::Only(Narrow::Folder(_)))
    }
}

/// The place of each of the three, and where it was drawn.
#[derive(Default)]
struct Slot {
    token: Presence<Narrow>,
    at: Rc<Cell<Bounds<Pixels>>>,
    /// Where it comes from, while it is on its way.
    from: Option<Point<Pixels>>,
}

pub(super) struct Filter {
    panel: Popup,
    /// What is offered, which stays as it was while the panel goes.
    choices: Vec<Choice>,
    pub(super) lit: Option<usize>,
    /// The arrows are in what is offered, and not in the letters.
    walking: bool,
    /// The one under the pointer.
    over: Option<usize>,
    pub(super) bar: Bar,
    pub(super) glide: Glide,
    pub(super) scroll: ScrollHandle,
    /// The folder, the kind and the star.
    slots: [Slot; 3],
    /// Where what was just taken was.
    taken: Option<Point<Pixels>>,
}

impl Filter {
    pub fn new(window: &mut Window, cx: &mut Context<Library>) -> Self {
        Self {
            panel: Popup::beneath(cx),
            choices: Vec::new(),
            lit: None,
            walking: false,
            over: None,
            bar: Bar::new(window, cx),
            glide: Glide::default(),
            scroll: ScrollHandle::new(),
            slots: Default::default(),
            taken: None,
        }
    }

    /// Whether what is lit is where the pointer or the arrows are.
    pub(super) fn is_aimed(&self) -> bool {
        self.walking || self.lit.is_some() && self.lit == self.over
    }

    /// The arrows go on from what is lit, wherever the pointer is.
    pub(super) fn stay_on_lit(&mut self) {
        self.walking = self.lit.is_some();
    }

    /// The folder that one of what is offered is.
    pub(super) fn folder(&self, choice: usize) -> Option<&str> {
        match &self.choices.get(choice)?.what {
            What::Only(Narrow::Folder(name)) if !name.is_empty() => Some(name),
            _ => None,
        }
    }
}

impl What {
    fn name(&self, model: &AppState) -> String {
        match self {
            Self::Only(narrow) => narrow.name(model.settings.lang).to_owned(),
            Self::NewFolder => model.t().new_folder.to_owned(),
        }
    }

    fn icon(&self) -> &'static str {
        match self {
            Self::Only(narrow) => tokens::icon(narrow),
            Self::NewFolder => glyph::ADD,
        }
    }
}

impl Library {
    pub(super) fn is_narrowed(&self) -> bool {
        self.shown.folder.is_some() || self.shown.kind.is_some() || self.shown.favorites
    }

    /// The tokens as the model has them. `at_once`, with nothing seen to come.
    pub(super) fn follow_tokens(&mut self, at_once: bool, cx: &mut Context<Self>) {
        let model = self.khipu.model.read(cx);
        let wanted = Narrowed { folder: model.folder.clone(), kind: model.kind, favorites: model.favorites_only }.each();
        let taken = self.filter.taken.take();
        for (slot, wanted) in self.filter.slots.iter_mut().zip(wanted) {
            match wanted {
                None => slot.token.hide(),
                Some(token) if at_once => slot.token = Presence::of(token),
                Some(token) if slot.token.is_shown() && slot.token.content() == Some(&token) => {}
                Some(token) => {
                    if taken.is_some() {
                        slot.token = Presence::default();
                    }
                    slot.from = taken;
                    slot.token.show(token);
                }
            }
        }
    }

    /// What can be picked, for what is written.
    fn choices(&self, cx: &Context<Self>) -> Vec<Choice> {
        let model = self.khipu.model.read(cx);
        let typed = self.search.read(cx).text().trim();
        let (now, list) = (&self.shown, &self.shown.list);
        let folder = now.folder.as_deref();
        let folders = || list.folder_names.iter().map(|name| Narrow::Folder(name.clone()));
        let is_here = |narrow: &Narrow| matches!(narrow, Narrow::Folder(name) if folder == Some(name));
        let on: HashSet<_> = model.match_file.entries.iter().map(MatchEntry::trigger_str).filter(|trigger| !model.match_file.is_off(trigger)).filter_map(|trigger| model.settings.folder_of(trigger)).collect();
        let off = |narrow: &Narrow| matches!(narrow, Narrow::Folder(name) if list.folders.get(name).is_some_and(|info| info.count > 0) && !on.contains(name.as_str()));
        let choice = |narrow: Narrow, count| Choice { count, here: is_here(&narrow), off: off(&narrow), what: What::Only(narrow) };
        let kinds = Kind::ALL.into_iter().filter(|kind| now.kind != Some(*kind)).map(Narrow::Kind);
        let narrower = kinds.chain((!now.favorites).then_some(Narrow::Favorites));
        if !typed.is_empty() {
            let named = |narrow: &Narrow| words::begins(narrow.name(model.settings.lang), typed);
            let some = |narrow: &Narrow| match narrow {
                Narrow::Folder(name) => !name.is_empty() || model.has_any(Some(""), None, false),
                Narrow::Kind(kind) => model.has_any(folder, Some(*kind), now.favorites),
                Narrow::Favorites => model.has_any(folder, now.kind, true),
            };
            let loose = (folder != Some("")).then(|| Narrow::Folder(String::new()));
            let found = folders().filter(|narrow| !is_here(narrow)).chain(loose).chain(narrower).filter(|narrow| named(narrow) && some(narrow));
            return found.map(|narrow| choice(narrow, None)).collect();
        }
        let count = |narrow: &Narrow| match narrow {
            Narrow::Folder(name) => list.shown(Some(name), now.kind, now.favorites).len(),
            Narrow::Kind(kind) => list.shown(folder, Some(*kind), now.favorites).len(),
            Narrow::Favorites => list.shown(folder, now.kind, true).len(),
        };
        // The one being looked at is there too, for what can be done to it.
        let loose = (!list.ungrouped.is_empty()).then(|| Narrow::Folder(String::new()));
        let folders = folders().chain(loose).map(|narrow| (count(&narrow), narrow)).map(|(count, narrow)| choice(narrow, Some(count)));
        let new = Choice { what: What::NewFolder, count: None, here: false, off: false };
        // One that would leave none, or all of them, is no choice.
        let narrower = narrower.map(|narrow| (count(&narrow), narrow)).filter(|(count, _)| *count > 0 && *count < now.len());
        folders.chain([new]).chain(narrower.map(|(count, narrow)| choice(narrow, Some(count)))).collect()
    }

    /// Opens what is offered for what is written, or closes it if there is nothing to offer.
    pub(super) fn offer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices = self.choices(cx);
        if choices.is_empty() {
            return self.filter.panel.close(window, cx);
        }
        let open = self.filter.panel.is_open(cx);
        let same = choices.iter().map(|choice| &choice.what).eq(self.filter.choices.iter().map(|choice| &choice.what));
        self.filter.choices = choices;
        if !open || !same {
            self.filter.lit = self.first(cx);
            (self.filter.walking, self.filter.over) = (false, None);
            self.filter.bar.hide();
            self.filter.glide.jump();
            self.filter.scroll.set_offset(Point::default());
        }
        if !open {
            self.filter.panel.open(window, cx);
        }
        cx.notify();
    }

    pub(super) fn is_offering(&self, cx: &Context<Self>) -> bool {
        self.filter.panel.is_open(cx)
    }

    pub(super) fn stop_offering(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.filter.walking, self.filter.over) = (false, None);
        self.filter.bar.hide();
        self.filter.panel.close(window, cx);
    }

    /// What Enter takes before any arrow: the first that was found by its name.
    fn first(&self, cx: &Context<Self>) -> Option<usize> {
        (!self.search.read(cx).text().trim().is_empty()).then_some(0)
    }

    /// The panel follows what it is about while it is open.
    pub(super) fn follow_offer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_offering(cx) {
            self.offer(window, cx);
        }
    }

    pub(super) fn take_lit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(lit) = self.filter.lit.filter(|_| self.is_offering(cx)) {
            self.take(lit, window, cx);
        }
    }

    fn take(&mut self, choice: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(what) = self.filter.choices.get(choice).map(|choice| choice.what.clone()).filter(|_| self.is_offering(cx)) else {
            return;
        };
        self.stop_offering(window, cx);

        if matches!(&what, What::Only(Narrow::Folder(name)) if self.shown.folder.as_ref() == Some(name)) {
            // It is the one being looked at.
            return self.search.update(cx, |search, cx| search.focus(window, cx));
        }
        self.filter.taken = self.filter.glide.bounds(choice).map(|chip| chip.origin + point(px(0.0), (chip.size.height - Button::token_height(cx)) / 2.0));
        match what {
            What::NewFolder => {
                self.filter.taken = None;
                return self.ask_name(super::dialogs::Naming::Folder, window, cx);
            }
            // What was written was to find this.
            What::Only(narrow) => self.khipu.change(cx, |model| {
                model.search_for("");
                match narrow {
                    Narrow::Folder(name) => model.show_folder(Some(name)),
                    Narrow::Kind(kind) => model.show_kind(Some(kind)),
                    Narrow::Favorites => model.show_favorites(true),
                }
            }),
        }
        self.search.update(cx, |search, cx| search.focus(window, cx));
    }

    /// Lets go of a token. What is written stays.
    fn let_token_go(&mut self, slot: usize, cx: &mut Context<Self>) {
        self.khipu.change(cx, |model| match slot {
            0 => {
                let written = model.search.clone();
                model.show_folder(None);
                model.search_for(&written);
            }
            1 => model.show_kind(None),
            _ => model.show_favorites(false),
        });
    }

    fn drop_last(&mut self, _: &keys::DropToken, window: &mut Window, cx: &mut Context<Self>) {
        let shown = [self.shown.folder.is_some(), self.shown.kind.is_some(), self.shown.favorites];
        if let Some(last) = shown.iter().rposition(|shown| *shown) {
            self.let_token_go(last, cx);
            self.offer(window, cx);
        }
    }

    /// Up and down go by lines, since there are several in each.
    fn step_line(&mut self, under: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_offering(cx) {
            if under {
                self.offer(window, cx);
            }
            return;
        }
        let glide = &self.filter.glide;
        match self.filter.lit {
            Some(lit) if self.filter.walking || under => match glide.beside(lit, under) {
                Some(next) => self.walk_to(Some(next), window, cx),
                None if !under => self.walk_to(None, window, cx),
                None => self.walk_to(Some(lit), window, cx),
            },
            _ if under => self.walk_to(Some(0), window, cx),
            _ => {}
        }
    }

    fn step_along(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(lit) = self.filter.lit {
            let next = if on { (lit + 1).min(self.filter.choices.len().saturating_sub(1)) } else { lit.saturating_sub(1) };
            self.walk_to(Some(next), window, cx);
        }
    }

    /// Lights one from the keyboard and brings it into sight, or goes back to the letters.
    fn walk_to(&mut self, next: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.filter.walking = next.is_some();
        self.filter.lit = next.or_else(|| self.first(cx));
        let scrolls = |i: &usize| self.filter.choices.get(*i).is_some_and(Choice::is_first_group);
        if let Some(chip) = next.filter(scrolls).and_then(|next| self.filter.glide.bounds(next)) {
            let (scroll, view) = (&self.filter.scroll, self.filter.scroll.bounds());
            let by = (view.top() - chip.top()).max(px(0.0)) - (chip.bottom() - view.bottom()).max(px(0.0));
            scroll.set_offset(scroll.offset() + point(px(0.0), by));
        }
        self.follow_bar(window, cx);
        cx.notify();
    }

    /// Lights what is under the pointer, once everything it went over has said so: a folder says that it
    /// left before or after its icons say that it came.
    pub(super) fn settle_pointer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.defer_in(window, |library, window, cx| {
            if !library.is_offering(cx) {
                return;
            }
            if let Some(held) = library.filter.bar.held(window, cx) {
                (library.filter.lit, library.filter.over) = (Some(held), Some(held));
            } else if library.filter.over.is_some() {
                (library.filter.lit, library.filter.walking) = (library.filter.over, false);
            } else if !library.filter.walking {
                library.filter.lit = library.first(cx);
            }
            library.follow_bar(window, cx);
            cx.notify();
        });
    }

    /// Empties the field, of tokens too, and leaves the keyboard in it, ready for another search.
    pub(super) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_offering(window, cx);
        self.khipu.change(cx, |model| model.show_everything());
        self.search.update(cx, |search, cx| search.focus(window, cx));
    }

    /// The cross at the end of the field, there while there is something in it.
    fn cross(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let full = !self.search.read(cx).text().is_empty() || self.is_narrowed();
        self.crossed.to(f32::from(full), if full { ARRIVE } else { LEAVE });
        let share = self.crossed.frame(window, cx).clamp(0.0, 1.0);
        let name = words::text(self.khipu.model.read(cx), "Borrar búsqueda", "Clear search", "I-clear ang paghahanap", "खोज साफ़ करें");
        let cross = Button::icon("clear", glyph::CLOSE, name)
            .disabled(!full)
            .on_click(cx.listener(|library, _, window, cx| library.clear_search(window, cx)));
        // Its press is not one on the letters.
        (share > 0.0).then(|| div().flex_none().opacity(share).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(cross))
    }

    /// The tokens, and the one that is still on its way to its place.
    fn tokens(&mut self, field: Pixels, window: &mut Window, cx: &mut Context<Self>) -> (Option<AnyElement>, Option<AnyElement>) {
        let lang = self.khipu.model.read(cx).settings.lang;
        // The margins of the field, its glass and its cross.
        let room = field - WIDE - grown(px(14.0), cx) - GAP * 3.0 - control_height(cx) - WRITING;
        let names = [0, 1, 2].map(|i| self.filter.slots[i].token.content().map(|token| Face::BODY.width(token.name(lang), window, cx)));
        let most = tokens::share_room(room, tokens::bare(cx), names);
        let (mut row, mut flying, mut there) = (Vec::new(), None, 0.0_f32);
        for i in 0..3 {
            let slot = &mut self.filter.slots[i];
            let Some((token, share)) = slot.token.frame(window, cx).map(|(token, share)| (token.clone(), share)) else {
                slot.from = None;
                continue;
            };
            let staying = slot.token.is_shown();
            if share >= 1.0 || !staying {
                slot.from = None;
            }
            let (from, at) = (slot.from, slot.at.clone());
            there = there.max(share);

            if let Some(from) = from {
                let to = at.get().origin;
                let position = from + (to - from) * share;
                flying = Some(deferred(anchored().position(position).child(div().id("flying").child(tokens::token(&token, most[i], lang)))).with_priority(FLYING).into_any_element());
            }
            let button = tokens::token(&token, most[i], lang).disabled(!staying).on_click(cx.listener(move |library, _, window, cx| {
                library.stop_offering(window, cx);
                library.let_token_go(i, cx);
                library.search.update(cx, |search, cx| search.focus(window, cx));
            }));
            let place = tokens::place(most[i], share, window, cx).child(canvas(move |bounds, _, _| at.set(bounds), |_, _, _, _| {}).absolute().inset_0());
            row.push(place.opacity(if from.is_some() { 0.0 } else { share }).child(button));
        }
        // Its press is not one on the letters.
        let row = (!row.is_empty()).then(|| {
            div().flex_none().flex().mr(-GAP * (1.0 - there)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).children(row).into_any_element()
        });
        (row, flying)
    }

    pub(super) fn search_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let cross = self.cross(window, cx);
        let whole = window.viewport_size().width;
        let most = grown(px(FIELD.1), cx);
        let (tokens, flying) = self.tokens(most.min(whole - page_margin(whole) * 2.0), window, cx);
        let (narrowed, open) = (self.is_narrowed(), self.is_offering(cx));
        let empty = self.search.read(cx).text().is_empty();
        let model = self.khipu.model.read(cx);
        let hint = if narrowed {
            tokens::hint(model.settings.lang)
        } else {
            words::text(model, "Buscar", "Search", "Maghanap", "खोजें")
        };
        let label = model.t().search_label;
        let tip = khipu_kit::keys::shortcut(&keys::Find, cx).map_or(label.to_owned(), |keys| format!("{label} ({keys})"));
        let lit = self.filter.lit.filter(|_| open).and_then(|lit| Some(Lit::new(self.filter.choices.get(lit)?.what.name(model), lit, self.filter.choices.len())));
        let glass = Icon::new(glyph::SEARCH).size(px(14.0)).ink(Ink::Secondary);
        let field = TextField::new(&self.search, label).placeholder(hint).leading(glass).before(tokens).lit(lit);
        let field = match cross {
            Some(cross) => field.trailing(cross),
            None => field,
        };
        let context = format!("Search Filtered{}{}", if empty && narrowed { " Tokens" } else { "" }, if open && self.filter.walking { " Chips" } else { "" });
        let field = div()
            .relative()
            .key_context(context.as_str())
            .on_action(cx.listener(|library, _: &keys::Up, window, cx| library.step_line(false, window, cx)))
            .on_action(cx.listener(|library, _: &keys::Down, window, cx| library.step_line(true, window, cx)))
            .on_action(cx.listener(|library, _: &keys::Left, window, cx| library.step_along(false, window, cx)))
            .on_action(cx.listener(|library, _: &keys::Right, window, cx| library.step_along(true, window, cx)))
            .on_action(cx.listener(Self::drop_last))
            .on_action(cx.listener(Self::enter_bar))
            .on_action(cx.listener(Self::rename_lit))
            .on_action(cx.listener(Self::delete_lit))
            .on_mouse_down(MouseButton::Left, cx.listener(|library, _: &MouseDownEvent, window, cx| library.offer(window, cx)))
            .child(self.filter.panel.anchor(cx))
            .child(field);
        let tipped = Tipped::new("find", tip).only(move || empty && !narrowed && !open).flex_1().min_w(px(FIELD.0)).max_w(most).child(field);
        div().flex_none().flex().justify_center().child(tipped).children(flying)
    }

    /// What is offered under the field.
    pub(super) fn offered(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.filter.choices.is_empty() {
            return None;
        }
        let lit = self.filter.lit;
        let glide = self.filter.glide.clone();
        glide.tell(lit);
        let model = self.khipu.model.read(cx);
        let written = self.filter.choices.iter().all(|choice| choice.count.is_none());
        let titles = [words::text(model, "Carpetas", "Folders", "Mga folder", "फ़ोल्डर"), words::text(model, "Mostrar solo", "Show only", "Ipakita lang", "केवल दिखाएँ")];
        let mut groups = [Vec::new(), Vec::new()];
        for (i, choice) in self.filter.choices.iter().enumerate() {
            let over = cx.listener(move |library: &mut Self, over: &bool, window, cx| {
                // The one it goes to may have said so before.
                if *over {
                    library.filter.over = Some(i);
                } else if library.filter.over == Some(i) {
                    library.filter.over = None;
                }
                library.settle_pointer(window, cx);
            });
            // At once, and with a finger too.
            let press = cx.listener(move |library: &mut Self, _: &MouseDownEvent, _, cx| {
                (library.filter.lit, library.filter.over, library.filter.walking) = (Some(i), Some(i), false);
                library.show_bar(cx);
                cx.notify();
            });
            let chip = Chip::new(("choice", i), choice.what.name(model), &glide, i)
                .icon(Icon::new(choice.what.icon()))
                .lit(lit == Some(i))
                .on_pick(cx.listener(move |library, _: &(), window, cx| library.take(i, window, cx)));
            let chip = match (&choice.what, choice.count) {
                (What::NewFolder, _) => chip.plain(),
                (_, Some(count)) => chip.detail(count.to_string()),
                _ => chip,
            };
            let chip = if choice.here { chip.chosen(words::text(model, "la que estás viendo", "the one you're viewing", "ang tinitingnan mo", "अभी यही खुला है")) } else { chip };
            let chip = if choice.off { chip.off(words::text(model, "apagada", "off", "naka-off", "बंद")) } else { chip };
            let group = usize::from(!choice.is_first_group());
            groups[group].push(div().id(("over", i)).max_w_full().on_hover(over).on_mouse_down(MouseButton::Right, press).child(chip));
        }
        let scroll = self.filter.scroll.clone();
        let high = grown(FOLDERS, cx);
        let look = Look::controls(&Theme::of(cx).palette);
        let groups = groups.into_iter().zip(titles).enumerate().filter(|(_, (chips, _))| !chips.is_empty()).map(|(i, (chips, title))| {
            let chips = div().flex().flex_wrap().gap(TIGHT).children(chips);
            // Clear of the scrollbar.
            let chips = if i == 0 { Scrolling::new("folders", &scroll).max_h(high).child(chips.pr(WIDE)).into_any_element() } else { chips.into_any_element() };
            let title = (!written).then(|| Label::caption(title).ink(Ink::Secondary));
            div().flex().flex_col().gap(GAP).children(title).child(chips)
        });
        let content = glide.under(look, div().flex().flex_col().gap(ROW_GAP + TIGHT).children(groups));
        let card = self.filter.panel.card(Place::below().as_wide(), window, cx, |_, _| content);
        if card.is_none() && !self.is_offering(cx) {
            self.filter.choices.clear();
        }
        card
    }
}
