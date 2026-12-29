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
//! The keyboard never leaves the field. Down goes into what is offered, the arrows walk it, Enter takes
//! what is lit, and Backspace with nothing written lets go of the last token.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, Bounds, Context, MouseButton, MouseDownEvent, Pixels, Point, ScrollHandle, Window, anchored, canvas, deferred, div, point, prelude::*, px};
use khipu_kit::metrics::{GAP, ROW_GAP, TIGHT, WIDE, control_height, grown, page_margin};
use khipu_kit::motion::{ARRIVE, LEAVE, Presence};
use khipu_kit::{Button, Chip, Face, Glide, Icon, Ink, Label, Lit, Look, Place, Popup, Scrolling, TextField, Theme, Tipped, glyph};

use super::Library;
use crate::app::{AppState, Kind, words};
use crate::i18n::fill;
use crate::screens::keys;

const FIELD: (f32, f32) = (180.0, 480.0);
/// What is always left to write in, however long the name of the folder.
const WRITING: Pixels = px(120.0);
/// The least that is seen of the name of a folder.
const NAME: Pixels = px(48.0);
/// How high the folders are before they scroll: five lines and a half.
const FOLDERS: Pixels = px(196.0);
/// Over the panel it comes out of.
const FLYING: usize = 60;
/// The fewest letters that are looked for among the names of what can be chosen.
const LETTERS: usize = 2;

/// Something that can be picked under the field.
#[derive(Clone, PartialEq)]
enum What {
    /// With an empty name, what is in none.
    Folder(String),
    NewFolder,
    FolderOptions,
    Kind(Kind),
    Favorites,
}

struct Choice {
    what: What,
    /// How many it would leave. Not while something is written, which goes when it is taken.
    count: Option<usize>,
}

impl Choice {
    /// With the folders, or with what narrows whatever they show. Found by its name, it is all one.
    fn is_first_group(&self) -> bool {
        self.count.is_none() || matches!(self.what, What::Folder(_))
    }
}

/// What narrows the list, as it stands in the field.
#[derive(Clone, PartialEq)]
struct Token {
    name: String,
    icon: &'static str,
}

/// The place of each of the three, and where it was drawn.
#[derive(Default)]
struct Slot {
    token: Presence<Token>,
    at: Rc<Cell<Bounds<Pixels>>>,
    /// Where it comes from, while it is on its way.
    from: Option<Point<Pixels>>,
}

pub(super) struct Filter {
    panel: Popup,
    /// What is offered, which stays as it was while the panel goes.
    choices: Vec<Choice>,
    lit: Option<usize>,
    /// The arrows are in what is offered, and not in the letters.
    walking: bool,
    glide: Glide,
    scroll: ScrollHandle,
    /// The folder, the kind and the star.
    slots: [Slot; 3],
    /// Where what was just taken was.
    taken: Option<Point<Pixels>>,
}

impl Filter {
    pub fn new(cx: &mut Context<Library>) -> Self {
        Self {
            panel: Popup::beneath(cx),
            choices: Vec::new(),
            lit: None,
            walking: false,
            glide: Glide::default(),
            scroll: ScrollHandle::new(),
            slots: Default::default(),
            taken: None,
        }
    }
}

pub(super) fn kind_name(model: &AppState, kind: Kind) -> &'static str {
    match kind {
        Kind::Dates => words::text(model, "Con fecha u hora", "With date or time", "May petsa o oras", "तारीख या समय के साथ"),
        Kind::Questions => words::text(model, "Con preguntas", "With questions", "May mga tanong", "सवालों के साथ"),
        Kind::Plain => words::text(model, "Solo texto", "Text only", "Text lang", "केवल टेक्स्ट"),
    }
}

fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Dates => glyph::CALENDAR,
        Kind::Questions => glyph::RENAME,
        Kind::Plain => glyph::TEXT,
    }
}

fn favorites(model: &AppState) -> &'static str {
    words::text(model, "Favoritas", "Favorites", "Mga paborito", "पसंदीदा")
}

impl What {
    fn name(&self, model: &AppState) -> String {
        match self {
            Self::Folder(name) if name.is_empty() => model.t().no_folder.to_owned(),
            Self::Folder(name) => name.clone(),
            Self::NewFolder => model.t().new_folder.to_owned(),
            Self::FolderOptions => words::text(model, "Opciones de carpeta", "Folder options", "Mga opsyon ng folder", "फ़ोल्डर विकल्प").to_owned(),
            Self::Kind(kind) => kind_name(model, *kind).to_owned(),
            Self::Favorites => favorites(model).to_owned(),
        }
    }

