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

//! What can be done to a folder: its name, whether its expansions work, the prefix of its triggers,
//! exporting it and deleting it.
//!
//! The name is kept on leaving its field, and with it on leaving the page; Esc in the field brings back
//! the one there was. A new prefix says what it would do to each trigger as it is typed, and does it
//! only when it is applied: typed and not applied, it waits for the next time ([`Memory`]). Nothing
//! asks before deleting, because the island takes it back.
//!
//! **Not here:** what is in it ([`super::library`]), and what a new prefix does to a trigger
//! (`crate::folders`).

#[cfg(test)]
mod tests;

use gpui::{AnyElement, App, Context, Entity, FocusHandle, Focusable, Pixels, ScrollHandle, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::{GAP, ROW_GAP, SECTION_GAP, STACK_GAP, TIGHT, WIDE, control_height, grown, page_margin};
use khipu_kit::motion::{Presence, span};
use khipu_kit::{Button, Card, CardRow, Editor, Face, FieldEvent, Icon, Ink, Label, Notice, Scrolling, Switch, TextField, Theme, Tone, Unfold, glyph, inset};

use super::settings::question::{column, renamed};
use super::{Khipu, keys};
use crate::app::{AppState, View, words};
use crate::folders;
use crate::i18n::{fill, fill_count};
use crate::yaml::model::MatchEntry;

/// The widest the cards get: from the words of a row to its control is no long way.
const COLUMN: Pixels = px(600.0);
/// Between what the folder is and deleting it.
const APART: Pixels = px(20.0);
const NAME: Pixels = px(220.0);
const PREFIX: Pixels = px(64.0);
/// How many triggers are shown with what they would be, before the rest is only counted.
const SHOWN: usize = 6;

/// What is kept while the window is closed.
#[derive(Default)]
pub struct Memory {
    /// A prefix that was typed and not applied, and whose.
    prefix: Option<(String, String)>,
    /// The same of a name.
    name: Option<(String, String)>,
}

/// What the prefix in the field would do: how many triggers it changes, and the first of them as they
/// are and as they would be.
#[derive(Clone)]
struct Plan {
    count: usize,
    shown: Vec<(String, String)>,
}

/// What is under the prefix, one over another: each comes and goes by itself, so that from what is
/// wrong to what would change nothing jumps.
#[derive(Default)]
struct Under {
    error: Presence<String>,
    plan: Presence<Plan>,
    /// The button, and how many it is for: none while something is wrong.
    apply: Presence<usize>,
}

/// Shows what there is, or takes away what there was.
fn put<T>(place: &mut Presence<T>, what: Option<T>) {
    match what {
        Some(what) => place.show(what),
        None => place.hide(),
    }
}

pub struct Folder {
    khipu: Khipu,
    /// The one it is about, by the name it has now.
    folder: String,
    root: FocusHandle,
    name: Entity<Editor>,
    prefix: Entity<Editor>,
    under: Under,
    scroll: ScrollHandle,
    _watching: [Subscription; 4],
}

fn folder_of(model: &AppState) -> Option<String> {
    match &model.view {
        View::FolderOptions(folder) => Some(folder.clone()),
        _ => None,
    }
}

impl Folder {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let folder = folder_of(khipu.model.read(cx)).unwrap_or_default();
        let of_this = |kept: &Option<(String, String)>| kept.clone().filter(|(whose, _)| *whose == folder).map(|(_, typed)| typed);
        let memory = khipu.memory.folder.read(cx);
        let (named, kept) = (of_this(&memory.name), of_this(&memory.prefix));
        let prefix = kept.unwrap_or_else(|| {
            let list = khipu.list(cx);
            let own = list.folders.get(&folder).and_then(|info| info.prefixes.first()).filter(|prefix| !prefix.is_empty());
            own.unwrap_or(&khipu.model.read(cx).settings.prefix).clone()
        });
        let name = cx.new(|cx| Editor::line(window, cx).with_text(named.as_deref().unwrap_or(&folder)));
        let prefix = cx.new(|cx| Editor::line(window, cx).with_text(&prefix));
        let mut page = Self {
            _watching: [
                cx.observe(&khipu.model, |page, _, cx| page.follow(cx)),
                cx.subscribe(&name, |page, name, event, cx| match event {
                    FieldEvent::Changed => {
                        let typed = Some((page.folder.clone(), name.read(cx).text().to_owned()));
                        page.khipu.memory.folder.update(cx, |memory, _| memory.name = typed);
                    }
                    FieldEvent::Enter { .. } => page.keep_name(cx),
                    _ => {}
                }),
                // Said in the middle of a frame, when nobody would be told of a change.
                cx.on_blur(&name.focus_handle(cx), window, |_, window, cx| cx.defer_in(window, |page, _, cx| page.keep_name(cx))),
                cx.subscribe(&prefix, |page, prefix, event, cx| match event {
                    FieldEvent::Changed => {
                        let typed = Some((page.folder.clone(), prefix.read(cx).text().to_owned()));
                        page.khipu.memory.folder.update(cx, |memory, _| memory.prefix = typed);
                        page.follow(cx);
                    }
                    FieldEvent::Enter { .. } => page.apply(cx),
                    _ => {}
                }),
            ],
            khipu: khipu.clone(),
            folder,
            root: cx.focus_handle(),
            name,
            prefix,
            under: Under::default(),
            scroll: ScrollHandle::new(),
        };
        page.under = match page.look(cx) {
            None => Under::default(),
            Some(Ok(plan)) => Under { apply: Presence::of(plan.count), plan: Presence::of(plan), ..Under::default() },
            Some(Err(error)) => Under { apply: Presence::of(0), error: Presence::of(error), ..Under::default() },
        };
        // Opened on one that is not there, it goes at once.
        cx.defer_in(window, |page, _, cx| page.follow(cx));
        page
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(folder) = folder_of(self.khipu.model.read(cx)) else { return };
        if folder != self.folder {
            self.name.update(cx, |name, cx| name.set_text(&folder, cx));
            // A prefix that was waiting goes on being this folder's.
            self.khipu.memory.folder.update(cx, |memory, _| {
                if let Some((whose, _)) = memory.prefix.as_mut().filter(|(whose, _)| *whose == self.folder) {
                    whose.clone_from(&folder);
                }
            });
            self.folder = folder;
        }
        if !self.khipu.list(cx).folder_names.contains(&self.folder) {
            // It went from somewhere else, and there is nothing to be done to it.
            return self.khipu.change(cx, |model| model.view = View::List);
        }
        let (plan, error) = match self.look(cx) {
            None => (None, None),
            Some(Ok(plan)) => (Some(plan), None),
            Some(Err(error)) => (None, Some(error)),
        };
        put(&mut self.under.apply, plan.as_ref().map(|plan| plan.count).or(error.is_some().then_some(0)));
        put(&mut self.under.plan, plan);
        put(&mut self.under.error, error);
    }

    /// What the prefix in the field would do now, if it would do anything, or why it cannot be.
    fn look(&self, cx: &App) -> Option<Result<Plan, String>> {
        let model = self.khipu.model.read(cx);
        if self.triggers(model).is_empty() {
            return None;
        }
        match folders::plan(&model.match_file.entries, &model.settings, &self.folder, self.prefix.read(cx).text().trim()) {
            Ok(renames) if renames.is_empty() => None,
            Ok(renames) => Some(Ok(Plan {
                count: renames.len(),
                shown: renames.into_iter().take(SHOWN).map(|rename| (rename.old, rename.new)).collect(),
            })),
            Err(error) => Some(Err(words::prefix_error(model, &error))),
        }
    }

    fn triggers(&self, model: &AppState) -> Vec<String> {
        let own = |entry: &MatchEntry| match entry {
            MatchEntry::Simple(one) if model.settings.folder_of(&one.trigger) == Some(&self.folder) => Some(one.trigger.clone()),
            _ => None,
        };
        model.match_file.entries.iter().filter_map(own).collect()
    }

    /// The name in the field is the folder's. If it cannot be, the one it has is back in the field.
    fn keep_name(&mut self, cx: &mut Context<Self>) {
        self.khipu.memory.folder.update(cx, |memory, _| memory.name = None);
        let (folder, new) = (self.folder.clone(), self.name.read(cx).text().trim().to_owned());
        if !new.is_empty() && new != folder {
            self.khipu.change(cx, |model| model.rename_folder(&folder, &new));
        }
        let now = folder_of(self.khipu.model.read(cx)).unwrap_or_else(|| self.folder.clone());
        self.name.update(cx, |name, cx| {
            if name.text() != now {
                name.set_text(&now, cx);
            }
        });
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        if matches!(self.look(cx), Some(Ok(_))) {
            let (folder, prefix) = (self.folder.clone(), self.prefix.read(cx).text().trim().to_owned());
            self.khipu.memory.folder.update(cx, |memory, _| memory.prefix = None);
            self.khipu.change(cx, |model| model.apply_folder_prefix(&folder, &prefix));
        }
    }

    /// To the folder, under the name it has by then.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.keep_name(cx);
        self.khipu.change(cx, |model| {
            let folder = folder_of(model);
            model.show_folder(folder);
        });
    }

    fn back(&mut self, _: &keys::Back, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx);
        if name.focus_handle(cx).is_focused(window) && name.text() != self.folder {
            self.name.update(cx, |name, cx| name.set_text(&self.folder, cx));
        } else {
            self.leave(cx);
        }
    }

    /// What the new prefix does, under its row.
    fn under(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let error = self.under.error.frame(window, cx);
        let plan = self.under.plan.frame(window, cx);
        let (&count, share) = self.under.apply.frame(window, cx)?;
        let model = self.khipu.model.read(cx);
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);
        let part = |id: &'static str, share: f32, el: AnyElement| Unfold::new(id, share).child(div().opacity(span(share, 0.4, 1.0)).child(el));
        let error = error.map(|(error, share)| {
            let said = Notice::new(Tone::Error).child(Label::new(error).wrap());
            part("error", share, said.into_any_element())
        });
        let plan = plan.map(|(plan, share)| {
            let wide = column(plan.shown.iter().map(|(old, _)| old.as_str()), window, cx);
            let rows = plan.shown.iter().enumerate().map(|(i, (old, new))| div().id(i).child(renamed(old, new, wide, cx)));
            let more = plan.count.saturating_sub(SHOWN);
            let more = (more > 0).then(|| {
                let more = fill(text("y {n} más", "and {n} more", "at {n} pa", "और {n}"), &[("n", &more.to_string())]);
                Label::caption(more).ink(Ink::Secondary)
            });
            let rows = inset(cx).flex().flex_col().py(TIGHT).children(rows).children(more.map(|more| div().py(TIGHT).child(more)));
            part("plan", share, rows.into_any_element())
        });
        let apply = text("Aplicar", "Apply", "Ilapat", "लागू करें");
        let name = if count > 0 { format!("{apply}  ·  {count}") } else { apply.to_owned() };
        let apply = Button::new("apply", name).accent().disabled(count == 0).on_click(cx.listener(|page, _, window, cx| {
            // The button goes with what it did, and the keyboard was on it.
            page.prefix.update(cx, |prefix, cx| prefix.focus(window, cx));
            page.apply(cx);
        }));
        let note = text(
            "Solo cambian los activadores. El texto se conserva.",
            "Only the triggers change. The text stays.",
            "Mga trigger lang ang magbabago. Pareho ang teksto.",
            "केवल ट्रिगर बदलेंगे। टेक्स्ट वही रहेगा।",
        );
        let note = div().flex_1().min_w_0().children((count > 0).then(|| Label::caption(note).ink(Ink::Secondary).wrap()));
        let foot = div().pt(WIDE).flex().items_center().gap(WIDE).child(note).child(apply);
        let foot = part("foot", share, foot.into_any_element());
        // The row makes room for what is under it at once: that room opens with the rest.
        let shut = -ROW_GAP * (1.0 - share);
        Some(div().mt(shut).flex().flex_col().children(error).children(plan).child(foot).into_any_element())
    }

    fn prefix_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> CardRow {
        let under = self.under(window, cx);
        let list = self.khipu.list(cx);
        let model = self.khipu.model.read(cx);
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);
        let title = text("Prefijo", "Prefix", "Prefix", "उपसर्ग");
        let prefixes = list.folders.get(&self.folder).map(|info| &info.prefixes).filter(|prefixes| prefixes.len() > 1);
        let about = if let Some(prefixes) = prefixes {
            let none = text("sin prefijo", "no prefix", "walang prefix", "कोई उपसर्ग नहीं");
            let each: Vec<_> = prefixes.iter().map(|prefix| if prefix.is_empty() { none.to_owned() } else { format!("«{prefix}»") }).collect();
            let several = text(
                "Usa varios: {list}. Uno nuevo los une a todos.",
                "It uses several: {list}. A new one joins them all.",
                "Iba-iba ang gamit: {list}. Pag-iisahin sila ng bago.",
                "कई उपयोग में हैं: {list}। नया सबको एक कर देगा।",
            );
            fill(several, &[("list", &each.join(", "))])
        } else {
            text("Lo que va antes de cada activador.", "What comes before each trigger.", "Ang nauuna sa bawat trigger.", "हर ट्रिगर से पहले आने वाला।").to_owned()
        };
        let error = self.under.error.content().filter(|_| self.under.error.is_shown()).cloned();
        let field = TextField::new(&self.prefix, title).code().error(error.map(Into::into));
        let row = CardRow::new(title).about(about).control(div().w(grown(PREFIX, cx)).child(field));
        match under {
            Some(under) => row.below(under),
            None => row,
        }
    }
}

