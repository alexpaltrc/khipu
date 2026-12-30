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

//! What is under the line: on the left what is known of the expansion besides what it writes (its
//! star, its folder and its name), and on the right the ways out.
//!
//! The folder is Khipu's guess until somebody picks one, and its button tells a guess from none by
//! growing the name out of the icon. The folders open over it; the last line makes a new one, in a
//! field that takes its place. A name left half typed there is forgotten with the menu.
//!
//! **Not here:** what «Guardar» does, and what keeps it from doing it ([`super`] and `crate::app::draft`).

use gpui::{Context, Entity, IntoElement, Pixels, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::{GAP, SECTION_GAP, TIGHT, grown};
use khipu_kit::motion::Presence;
use khipu_kit::{Button, Editor as Field, FieldEvent, Icon, Ink, Item, Menu, Place, Popup, TextField, Theme, glyph};

use super::{draft, edit};
use crate::app::draft::{EditState, problem_text, problem_with};
use crate::app::words;
use crate::screens::{Khipu, keys};

/// The widest the name of the folder is on its button.
const FOLDER: Pixels = px(180.0);
const NAME: Pixels = px(220.0);
/// The star, the folder and the name need this much, or what is on the right goes under them.
const LEAST: Pixels = px(190.0);
/// Between what erases and the rest.
const APART: Pixels = px(18.0);

pub struct Foot {
    khipu: Khipu,
    /// How wide it is.
    pub width: Pixels,
    folder: Presence<String>,
    menu: Popup,
    new_folder: Entity<Field>,
    name: Entity<Field>,
    _watching: [Subscription; 4],
}

impl Foot {
    pub fn new(khipu: &Khipu, draft: &EditState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| Field::line(window, cx).with_text(&draft.name));
        let new_folder = cx.new(|cx| Field::line(window, cx).with_text(&draft.new_folder_input));
        let this = cx.entity();
        Self {
            _watching: [
                khipu.watch(cx),
                cx.observe(&this, |foot, _, cx| foot.forget(cx)),
                cx.subscribe(&name, |foot, field, event, cx| {
                    if *event == FieldEvent::Changed {
                        let text = field.read(cx).text().to_owned();
                        edit(&foot.khipu, cx, |draft| draft.name = text);
                    }
                }),
                cx.subscribe_in(&new_folder, window, |foot, field, event, window, cx| match event {
                    FieldEvent::Changed => {
                        let text = field.read(cx).text().to_owned();
                        edit(&foot.khipu, cx, |draft| draft.new_folder_input = text);
                    }
                    FieldEvent::Enter { .. } => {
                        let folders = foot.khipu.model.read(cx).settings.all_folder_names();
                        if edit(&foot.khipu, cx, |draft| draft.name_new_folder(&folders)) == Some(true) {
                            foot.menu.close(window, cx);
                        }
                    }
                    _ => {}
                }),
            ],
            khipu: khipu.clone(),
            width: px(0.0),
            folder: draft.folder.clone().map(Presence::of).unwrap_or_default(),
            menu: Popup::new(cx),
            new_folder,
            name,
        }
    }

    /// A folder half named when the menu closed.
    fn forget(&mut self, cx: &mut Context<Self>) {
        let half = draft(&self.khipu, cx).is_some_and(|draft| draft.choosing_new_folder);
        if half && !self.menu.is_open(cx) {
            edit(&self.khipu, cx, |draft| {
                draft.choosing_new_folder = false;
                draft.new_folder_input.clear();
            });
        }
    }

    fn name_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        edit(&self.khipu, cx, |draft| draft.choosing_new_folder = true);
        self.new_folder.update(cx, |field, cx| {
            field.set_text("", cx);
            field.focus(window, cx);
        });
        cx.notify();
    }

    fn folders(&mut self, draft: &EditState, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let model = self.khipu.model.read(cx);
        let t = model.t();
        let called = words::text(model, "Carpeta", "Folder", "Folder", "फ़ोल्डर");
        let mut names = model.settings.all_folder_names();
        // One that is not saved yet.
        names.extend(draft.folder.clone().filter(|folder| !names.contains(folder)));
        names.sort_by_key(|name| name.to_lowercase());
        let mut items = vec![(t.no_folder.to_owned(), None)];
        items.extend(names.into_iter().map(|name| (name.clone(), Some(name))));
        let items: Vec<_> = items
            .into_iter()
            .map(|(name, folder)| {
                let checked = draft.folder == folder;
                Item::new(name).checked(checked).on_pick(cx.listener(move |foot, _, _, cx| {
                    let folder = folder.clone();
                    edit(&foot.khipu, cx, |draft| draft.choose_folder(folder));
                }))
            })
            .collect();
        let naming = draft.choosing_new_folder.then(|| {
            let field = TextField::new(&self.new_folder, t.new_folder).placeholder(t.new_folder);
            div().px(TIGHT).py(px(2.0)).child(field)
        });
        let new = Item::new(t.new_folder).icon(glyph::ADD).stays().on_pick(cx.listener(|foot, _, window, cx| foot.name_folder(window, cx)));
        self.menu.menu(Place::above().width(px(260.0)), window, cx, |menu: Menu, _, cx| {
            let menu = menu.named(called).items(items).scrolling(grown(px(240.0), cx)).separator();
            match naming {
                Some(field) => menu.child(field),
                None => menu.item(new),
            }
        })
    }
}