    fn icon(&self) -> &'static str {
        match self {
            Self::Folder(_) => glyph::FOLDER,
            Self::NewFolder => glyph::ADD,
            Self::FolderOptions => glyph::SETTINGS,
            Self::Kind(kind) => kind_icon(*kind),
            Self::Favorites => glyph::STAR,
        }
    }
}

/// Whether some word of `name` begins as what is `typed`, which may go on into the next ones.
fn begins(name: &str, typed: &str) -> bool {
    let (name, typed) = (words::folded(name), words::folded(typed.trim()));
    let mut inside = false;
    typed.chars().count() >= LETTERS
        && name.char_indices().any(|(at, c)| {
            let first = !std::mem::replace(&mut inside, c.is_alphanumeric());
            first && name[at..].starts_with(&typed)
        })
}

/// What there is of each token, from the room there is: the folder keeps its name the longest.
fn share_room(room: Pixels, bare: Pixels, names: [Option<Pixels>; 3]) -> [Pixels; 3] {
    let mut names = names.map(|name| name.map(|name| (name, bare + name)));
    let whole = |names: &[Option<(Pixels, Pixels)>; 3]| names.iter().flatten().fold(px(0.0), |sum, (_, wide)| sum + *wide);
    // The star first, then the kind: their icons say it too.
    for last in [2, 1] {
        if whole(&names) > room
            && let Some(name) = &mut names[last]
        {
            *name = (px(0.0), bare);
        }
    }
    let over = (whole(&names) - room).max(px(0.0));
    if let Some((name, _)) = &mut names[0] {
        *name = (*name - over).max(NAME.min(*name));
    }
    names.map(|name| name.map_or(px(0.0), |(name, _)| name))
}

impl Library {
    pub(super) fn is_narrowed(&self) -> bool {
        self.shown.folder.is_some() || self.shown.kind.is_some() || self.shown.favorites
    }