impl Focusable for Folder {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for Folder {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prefix = self.prefix_row(window, cx);
        let model = self.khipu.model.read(cx);
        let t = model.t();
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);
        let triggers = self.triggers(model);
        let count = triggers.len();
        let off = triggers.iter().filter(|trigger| model.match_file.is_off(trigger)).count();
        let margin = page_margin(window.viewport_size().width);

        let back = Button::new("back", t.back).subtle().leading(Icon::new(glyph::BACK)).action(keys::Back).on_click(cx.listener(|page, _, _, cx| page.leave(cx)));
        // Level with the first line, which is the title.
        let line = Face::TITLE.line_height(cx);
        let side = || div().flex_1().h(line).flex().items_center();
        let title = div()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .child(div().max_w_full().child(Label::title(self.folder.clone()).truncate().whole("whole")))
            .child(Label::new(words::count_label(model, count)).ink(Ink::Secondary));
        let header = div().w_full().flex_none().flex().gap(GAP).child(side().child(back)).child(title).child(side());

        let name = text("Nombre", "Name", "Pangalan", "नाम");
        let room = (window.viewport_size().width - margin * 2.0).min(COLUMN) * 0.45;
        let field = div().w(grown(NAME, cx).min(room)).child(TextField::new(&self.name, name));
        let name = CardRow::new(name)
            .about(text(
                "Cambiarlo no toca los activadores ni el texto.",
                "Renaming leaves the triggers and the text alone.",
                "Hindi nito binabago ang mga trigger o ang teksto.",
                "नाम बदलने से ट्रिगर या टेक्स्ट नहीं बदलते।",
            ))
            .control(field);

