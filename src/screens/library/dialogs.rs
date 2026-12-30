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

//! The dialogs the list opens: where to move some expansions, and the one that asks for a name: of a
//! folder, new or not, of an expansion, which is its trigger, or what every trigger of a folder starts
//! with.
//!
//! What can be said without drawing is elsewhere: which folders there are to go to and in what order
//! ([`crate::folders::places`]), and what each answer does (`AppState`).

use gpui::{Context, Entity, Pixels, ScrollHandle, SharedString, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::{GAP, TIGHT, control_height, grown};
use khipu_kit::motion::{Presence, span};
use khipu_kit::{Button, Dialog, Editor, Face, FieldEvent, Glide, Icon, Ink, Item, Label, Line, Lit, Look, Modal, Scrolling, TextField, Theme, Unfold, glyph, inset};

use super::Library;
use super::bar;
use crate::app::{draft, truncate, words};
use crate::folders::{self, Place};
use crate::i18n::fill;
use crate::screens::keys;
use crate::screens::settings::question::{column, renamed};

/// What of the list of folders can be seen at most.
const LIST: Pixels = px(260.0);
/// How much of a trigger fits under a title.
const TRIGGER: usize = 48;
/// How many triggers are shown with what they would be, before the rest is only counted.
const SHOWN: usize = 6;

/// What a name is asked for.
#[derive(Clone, PartialEq)]
pub enum Naming {
    Folder,
    /// A folder that has this one now.
    Rename(String),
    /// What the triggers of this folder start with.
    Prefix(String),
    /// The trigger of an expansion, which is this one now.
    Trigger(String),
}

/// What a new prefix would do: how many triggers it changes, and the first of them as they are and as
/// they would be.
#[derive(Clone)]
struct Plan {
    count: usize,
    shown: Vec<(String, String)>,
}

/// What there is to say about the name that is written.
#[derive(Default)]
struct Verdict {
    why: Option<String>,
    /// It can be given.
    ready: bool,
    plan: Option<Plan>,
}

/// What is being moved, and how high the list of folders was when it opened: it stays so while it is
/// narrowed, and the dialog with it.
struct Moving {
    triggers: Vec<String>,
    height: Pixels,
}

pub struct Dialogs {
    moving: Modal<Moving>,
    query: Entity<Editor>,
    /// The folder that Enter takes.
    lit: usize,
    glide: Glide,
    scroll: ScrollHandle,
    naming: Modal<Naming>,
    name: Entity<Editor>,
    /// Why the name that is written cannot be.
    why: Presence<SharedString>,
    plan: Presence<Plan>,
    /// What is said under the title, which stays as it was while the dialog goes.
    about: Option<String>,
    _told: [Subscription; 2],
}

impl Dialogs {
    pub fn new(window: &mut Window, cx: &mut Context<Library>) -> Self {
        let (query, name) = (cx.new(|cx| Editor::line(window, cx)), cx.new(|cx| Editor::line(window, cx)));
        let told = [
            cx.subscribe_in(&query, window, |library, _, event: &FieldEvent, _, cx| match event {
                FieldEvent::Changed => library.light_place(0, 1, cx),
                FieldEvent::Enter { .. } => library.move_to(library.dialogs.lit, cx),
                _ => {}
            }),
            cx.subscribe_in(&name, window, |library, _, event: &FieldEvent, window, cx| match event {
                FieldEvent::Enter { .. } => library.accept_name(window, cx),
                FieldEvent::Changed => library.keep_name(cx),
                _ => cx.notify(),
            }),
        ];
        Self {
            moving: Modal::default(),
            query,
            lit: 0,
            glide: Glide::default(),
            scroll: ScrollHandle::new(),
            naming: Modal::default(),
            name,
            why: Presence::default(),
            plan: Presence::default(),
            about: None,
            _told: told,
        }
    }

    /// The one expansion that an open dialog is about.
    pub fn subject(&self) -> Option<String> {
        match (self.moving.content(), self.naming.content()) {
            (Some(Moving { triggers, .. }), _) if self.moving.is_open() && triggers.len() == 1 => triggers.first().cloned(),
            (_, Some(Naming::Trigger(trigger))) if self.naming.is_open() => Some(trigger.clone()),
            _ => None,
        }
    }
}

impl Library {
    /// Opens and closes the one that the model asks for.
    pub(super) fn follow_dialogs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.khipu.model.read(cx);
        match model.moving.clone() {
            Some(triggers) if !self.dialogs.moving.is_open() => {
                self.dialogs.query.update(cx, |query, cx| query.set_text("", cx));
                let lines = self.places_for(&triggers, cx).len().max(1);
                self.dialogs.moving.open(Moving { triggers, height: (control_height(cx) * lines as f32).min(grown(LIST, cx)) }, window, cx);
                self.dialogs.scroll = ScrollHandle::new();
                self.dialogs.query.update(cx, |query, cx| query.focus(window, cx));
                self.light_place(0, 1, cx);
            }
            None => self.dialogs.moving.close(window, cx),
            _ => {}
        }
    }

    fn places_for(&self, triggers: &[String], cx: &Context<Self>) -> Vec<(Place, bool)> {
        let model = self.khipu.model.read(cx);
        let query = self.dialogs.query.read(cx).text();
        folders::places(&model.settings, &model.settings.all_folder_names(), triggers, &model.recent_folders, query, model.t().no_folder)
    }

    fn places(&self, cx: &Context<Self>) -> Vec<(Place, bool)> {
        self.dialogs.moving.content().map_or_else(Vec::new, |moving| self.places_for(&moving.triggers, cx))
    }

    /// Lights the first place from `from` on that would take them, going round by `step`.
    fn light_place(&mut self, from: usize, step: usize, cx: &mut Context<Self>) {
        let places = self.places(cx);
        let count = places.len();
        self.dialogs.lit = (0..count).map(|i| (from + i * step) % count).find(|&i| places[i].1).unwrap_or(0);
        self.dialogs.scroll.scroll_to_item(self.dialogs.lit);
        cx.notify();
    }

    fn move_to(&mut self, place: usize, cx: &mut Context<Self>) {
        let taken = self.places(cx).into_iter().nth(place).filter(|(_, takes)| *takes);
        let triggers = self.dialogs.moving.content().filter(|_| self.dialogs.moving.is_open()).map(|moving| moving.triggers.clone());
        if let (Some((place, _)), Some(triggers)) = (taken, triggers) {
            let folder = match place {
                Place::Folder(name) | Place::New(name) => Some(name),
                Place::Loose => None,
            };
            self.khipu.change(cx, |model| model.assign_folder_to_triggers(&triggers, folder));
        }
    }

    pub(super) fn move_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let places = self.places(cx);
        let (moving, stage) = self.dialogs.moving.frame(window, cx)?;
        let (triggers, height) = (moving.triggers.clone(), moving.height);
        let model = self.khipu.model.read(cx);
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);
        let title = text("Mover a una carpeta", "Move to a folder", "Ilipat sa isang folder", "किसी फ़ोल्डर में ले जाएँ");
        let hint = text("Busca o crea una carpeta", "Find or make a folder", "Maghanap o gumawa ng folder", "फ़ोल्डर खोजें या बनाएँ");
        let here = text("Aquí está", "It's here", "Nandito na", "यहीं है");
        let new = |name: &str| fill(text("Crear «{name}»", "Create “{name}”", "Gumawa ng “{name}”", "“{name}” बनाएँ"), &[("name", name)]);
        let about = match triggers.as_slice() {
            [trigger] => Label::code(truncate(trigger, TRIGGER)).ink(Ink::Accent).truncate(),
            several => Label::new(words::count_label(model, several.len())).ink(Ink::Secondary),
        };
        let list = self.shown.list.clone();
        let count = |name: &str| list.folders.get(name).map_or(0, |folder| folder.count);
        let lit = self.dialogs.lit;
        let mut said = None;
        let lines: Vec<_> = places
            .iter()
            .enumerate()
            .map(|(i, (place, takes))| {
                let item = match place {
                    Place::Folder(name) => {
                        let detail = if *takes { count(name).to_string() } else { here.to_owned() };
                        Item::new(name).icon(glyph::FOLDER).detail(detail)
                    }
                    Place::Loose => Item::new(model.t().no_folder).drawn(Icon::new(glyph::FOLDER).ink(Ink::Tertiary)),
                    Place::New(name) => Item::new(new(name)).icon(glyph::ADD),
                };
                if i == lit && *takes {
                    let name = match place {
                        Place::Folder(name) => name.clone(),
                        Place::Loose => model.t().no_folder.to_owned(),
                        Place::New(name) => new(name),
                    };
                    said = Some(Lit::new(name, i, places.len()));
                }
                (i, item.disabled(!takes))
            })
            .collect();
        let glide = self.dialogs.glide.clone();
        glide.set_keyed(said.is_some().then_some(lit));
        let lines = lines.into_iter().map(|(i, item)| {
            let item = item.on_pick(cx.listener(move |library, _: &(), _, cx| library.move_to(i, cx)));
            let over = cx.listener(move |library: &mut Self, over: &bool, _, cx| {
                if *over && library.places(cx).get(i).is_some_and(|(_, takes)| *takes) {
                    library.dialogs.lit = i;
                    cx.notify();
                }
            });
            div().id(("over", i)).on_hover(over).child(Line::new(("place", i), item, &glide, i).lit(i == lit))
        });
        let lines = div().flex().flex_col().children(lines);
        let list = Scrolling::new("places", &self.dialogs.scroll).h(height).child(glide.under(Look::controls(&Theme::of(cx).palette), lines));
        let field = TextField::new(&self.dialogs.query, hint).placeholder(hint).leading(Icon::new(glyph::SEARCH).size(px(14.0)).ink(Ink::Secondary)).lit(said);
        let body = div()
            .key_context("Filtered")
            .on_action(cx.listener(|library, _: &keys::Up, _, cx| {
                let count = library.places(cx).len();
                library.light_place(library.dialogs.lit + count - 1, count.saturating_sub(1).max(1), cx);
            }))
            .on_action(cx.listener(|library, _: &keys::Down, _, cx| library.light_place(library.dialogs.lit + 1, 1, cx)))
            .flex()
            .flex_col()
            .gap(GAP)
            .child(field)
            .child(list);
        let dismiss = cx.listener(|library, _: &(), _, cx| library.khipu.change(cx, |model| model.cancel_moving()));
        Some(Dialog::new("move", title, stage).width(px(400.0)).on_dismiss(dismiss).child(div().flex().pb(px(14.0)).child(about)).child(body))
    }

    /// Opens the dialog for a name, with the one there is ready to be written over.
    pub(super) fn ask_name(&mut self, naming: Naming, window: &mut Window, cx: &mut Context<Self>) {
        let (text, from) = match &naming {
            Naming::Folder => (String::new(), 0),
            Naming::Rename(folder) => (folder.clone(), 0),
            Naming::Prefix(folder) => {
                let list = self.khipu.list(cx);
                let own = list.folders.get(folder).and_then(|info| info.prefixes.first()).filter(|prefix| !prefix.is_empty());
                (own.unwrap_or(&self.khipu.model.read(cx).settings.prefix).clone(), 0)
            }
            // The word, and not what every trigger starts with.
            Naming::Trigger(trigger) => (trigger.clone(), draft::split_trigger(trigger).0.len()),
        };
        self.dialogs.about = self.about(&naming, cx);
        self.dialogs.naming.open(naming.clone(), window, cx);
        self.dialogs.why = Presence::default();
        self.dialogs.name.update(cx, |name, cx| {
            name.set_text(&text, cx);
            name.focus(window, cx);
            name.select(from..text.len(), window, cx);
        });
        self.dialogs.plan = self.judge_name(&naming, cx).plan.map_or_else(Presence::default, Presence::of);
        self.keep_name(cx);
    }

    fn about(&self, naming: &Naming, cx: &mut Context<Self>) -> Option<String> {
        let list = self.khipu.list(cx);
        let model = self.khipu.model.read(cx);
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);
        match naming {
            Naming::Folder => Some(
                text(
                    "Las carpetas solo ordenan tu lista. No cambian los activadores ni el texto.",
                    "Folders only tidy your list. They change neither the triggers nor the text.",
                    "Inaayos lang ng folder ang listahan mo. Walang binabago sa trigger o teksto.",
                    "फ़ोल्डर केवल सूची व्यवस्थित करते हैं। ट्रिगर या टेक्स्ट नहीं बदलते।",
                )
                .to_owned(),
            ),
            Naming::Prefix(folder) => {
                let name = truncate(folder, TRIGGER);
                let Some(prefixes) = list.folders.get(folder).map(|info| &info.prefixes).filter(|prefixes| prefixes.len() > 1) else {
                    let one = text(
                        "Lo que va antes de cada activador de «{name}». El texto no cambia.",
                        "What comes before each trigger in “{name}”. The text stays the same.",
                        "Ang nauuna sa bawat trigger sa “{name}”. Hindi nagbabago ang teksto.",
                        "“{name}” के हर ट्रिगर से पहले आने वाला। टेक्स्ट नहीं बदलता।",
                    );
                    return Some(fill(one, &[("name", &name)]));
                };
                let none = text("sin prefijo", "no prefix", "walang prefix", "कोई उपसर्ग नहीं");
                let each: Vec<_> = prefixes.iter().map(|prefix| if prefix.is_empty() { none } else { prefix.as_str() }).collect();
                let several = text(
                    "«{name}» usa varios: {list}. Uno nuevo los une a todos.",
                    "“{name}” uses several: {list}. A new one joins them all.",
                    "Iba-iba ang gamit ng “{name}”: {list}. Pag-iisahin sila ng bago.",
                    "“{name}” में कई उपयोग में हैं: {list}। नया सबको एक कर देगा।",
                );
                Some(fill(several, &[("name", &name), ("list", &each.join("  "))]))
            }
            Naming::Rename(_) | Naming::Trigger(_) => None,
        }
    }

    /// What is being written is still there if the list goes with its window, or gives its place.
    fn keep_name(&mut self, cx: &mut Context<Self>) {
        if let Some(naming) = self.dialogs.naming.content().filter(|_| self.dialogs.naming.is_open()) {
            let kept = Some((naming.clone(), self.dialogs.name.read(cx).text().to_owned()));
            self.khipu.memory.library.update(cx, |memory, _| memory.naming = kept);
        }
        cx.notify();
    }

    /// Opens again the one that was open when the list went, if it still has something to name.
    pub(super) fn recall_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kept = self.khipu.memory.library.update(cx, |memory, _| memory.naming.take());
        let list = self.khipu.list(cx);
        let is_there = |naming: &Naming| match naming {
            Naming::Folder => true,
            Naming::Rename(folder) | Naming::Prefix(folder) => list.folder_names.contains(folder),
            Naming::Trigger(trigger) => self.khipu.model.read(cx).entry_index(trigger).is_some(),
        };
        if let Some((naming, typed)) = kept.filter(|(naming, _)| is_there(naming)) {
            // Once the page has given the keyboard to the list.
            cx.defer_in(window, move |library, window, cx| {
                library.ask_name(naming, window, cx);
                library.dialogs.name.update(cx, |name, cx| {
                    name.set_text(&typed, cx);
                    name.select(typed.len()..typed.len(), window, cx);
                });
                library.keep_name(cx);
            });
        }
    }

    fn close_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialogs.naming.close(window, cx);
        self.khipu.memory.library.update(cx, |memory, _| memory.naming = None);
        cx.notify();
    }

    fn judge_name(&self, naming: &Naming, cx: &Context<Self>) -> Verdict {
        let model = self.khipu.model.read(cx);
        let typed = self.dialogs.name.read(cx).text().trim();
        let is_folder = || model.settings.all_folder_names().iter().any(|folder| folder == typed);
        let (old, taken, why) = match naming {
            Naming::Folder => ("", is_folder(), model.t().folder_name_taken),
            Naming::Rename(old) => (old.as_str(), is_folder(), model.t().folder_name_taken),
            Naming::Trigger(old) => (old.as_str(), model.trigger_taken(typed, model.entry_index(old)), model.t().trigger_duplicate),
            Naming::Prefix(_) if typed.is_empty() => return Verdict::default(),
            Naming::Prefix(folder) => {
                return match folders::plan(&model.match_file.entries, &model.settings, folder, typed) {
                    Ok(renames) if renames.is_empty() => Verdict::default(),
                    Ok(renames) => {
                        let count = renames.len();
                        let shown = renames.into_iter().take(SHOWN).map(|rename| (rename.old, rename.new)).collect();
                        Verdict { why: None, ready: true, plan: Some(Plan { count, shown }) }
                    }
                    Err(error) => Verdict { why: Some(words::prefix_error(model, &error)), ..Verdict::default() },
                };
            }
        };
        let is_new = !typed.is_empty() && typed != old;
        Verdict { why: (is_new && taken).then(|| fill(why, &[("name", typed)])), ready: is_new && !taken, plan: None }
    }

    fn accept_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.dialogs.naming.content().filter(|_| self.dialogs.naming.is_open()).cloned() else {
            return;
        };
        if !self.judge_name(&naming, cx).ready {
            return;
        }
        let typed = self.dialogs.name.read(cx).text().trim().to_owned();
        let done = match &naming {
            Naming::Folder => self.khipu.change(cx, |model| {
                let made = model.create_folder(&typed);
                if made {
                    model.show_folder(Some(typed.clone()));
                }
                made
            }),
            Naming::Rename(old) => self.khipu.change(cx, |model| model.rename_folder(old, &typed)),
            Naming::Prefix(folder) => self.khipu.change(cx, |model| model.apply_folder_prefix(folder, &typed)),
            Naming::Trigger(old) => self.khipu.change(cx, |model| model.rename_expansion(old, &typed)),
        };
        if done {
            // The mark goes on with the row.
            if let Naming::Trigger(old) = &naming
                && self.khipu.memory.library.read(cx).current.as_ref() == Some(old)
            {
                self.set_current(Some(typed), cx);
            }
            self.close_name(window, cx);
        }
    }

    pub(super) fn name_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (naming, stage) = self.dialogs.naming.frame(window, cx)?;
        let naming = naming.clone();
        // Once it is given the name exists: on its way out there is nothing left to say about it.
        let ready = if self.dialogs.naming.is_open() {
            let Verdict { why, ready, plan } = self.judge_name(&naming, cx);
            match why {
                Some(why) => self.dialogs.why.show(why.into()),
                None => self.dialogs.why.hide(),
            }
            match plan {
                Some(plan) => self.dialogs.plan.show(plan),
                None => self.dialogs.plan.hide(),
            }
            ready
        } else {
            self.dialogs.why.hide();
            true
        };
        let error = self.dialogs.why.content().filter(|_| self.dialogs.why.is_shown()).cloned();
        let changes = self.dialogs.plan.content().filter(|_| self.dialogs.plan.is_shown()).map(|plan| plan.count);
        let why = self.dialogs.why.frame(window, cx).map(|(why, share)| (why.clone(), share));
        let plan = self.dialogs.plan.frame(window, cx).map(|(plan, share)| (plan.clone(), share));
        let model = self.khipu.model.read(cx);
        let (t, text) = (model.t(), |es, en, fil, hi| words::text(model, es, en, fil, hi));
        let change = text("Cambiar", "Change", "Palitan", "बदलें");
        let (title, hint, accept) = match &naming {
            Naming::Folder => (text("Nueva carpeta", "New folder", "Bagong folder", "नया फ़ोल्डर"), t.new_folder, text("Crear", "Create", "Gumawa", "बनाएँ").to_owned()),
            Naming::Rename(_) => (bar::rename(model), bar::rename(model), change.to_owned()),
            Naming::Prefix(_) => {
                let apply = text("Aplicar", "Apply", "Ilapat", "लागू करें");
                (bar::prefix(model), bar::prefix(model), changes.map_or(apply.to_owned(), |count| format!("{apply}  ·  {count}")))
            }
            Naming::Trigger(_) => {
                let title = text("Cambiar activador", "Change trigger", "Palitan ang trigger", "ट्रिगर बदलें");
                (title, title, change.to_owned())
            }
        };
        let field = TextField::new(&self.dialogs.name, hint).placeholder(hint).error(error);
        let field = if matches!(naming, Naming::Trigger(_) | Naming::Prefix(_)) { field.code() } else { field };
        let field = div().flex().flex_col().child(field).children(why.map(|(why, share)| {
            let why = Label::new(why).face(Face::CAPTION).ink(Ink::Danger).wrap();
            Unfold::new("why", share).child(div().pt(TIGHT).opacity(share).child(why))
        }));
        let field = field.children(plan.map(|(plan, share)| {
            let wide = column(plan.shown.iter().map(|(old, _)| old.as_str()), window, cx);
            let rows = plan.shown.iter().enumerate().map(|(i, (old, new))| div().id(i).child(renamed(old, new, wide, cx)));
            let more = plan.count.saturating_sub(SHOWN);
            let more = (more > 0).then(|| {
                let more = fill(text("y {n} más", "and {n} more", "at {n} pa", "और {n}"), &[("n", &more.to_string())]);
                div().py(TIGHT).child(Label::caption(more).ink(Ink::Secondary))
            });
            let rows = inset(cx).flex().flex_col().py(TIGHT).children(rows).children(more);
            Unfold::new("plan", share).child(div().pt(GAP).opacity(span(share, 0.4, 1.0)).child(rows))
        }));
        let run = |f: fn(&mut Self, &mut Window, &mut Context<Self>)| cx.listener(move |library, _: &(), window, cx| f(library, window, cx));
        let (enter, dismiss) = (run(Self::accept_name), run(Self::close_name));
        let (go, cancel) = (run(Self::accept_name), run(Self::close_name));
        let dialog = Dialog::new("name", title, stage).width(px(380.0)).on_accept(enter).on_dismiss(dismiss).child(field);
        let dialog = match &self.dialogs.about {
            Some(about) => dialog.about(about.clone()),
            None => dialog,
        };
        Some(
            dialog
                .action(Button::new("accept", accept).accent().disabled(!ready).on_click(move |_, window, cx| go(&(), window, cx)))
                .action(Button::new("cancel", t.cancel).on_click(move |_, window, cx| cancel(&(), window, cx))),
        )
    }
}
