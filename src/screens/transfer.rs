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

//! The two dialogs about what goes in and out: which folders travel (`AppState::pending_transfer`),
//! with what of a file is left out of it, and what in the library cannot be used
//! (`AppState::review_open`). The second goes first when both are due.
//!
//! A file can have thousands of expansions that cannot be used, so only the ones in sight are drawn.
//!
//! **Not here:** reading, writing and merging (`crate::transfer`).

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Pixels, ScrollHandle, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::{CARD_X, GAP, RADIUS_LARGE, SECTION_GAP, WIDE, control_height};
use khipu_kit::{Button, Dialog, Face, Glide, Ink, Item, Label, Line, Look, Modal, Scrolling, Theme};

use crate::app::{AppState, TransferDirection};
use crate::i18n::{Strings, fill_count};
use crate::screens::Khipu;
use crate::transfer::{ImportIssue, Issue};

const WIDTH: Pixels = px(460.0);
/// How high a list gets: this much when it is only folders, and with what is left out as much as the
/// window has besides the rest of the dialog, between these two.
const FOLDERS: Pixels = px(200.0);
const REST: Pixels = px(303.0);
const LEAST: Pixels = px(112.0);
const MOST: Pixels = px(360.0);
/// One expansion that cannot be used, with the line over it.
/// How many more than those in sight are drawn, on each side.
const SPARE: usize = 8;
/// With fewer folders than this, all and none are as quick by hand.
const MANY: usize = 4;

/// Which folders travel, as it is shown: it is still there while it goes.
struct Pick {
    export: bool,
    /// The name, how many, and whether it goes.
    folders: Vec<(Option<String>, usize, bool)>,
    issues: Rc<[Issue]>,
}

impl Pick {
    fn chosen(&self) -> usize {
        self.folders.iter().filter(|(_, _, goes)| *goes).map(|(_, count, _)| count).sum()
    }
}

pub struct Transfer {
    khipu: Khipu,
    review: Modal<Rc<[Issue]>>,
    pick: Modal<Pick>,
    glide: Glide,
    scroll: ScrollHandle,
    _watching: Subscription,
}