        let works = text("Encendida", "On", "Nakabukas", "चालू");
        let about = if off > 0 && off < count {
            let mixed = text("{k} de {n} apagadas.", "{k} of {n} off.", "{k} sa {n} ang nakapatay.", "{n} में से {k} बंद।");
            fill(mixed, &[("k", &off.to_string()), ("n", &count.to_string())])
        } else {
            text(
                "Si la apagas, no se expande ni sale en el buscador.",
                "When off, it neither expands nor shows in search.",
                "Kapag nakapatay, hindi nag-e-expand o lumalabas sa paghahanap.",
                "बंद होने पर न विस्तार होता है, न खोज में दिखता है।",
            )
            .to_owned()
        };
        let khipu = self.khipu.clone();
        let switch = Switch::new("works", works, off < count).on_change(move |on, _, cx| khipu.change(cx, |model| model.set_off(&triggers, !on)));

        let run = |f: fn(&mut AppState, &str)| {
            let (khipu, folder) = (self.khipu.clone(), self.folder.clone());
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| khipu.change(cx, |model| f(model, &folder))
        };
        let export = text("Exportar", "Export", "I-export", "निर्यात");
        let export = CardRow::new(export)
            .about(text(
                "Guárdala en un archivo para llevarla a otra computadora.",
                "Save it to a file to take it to another computer.",
                "I-save sa file para madala sa ibang computer.",
                "दूसरे कंप्यूटर पर ले जाने के लिए फ़ाइल में सहेजें।",
            ))
            .control(Button::new("export", export).on_click(run(AppState::export_folder)));
        let own = Card::default().child(name);
        // With nothing in it there is nothing to switch, change or export.
        let own = if count > 0 { own.child(CardRow::new(works).about(about).control(switch)).child(prefix).child(export) } else { own };