    /// The tokens as the model has them. `at_once`, with nothing seen to come.
    pub(super) fn follow_tokens(&mut self, at_once: bool, cx: &mut Context<Self>) {
        let model = self.khipu.model.read(cx);
        let folder = model.folder.clone().map(What::Folder);
        let wanted = [folder, model.kind.map(What::Kind), model.favorites_only.then_some(What::Favorites)];
        let wanted = wanted.map(|what| what.map(|what| Token { name: what.name(model), icon: if what == What::Favorites { glyph::STAR_FILLED } else { what.icon() } }));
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
        let others = || list.folder_names.iter().filter(|name| folder != Some(name)).map(|name| What::Folder(name.clone()));
        let kinds = [Kind::Dates, Kind::Questions, Kind::Plain].into_iter().filter(|kind| now.kind != Some(*kind)).map(What::Kind);
        let narrower = kinds.chain((!now.favorites).then_some(What::Favorites));
        if !typed.is_empty() {
            let named = |what: &What| begins(&what.name(model), typed);
            let some = |what: &What| match what {
                What::Folder(name) => !name.is_empty() || model.has_any(Some(""), None, false),
                What::Kind(kind) => model.has_any(folder, Some(*kind), now.favorites),
                _ => model.has_any(folder, now.kind, true),
            };
            let loose = (folder != Some("")).then(|| What::Folder(String::new()));
            return others().chain(loose).chain(narrower).filter(|what| named(what) && some(what)).map(|what| Choice { what, count: None }).collect();
        }
        let count = |what: &What| match what {
            What::Folder(name) => list.shown(Some(name), now.kind, now.favorites).len(),
            What::Kind(kind) => list.shown(folder, Some(*kind), now.favorites).len(),
            _ => list.shown(folder, now.kind, true).len(),
        };
        let loose = (folder != Some("") && !list.ungrouped.is_empty()).then(|| What::Folder(String::new()));
        let folders = others().chain(loose).map(|what| Choice { count: Some(count(&what)), what });
        let real = folder.is_some_and(|name| !name.is_empty());
        let doing = [Some(What::NewFolder), real.then_some(What::FolderOptions)].into_iter().flatten().map(|what| Choice { what, count: None });
        // One that would leave none, or all of them, is no choice.
        let narrower = narrower.map(|what| (count(&what), what)).filter(|(count, _)| *count > 0 && *count < now.len());
        folders.chain(doing).chain(narrower.map(|(count, what)| Choice { what, count: Some(count) })).collect()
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
            self.filter.walking = false;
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
        self.filter.walking = false;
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
        // What was written was to find this.
        let narrow = |change: fn(&mut AppState, &What)| {
            let what = what.clone();
            move |model: &mut AppState| {
                model.search_for("");
                change(model, &what);
            }
        };
        self.filter.taken = self.filter.glide.bounds(choice).map(|chip| chip.origin + point(px(0.0), (chip.size.height - Button::token_height(cx)) / 2.0));
        match &what {
            What::NewFolder => {
                self.filter.taken = None;
                return self.ask_name(super::dialogs::Naming::Folder, window, cx);
            }
            What::FolderOptions => {
                self.filter.taken = None;
                return self.folder_options(&keys::Rename, window, cx);
            }
            What::Folder(name) => {
                let name = name.clone();
                self.khipu.change(cx, |model| model.show_folder(Some(name)));
            }
            What::Kind(_) => self.khipu.change(cx, narrow(|model, what| if let What::Kind(kind) = what { model.show_kind(Some(*kind)) })),
            What::Favorites => self.khipu.change(cx, narrow(|model, _| model.show_favorites(true))),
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
                Some(next) => self.walk_to(Some(next), cx),
                None if !under => self.walk_to(None, cx),
                None => self.walk_to(Some(lit), cx),
            },
            _ if under => self.walk_to(Some(0), cx),
            _ => {}
        }
    }

    fn step_along(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(lit) = self.filter.lit {
            let next = if on { (lit + 1).min(self.filter.choices.len().saturating_sub(1)) } else { lit.saturating_sub(1) };
            self.walk_to(Some(next), cx);
        }
    }

    /// Lights one from the keyboard and brings it into sight, or goes back to the letters.
    fn walk_to(&mut self, next: Option<usize>, cx: &mut Context<Self>) {
        self.filter.walking = next.is_some();
        self.filter.lit = next.or_else(|| self.first(cx));
        let scrolls = |i: &usize| self.filter.choices.get(*i).is_some_and(Choice::is_first_group);
        if let Some(chip) = next.filter(scrolls).and_then(|next| self.filter.glide.bounds(next)) {
            let (scroll, view) = (&self.filter.scroll, self.filter.scroll.bounds());
            let by = (view.top() - chip.top()).max(px(0.0)) - (chip.bottom() - view.bottom()).max(px(0.0));
            scroll.set_offset(scroll.offset() + point(px(0.0), by));
        }
        cx.notify();
    }

    /// Empties the field, of tokens too, and leaves the keyboard in it, ready for another search.
    pub(super) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_offering(window, cx);
        self.khipu.change(cx, |model| model.show_everything());
        self.search.update(cx, |search, cx| search.focus(window, cx));
    }

    pub(super) fn clear_name(&self, cx: &Context<Self>) -> &'static str {
        words::text(self.khipu.model.read(cx), "Borrar búsqueda", "Clear search", "I-clear ang paghahanap", "खोज साफ़ करें")
    }

    /// The cross at the end of the field, there while there is something in it.
    fn cross(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let full = !self.search.read(cx).text().is_empty() || self.is_narrowed();
        self.crossed.to(f32::from(full), if full { ARRIVE } else { LEAVE });
        let share = self.crossed.frame(window, cx).clamp(0.0, 1.0);
        let cross = Button::icon("clear", glyph::CLOSE, self.clear_name(cx))
            .disabled(!full)
            .on_click(cx.listener(|library, _, window, cx| library.clear_search(window, cx)));
        // Its press is not one on the letters.
        (share > 0.0).then(|| div().flex_none().opacity(share).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(cross))
    }

    /// The tokens, and the one that is still on its way to its place.
    fn tokens(&mut self, field: Pixels, window: &mut Window, cx: &mut Context<Self>) -> (Option<AnyElement>, Option<AnyElement>) {
        let bare = Button::token_width(px(0.0), cx) + TIGHT;
        // The margins of the field, its glass and its cross.
        let room = field - WIDE - grown(px(14.0), cx) - GAP * 3.0 - control_height(cx) - WRITING;
        let names = [0, 1, 2].map(|i| self.filter.slots[i].token.content().map(|token| Face::BODY.width(&token.name, window, cx)));
        let most = share_room(room, bare, names);
        let hold = |i: usize| ["token folder", "token kind", "token favorites"][i];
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
            let words = if most[i] > px(0.0) { 1.0 } else { 0.0 };
            let model = self.khipu.model.read(cx);
            let let_go = fill(
                words::text(model, "Dejar de filtrar por {name}", "Stop filtering by {name}", "Ihinto ang pag-filter sa {name}", "{name} से फ़िल्टर हटाएँ"),
                &[("name", &token.name)],
            );
            let looks = |id: &'static str| Button::new(id, token.name.clone()).token().leading(Icon::new(token.icon)).words(words, most[i]);
            if let Some(from) = from {
                let to = at.get().origin;
                let position = from + (to - from) * share;
                flying = Some(deferred(anchored().position(position).child(looks("token flying"))).with_priority(FLYING).into_any_element());
            }
            let button = looks(hold(i)).tip(let_go).disabled(!staying).on_click(cx.listener(move |library, _, window, cx| {
                library.stop_offering(window, cx);
                library.let_token_go(i, cx);
                library.search.update(cx, |search, cx| search.focus(window, cx));
            }));
            let wide = Button::token_width(most[i], cx);
            let place = div().relative().flex_none().child(canvas(move |bounds, _, _| at.set(bounds), |_, _, _, _| {}).absolute().inset_0());
            let place = place.when(share < 1.0, |el| el.w(window.pixel_snap(wide * share)).overflow_x_hidden()).mr(TIGHT * share);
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
            words::text(model, "Buscar aquí", "Search here", "Maghanap dito", "यहाँ खोजें")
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
        let context = format!("Filtered{}{}", if empty && narrowed { " Tokens" } else { "" }, if open && self.filter.walking { " Chips" } else { "" });
        let field = div()
            .relative()
            .key_context(context.as_str())
            .on_action(cx.listener(|library, _: &keys::Up, window, cx| library.step_line(false, window, cx)))
            .on_action(cx.listener(|library, _: &keys::Down, window, cx| library.step_line(true, window, cx)))
            .on_action(cx.listener(|library, _: &keys::Left, _, cx| library.step_along(false, cx)))
            .on_action(cx.listener(|library, _: &keys::Right, _, cx| library.step_along(true, cx)))
            .on_action(cx.listener(Self::drop_last))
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
            let over = cx.listener(move |library: &mut Self, over: &bool, _, cx| {
                // The one it goes to may have said so before.
                if *over || library.filter.lit == Some(i) {
                    library.filter.walking = false;
                    library.filter.lit = if *over { Some(i) } else { library.first(cx) };
                    cx.notify();
                }
            });
            let chip = Chip::new(("choice", i), choice.what.name(model), &glide, i)
                .icon(Icon::new(choice.what.icon()))
                .lit(lit == Some(i))
                .on_pick(cx.listener(move |library, _: &(), window, cx| library.take(i, window, cx)));
            let chip = match (&choice.what, choice.count) {
                (What::NewFolder | What::FolderOptions, _) => chip.plain(),
                (_, Some(count)) => chip.detail(count.to_string()),
                _ => chip,
            };
            let group = usize::from(!choice.is_first_group());
            groups[group].push(div().id(("over", i)).max_w_full().on_hover(over).child(chip));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_found_by_how_any_of_its_words_begins() {
        for typed in ["cl", "CLÍNICA", "clinica s", "sur", " nor", "norte 2"] {
            assert!(begins("Clínica Sur (Norte 2)", typed), "{typed}");
        }
        for typed in ["", "c", "linica", "rte", "sur norte", "2"] {
            assert!(!begins("Clínica Sur (Norte 2)", typed), "{typed}");
        }
        assert!(begins("तारीख या समय के साथ", "सम"));
    }

    /// The star gives its name up first, then the kind, and the folder only what is still missing.
    #[test]
    fn the_folder_keeps_its_name_the_longest() {
        let names = [Some(px(200.0)), Some(px(100.0)), Some(px(60.0))];
        let shared = |room: f32| share_room(px(room), px(50.0), names).map(f32::from);
        assert_eq!(shared(510.0), [200.0, 100.0, 60.0]);
        assert_eq!(shared(509.0), [200.0, 100.0, 0.0]);
        assert_eq!(shared(449.0), [200.0, 0.0, 0.0]);
        assert_eq!(shared(300.0), [150.0, 0.0, 0.0]);
        assert_eq!(shared(10.0), [48.0, 0.0, 0.0]);
        assert_eq!(share_room(px(300.0), px(50.0), [None, None, Some(px(60.0))]).map(f32::from), [0.0, 0.0, 60.0]);
    }
}