impl Transfer {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut transfer = Self {
            khipu: khipu.clone(),
            review: Modal::default(),
            pick: Modal::default(),
            glide: Glide::default(),
            scroll: ScrollHandle::new(),
            _watching: cx.observe_in(&khipu.model, window, |transfer, _, window, cx| transfer.follow(window, cx)),
        };
        transfer.follow(window, cx);
        transfer
    }

    /// Opens and closes each with the model.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let model = self.khipu.model.read(cx);
        if model.review_open {
            if model.library_issues.is_empty() {
                // Everything was put right from somewhere else.
                return self.khipu.change(cx, |model| model.close_library_review());
            }
            if !self.review.is_open() {
                self.scroll = ScrollHandle::new();
                self.review.open(model.library_issues.as_slice().into(), window, cx);
            }
            return;
        }
        let pending = model.pending_transfer.as_ref().map(|pending| {
            let folders = pending.groups.iter().map(|group| (group.folder.clone(), group.count, group.selected)).collect();
            let issues = self.pick.content().filter(|_| self.pick.is_open()).map(|pick| pick.issues.clone());
            let issues = issues.unwrap_or_else(|| pending.issues.as_slice().into());
            Pick { export: matches!(pending.direction, TransferDirection::Export), folders, issues }
        });
        self.review.close(window, cx);
        match pending {
            Some(pick) => {
                if !self.pick.is_open() {
                    (self.scroll, self.glide) = (ScrollHandle::new(), Glide::default());
                }
                self.pick.open(pick, window, cx);
            }
            None => self.pick.close(window, cx),
        }
    }

    fn review(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Dialog> {
        let (issues, stage) = self.review.frame(window, cx)?;
        let (issues, t) = (issues.clone(), self.khipu.model.read(cx).t());
        let list = Scrolling::new("issues", &self.scroll).melting(Theme::of(cx).palette.card).max_h(room(window, px(0.0))).reading(t.upgrade_review);
        let close = |model: &mut AppState| model.close_library_review();
        Some(
            Dialog::new("review", t.upgrade_review, stage)
                .width(WIDTH)
                .about(t.upgrade_details)
                .on_accept(run(&self.khipu, close))
                .on_dismiss(run(&self.khipu, close))
                .child(list.child(rows(&issues, px(0.0), &self.scroll, t, cx)))
                .action(Button::new("close", t.banner_close_tip).accent().on_click(run(&self.khipu, close))),
        )
    }

    fn pick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Dialog> {
        let (pick, stage) = self.pick.frame(window, cx)?;
        let t = self.khipu.model.read(cx).t();
        let (chosen, blocked) = (pick.chosen(), pick.folders.is_empty());
        let title = match (pick.issues.is_empty(), pick.export) {
            (false, _) => t.import_button,
            (_, true) => t.transfer_pick_export_title,
            _ => t.transfer_pick_import_title,
        };
        let all = |id: &'static str, name, goes| {
            let every = move |model: &mut AppState| model.pending_transfer.iter_mut().flat_map(|pending| &mut pending.groups).for_each(|group| group.selected = goes);
            Button::new(id, name).subtle().on_click(run(&self.khipu, every))
        };
        let bulk = (pick.folders.len() >= MANY)
            .then(|| div().flex().gap(GAP).child(all("all", t.transfer_pick_all, true)).child(all("none", t.transfer_pick_none, false)));

        let lines = pick.folders.iter().enumerate().map(|(i, (name, count, goes))| {
            let turn = move |model: &mut AppState| {
                if let Some(group) = model.pending_transfer.as_mut().and_then(|pending| pending.groups.get_mut(i)) {
                    group.selected = !group.selected;
                }
            };
            let run = run::<(), _>(&self.khipu, turn);
            let name = name.clone().unwrap_or_else(|| t.no_folder.to_owned());
            let item = Item::new(name).detail(count.to_string()).checked(*goes).on_pick(move |_, window, cx| run(&(), window, cx));
            Line::new(("folder", i), item, &self.glide, i).tabbed()
        });
        let height = control_height(cx) * pick.folders.len() as f32;
        let lines = self.glide.under(Look::controls(&Theme::of(cx).palette), div().flex().flex_col().children(lines));
        let list = Scrolling::new("folders", &self.scroll).melting(Theme::of(cx).palette.card).child(lines);
        let list = if pick.issues.is_empty() {
            list.max_h(FOLDERS)
        } else {
            let above = if blocked { px(0.0) } else { SECTION_GAP };
            let heading = div().pt(above).pb(GAP).child(Label::strong(t.import_partial).truncate());
            let above = height + above + GAP + Face::STRONG.line_height(cx);
            let left = rows(&pick.issues, above, &self.scroll, t, cx);
            let bulk = if bulk.is_some() { control_height(cx) + WIDE } else { px(0.0) };
            list.max_h(room(window, bulk)).reading(t.import_partial).child(heading).child(left)
        };
        let total = match (blocked, pick.export) {
            (true, _) => t.import_blocked,
            (_, true) => t.transfer_pick_export_total,
            _ => t.transfer_pick_import_total,
        };
        let total = Label::new(fill_count(total, chosen, &[])).ink(Ink::Secondary).wrap();

        let (cancel, confirm) = (|model: &mut AppState| model.cancel_pending_transfer(), |model: &mut AppState| model.confirm_pending_transfer());
        let dialog = Dialog::new("pick", title, stage)
            .width(WIDTH)
            .on_dismiss(run(&self.khipu, cancel))
            .child(div().flex().flex_col().gap(WIDE).children(bulk).child(list).child(total));
        Some(if blocked {
            dialog.on_accept(run(&self.khipu, cancel)).action(Button::new("close", t.banner_close_tip).accent().on_click(run(&self.khipu, cancel)))
        } else {
            let go = Button::new("go", if pick.export { t.transfer_pick_export_go } else { t.transfer_pick_import_go });
            let accept = run(&self.khipu, confirm);
            dialog
                .on_accept(move |event, window, cx| {
                    if chosen > 0 {
                        accept(event, window, cx);
                    }
                })
                .action(go.accent().disabled(chosen == 0).on_click(run(&self.khipu, confirm)))
                .action(Button::new("cancel", t.cancel).on_click(run(&self.khipu, cancel)))
        })
    }
}