        let delete = CardRow::new(text("Eliminar carpeta", "Delete folder", "Tanggalin ang folder", "फ़ोल्डर हटाएँ"));
        let delete = if count == 0 {
            delete.about(text(
                "Está vacía: no se elimina ninguna expansión.",
                "It is empty: no expansion is deleted.",
                "Walang laman: walang expansion na matatanggal.",
                "यह खाली है: कोई विस्तार नहीं हटेगा।",
            ))
        } else {
            let all = text(
                "Su {n} expansión se elimina con ella.|Sus {n} expansiones se eliminan con ella.",
                "Its {n} expansion goes with it.|Its {n} expansions go with it.",
                "Matatanggal din ang {n} expansion nito.",
                "इसका {n} विस्तार भी हट जाएगा।|इसके {n} विस्तार भी हट जाएँगे।",
            );
            delete.warning(fill_count(all, count, &[]))
        };
        let delete = delete.control(Button::new("delete", t.delete).danger().on_click(run(AppState::delete_folder)));

        // The bar and the rings of the keyboard go in the margin.
        let cards = div().w_full().max_w(COLUMN).flex().flex_col().gap(APART).child(own).child(Card::default().child(delete));
        let page = div().px(WIDE).pt(TIGHT).pb(STACK_GAP).flex().flex_col().items_center().child(cards);
        div()
            .track_focus(&self.root)
            .size_full()
            .on_action(cx.listener(Self::back))
            .flex()
            .flex_col()
            .gap(SECTION_GAP)
            .px(margin)
            .pt(margin - TIGHT)
            .child(header.min_h(control_height(cx)))
            .child(Scrolling::new("page", &self.scroll).melting(Theme::of(cx).page()).flex_1().mx(-WIDE).child(page))
    }
}