impl Render for Foot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(draft) = draft(&self.khipu, cx).cloned() else { return div() };
        let model = self.khipu.model.read(cx);
        let (t, lang) = (model.t(), model.settings.lang);
        let say = |es, en, fil, hi| words::in_lang(lang, es, en, fil, hi);
        let problem = problem_with(model, &draft).map(|problem| problem_text(model, t, &problem));

        let star = say(
            "Favorita: sale primero en la lista y en la barra rápida",
            "Favorite: comes first in the list and in the quick bar",
            "Paborito: nauuna sa listahan at sa quick bar",
            "पसंदीदा: सूची और क्विक बार में सबसे पहले आता है",
        );
        let star = Button::icon("star", if draft.favorite { glyph::STAR_FILLED } else { glyph::STAR }, star)
            .toggled(draft.favorite)
            .on_click(cx.listener(|foot, _, _, cx| {
                edit(&foot.khipu, cx, |draft| draft.favorite = !draft.favorite);
            }));

        match &draft.folder {
            Some(folder) => self.folder.show(folder.clone()),
            None => self.folder.hide(),
        }
        let about = say(
            "Carpeta: para encontrarla aquí. La expansión funciona igual en cualquier carpeta",
            "Folder: for finding it here. The expansion works the same in any folder",
            "Folder: para mahanap ito rito. Pareho ang gana ng expansion sa kahit anong folder",
            "फ़ोल्डर: इसे यहाँ खोजने के लिए। विस्तार किसी भी फ़ोल्डर में एक जैसा काम करता है",
        );
        let most = grown(FOLDER, cx).min(self.width * 0.2);
        let (name, share) = self.folder.frame(window, cx).map_or((about.to_owned(), 0.0), |(name, share)| (name.clone(), share));
        let tip = if share > 0.0 { format!("{name}\n{about}") } else { about.to_owned() };
        let folder = Button::new("folder", name)
            .subtle()
            .leading(Icon::new(glyph::FOLDER).ink(Ink::Secondary))
            .words(share.clamp(0.0, 1.0), most)
            .tip(tip)
            .expanded(self.menu.is_open(cx))
            .on_click(cx.listener(|foot, _, window, cx| foot.menu.open(window, cx)));
        let folder = div().relative().flex_none().child(folder).child(self.menu.anchor(cx)).children(self.folders(&draft, window, cx));

        let called = say("Nombre", "Name", "Pangalan", "नाम");
        let name = TextField::new(&self.name, called).placeholder(called).quiet();
        let left = div().flex_1().min_w(grown(LEAST, cx)).flex().items_center().gap(TIGHT).child(star).child(folder).child(div().flex_1().max_w(grown(NAME, cx)).min_w_0().child(name));

        let delete = draft.editing_index.map(|index| {
            let delete = Button::new("delete", t.delete).danger().tip(t.delete_tip).on_click(cx.listener(move |foot, _, _, cx| {
                foot.khipu.change(cx, |model| model.delete(index));
            }));
            div().pr(APART).child(delete)
        });
        let save = Button::new("save", t.save).accent().disabled(problem.is_some());
        let save = match problem {
            Some(problem) => save.tip(problem),
            None => save.action(keys::Save),
        };
        let right = div()
            .ml_auto()
            .flex_none()
            .flex()
            .items_center()
            .gap(GAP)
            .children(delete)
            .child(Button::new("cancel", t.cancel).action(keys::Back))
            .child(save);
        div()
            .border_t_1()
            .border_color(Theme::of(cx).palette.hairline)
            .pt(SECTION_GAP)
            .pb(px(2.0))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(SECTION_GAP)
            .gap_y(GAP)
            .child(left)
            .child(right)
    }
}