/// Runs `f` on the model.
fn run<E: ?Sized, F: Fn(&mut AppState) + 'static>(khipu: &Khipu, f: F) -> impl Fn(&E, &mut Window, &mut App) + 'static + use<E, F> {
    let khipu = khipu.clone();
    move |_, _, cx| khipu.change(cx, &f)
}

/// What a row of the list of what is left out takes.
fn row_height(cx: &App) -> f32 {
    let words = |face: Face| f32::from(face.line_height(cx));
    words(Face::CODE) + words(Face::CAPTION) + 21.0
}

/// How high the list of what is left out can be, with `more` in the dialog than its words.
fn room(window: &Window, more: Pixels) -> Pixels {
    (window.viewport_size().height - REST - more).clamp(LEAST, MOST)
}

/// The expansions that cannot be used, each with what is wrong with it, in a card. `above` is how far
/// down what `scroll` scrolls they start.
fn rows(issues: &[Issue], above: Pixels, scroll: &ScrollHandle, t: &'static Strings, cx: &App) -> AnyElement {
    let p = Theme::of(cx).palette;
    let tall = row_height(cx);
    let first = f32::from(-scroll.offset().y - above) / tall;
    let first = (first.max(0.0) as usize).saturating_sub(SPARE);
    let seen = (f32::from(MOST) / tall) as usize + SPARE * 2;
    let row = |(i, (place, trigger, issue)): (usize, &Issue)| {
        let why = match issue {
            ImportIssue::Duplicate => t.import_duplicate,
            ImportIssue::Trigger => t.import_bad_trigger,
            ImportIssue::EdgeSpace => t.import_edge_space,
            ImportIssue::Command => t.import_command,
            ImportIssue::Format => t.import_format,
        };
        div()
            .id(i)
            .absolute()
            .top(px(i as f32 * tall))
            .h(px(tall))
            .left_0()
            .right_0()
            .px(CARD_X)
            .when(i > 0, |el| el.border_t_1().border_color(p.hairline))
            .flex()
            .flex_col()
            .justify_center()
            .child(Label::code(format!("#{place}  {trigger}")).ink(Ink::Accent).truncate().whole(("trigger", i)).spoken("trigger"))
            .child(Label::caption(why).ink(Ink::Secondary).truncate().whole(("why", i)).spoken("why"))
    };
    div()
        .relative()
        .flex_none()
        .h(px(issues.len() as f32 * tall + 2.0))
        .rounded(RADIUS_LARGE)
        .bg(p.sunken)
        .border_1()
        .border_color(p.hairline)
        .children(issues.iter().enumerate().skip(first).take(seen).map(row))
        .into_any_element()
}

impl Render for Transfer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().children(self.pick(window, cx)).children(self.review(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{ScrollDelta, TestAppContext, point};
    use khipu_kit::studio::{SCALES, Stage, put_on, save, themes};

    use super::*;
    use crate::app::{PendingTransfer, TransferGroup, sample};
    use crate::i18n::Lang;
    use crate::screens::shots;
    use crate::transfer::Export;

    const SMALLEST: (f32, f32) = (620.0, 540.0);

    fn issues(count: usize) -> Vec<Issue> {
        let kinds = [ImportIssue::Format, ImportIssue::Duplicate, ImportIssue::Trigger, ImportIssue::EdgeSpace, ImportIssue::Command];
        let name = |i: usize| if i.is_multiple_of(3) { ";á".repeat(24) } else { format!(";ejemplo{i}") };
        (0..count).map(|i| (i + 1, name(i), kinds[i % kinds.len()])).collect()
    }

    fn pending(direction: TransferDirection, folders: usize, left: usize) -> PendingTransfer {
        let names = ["Trabajo", "Correos para clientes de otros países y sus respuestas", "Casa", "Escuela"];
        let folder = |i: usize| (i > 0).then(|| format!("{} {i}", names[i % names.len()]));
        PendingTransfer {
            direction,
            export: Export { khipu_export: 1, expansions: vec![] },
            groups: (0..folders).map(|i| TransferGroup { folder: folder(i), count: i * 3 + 1, selected: true }).collect(),
            issues: issues(left),
            left_out: 0,
        }
    }

    fn open(state: AppState, size: (f32, f32), scale: f32) -> (TestAppContext, Khipu, Stage<Transfer>) {
        let (mut cx, khipu, stage) = shots::open(state, size, scale, Transfer::new);
        stage.settle(&mut cx);
        (cx, khipu, stage)
    }

    /// The card is whole in the window, with the dimmed page all round it.
    fn fits(stage: &Stage<Transfer>, name: &str, cx: &mut TestAppContext) {
        let picture = stage.shoot(cx);
        save(&picture, name);
        let (w, h) = picture.dimensions();
        let page = picture.get_pixel(2, h / 2);
        assert!((0..w).all(|x| picture.get_pixel(x, 34) == page || x == 0) && (0..w).all(|x| picture.get_pixel(x, h - 20) == page), "{name}");
        // Not one pixel: that one may be on the line between two rows.
        assert!((0..4).any(|y| picture.get_pixel(w / 2, h / 2 + y) != page), "{name}");
    }

    #[test]
    fn library_review_fits_the_minimum_window_in_every_language_and_theme() {
        for lang in Lang::ALL {
            let mut state = sample("review-fits", &[";a"]);
            state.settings.lang = lang;
            state.library_issues = issues(30);
            state.review_open = true;
            let (mut cx, _khipu, stage) = open(state, SMALLEST, 1.0);
            for (name, palette) in themes() {
                cx.update(|cx| put_on(palette, cx));
                stage.settle(&mut cx);
                fits(&stage, &format!("revisar-{lang:?}-{name}"), &mut cx);
            }
            let close = lang.strings().banner_close_tip;
            assert!(stage.heard(&mut cx, close).is_some());
        }
    }

    #[test]
    fn import_review_fits_the_minimum_window_with_many_issues_in_each_language() {
        for lang in Lang::ALL {
            for folders in [0, 1, 12] {
                let mut state = sample("import-fits", &[";a"]);
                state.settings.lang = lang;
                state.pending_transfer = Some(pending(TransferDirection::Import, folders, 30));
                let (mut cx, _khipu, stage) = open(state, SMALLEST, 1.0);
                for (name, palette) in themes().into_iter().take(2) {
                    cx.update(|cx| put_on(palette, cx));
                    stage.settle(&mut cx);
                    fits(&stage, &format!("importar-{lang:?}-{folders}-{name}"), &mut cx);
                }
            }
        }
    }

    #[test]
    fn clipped_names_and_issues_are_readable_on_hover() {
        for scale in SCALES {
            for (name, transfer, y) in [
                ("folder-hover", pending(TransferDirection::Export, 12, 0), 214.0),
                ("issue-hover", pending(TransferDirection::Import, 1, 30), 206.0),
            ] {
                let mut state = sample(name, &[";a"]);
                state.pending_transfer = Some(transfer);
                let (mut cx, _, stage) = open(state, SMALLEST, scale);
                stage.point_at(&mut cx, 210.0, y);
                stage.play(&mut cx, std::time::Duration::from_millis(300));
                let before = stage.shoot(&mut cx);
                stage.play(&mut cx, std::time::Duration::from_millis(600));
                let after = stage.shoot(&mut cx);
                save(&after, &format!("{name}-{scale}"));
                // Below the row, so the hover colour alone cannot satisfy the test.
                let below = ((y + 20.0) * scale) as u32;
                assert!((below..below + 20).any(|y| (0..after.width()).any(|x| before.get_pixel(x, y) != after.get_pixel(x, y))), "{name} at {scale}");
                if name == "issue-hover" {
                    let full = format!("#1  {}", ";á".repeat(24));
                    assert!(stage.heard(&mut cx, &full).is_some());
                }
            }
        }
    }

    #[test]
    fn the_picker_at_every_scale() {
        for scale in SCALES {
            for folders in [2, 12] {
                let mut state = sample("pick-scale", &[";a"]);
                state.pending_transfer = Some(pending(TransferDirection::Export, folders, 0));
                let (mut cx, _khipu, stage) = open(state, SMALLEST, scale);
                fits(&stage, &format!("exportar-{folders}-{}", (scale * 100.0) as u32), &mut cx);
            }
        }
    }

    /// Each folder is let go of and taken by hand, or all at once, and with none there is no going on.
    #[test]
    fn folders_are_chosen_one_by_one_or_all_at_once() {
        let mut state = sample("pick-choose", &[";a"]);
        state.pending_transfer = Some(pending(TransferDirection::Import, 5, 0));
        let (mut cx, khipu, stage) = open(state, SMALLEST, 1.0);
        let goes = |cx: &TestAppContext| {
            khipu.model.read_with(cx, |model, _| model.pending_transfer.iter().flat_map(|pending| &pending.groups).filter(|group| group.selected).count())
        };
        stage.tab_to(&mut cx, "Trabajo 4");
        stage.keys(&mut cx, "enter");
        assert_eq!(goes(&cx), 4);
        stage.keys(&mut cx, "space");
        assert_eq!(goes(&cx), 5);
        stage.tab_to(&mut cx, "Ninguna");
        stage.keys(&mut cx, "enter");
        assert_eq!(goes(&cx), 0);
        // On a line Enter would take it, and on the dialog there is nothing to confirm.
        assert!(stage.heard(&mut cx, "Importar").is_some_and(|button| button.is_disabled()));
        stage.tab_to(&mut cx, "Todas");
        stage.keys(&mut cx, "enter");
        assert_eq!(goes(&cx), 5);
        stage.keys(&mut cx, "escape");
        stage.settle(&mut cx);
        assert!(khipu.model.read_with(&cx, |model, _| model.pending_transfer.is_none()));
        assert!(stage.heard(&mut cx, "Trabajo 4").is_none());
    }

    /// Of a file with thousands, the ones in sight are there wherever it is scrolled to, the last one too.
    #[test]
    fn a_long_list_is_drawn_where_it_is_looked_at() {
        let mut state = sample("review-long", &[";a"]);
        state.library_issues = issues(5000);
        state.review_open = true;
        let (mut cx, khipu, stage) = open(state, SMALLEST, 1.0);
        let trigger = |place: usize| format!("#{place}  ;ejemplo{}", place - 1);
        assert!(stage.heard(&mut cx, &trigger(2)).is_some() && stage.heard(&mut cx, &trigger(5000)).is_none());
        stage.wheel(&mut cx, 310.0, 250.0, ScrollDelta::Pixels(point(px(0.0), px(-20_000.0))));
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), "revisar-lejos");
        assert!(stage.heard(&mut cx, &trigger(2)).is_none());
        stage.keys(&mut cx, "tab end");
        stage.play(&mut cx, std::time::Duration::from_secs(4));
        stage.settle(&mut cx);
        assert!(stage.heard(&mut cx, &trigger(5000)).is_some());
        save(&stage.shoot(&mut cx), "revisar-final");

        // It goes before a transfer that is waiting, and once everything is right it is not there.
        cx.update(|cx| khipu.change(cx, |model| model.pending_transfer = Some(pending(TransferDirection::Import, 2, 0))));
        stage.settle(&mut cx);
        assert!(stage.heard(&mut cx, "Importar").is_none());
        cx.update(|cx| khipu.change(cx, |model| model.library_issues.clear()));
        stage.settle(&mut cx);
        assert!(khipu.model.read_with(&cx, |model, _| !model.review_open));
        assert!(stage.heard(&mut cx, "Importar").is_some());
    }
}
