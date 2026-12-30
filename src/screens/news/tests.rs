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

//! The card in the studio: what takes it away and what does not, and pictures of it to look at.

use gpui::{ScrollDelta, point, px};
use khipu_kit::studio::{SCALES, Stage, put_on, save, themes};

use super::*;
use crate::app::sample;
use crate::i18n::Lang;
use crate::screens::main_window::MainWindow;
use crate::screens::shots::{WINDOW, open};

const TALL: (f32, f32) = (900.0, 760.0);

fn show(name: &str, size: (f32, f32), scale: f32) -> (gpui::TestAppContext, Khipu, Stage<MainWindow>) {
    let (mut cx, khipu, stage) = open(sample(name, &[";hola", ";firma", ";dir"]), size, scale, MainWindow::new);
    stage.settle(&mut cx);
    cx.update(|cx| khipu.change(cx, |model| model.whats_new_open = true));
    stage.settle(&mut cx);
    (cx, khipu, stage)
}

#[test]
fn the_card_in_every_theme_scale_and_language() {
    let (mut cx, khipu, stage) = show("news-looks", TALL, 1.5);
    for (theme, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        stage.draw(&mut cx);
        save(&stage.shoot(&mut cx), &format!("news-{theme}"));
    }
    cx.update(|cx| put_on(themes()[0].1, cx));
    for scale in SCALES {
        stage.rescale(&mut cx, scale);
        stage.draw(&mut cx);
        save(&stage.shoot(&mut cx), &format!("news-{scale}"));
    }
    stage.rescale(&mut cx, 1.0);
    for lang in [Lang::En, Lang::Fil, Lang::Hi] {
        cx.update(|cx| khipu.change(cx, |model| model.settings.lang = lang));
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("news-{lang:?}"));
    }
}

/// It is owed to whoever updated, and only somebody who says they have seen it is not shown it again.
#[test]
fn it_goes_only_when_somebody_says_so() {
    for way in ["enter", "Cerrar", "¡Genial!"] {
        let (mut cx, khipu, stage) = show("news-close", TALL, 1.0);
        let open = |cx: &gpui::TestAppContext| khipu.model.read_with(cx, |model, _| model.whats_new_open);
        stage.keys(&mut cx, "escape");
        stage.click(&mut cx, 20.0, 400.0);
        stage.keys(&mut cx, "ctrl-n");
        assert!(open(&cx), "neither Esc, nor a press outside, nor a shortcut of the list");
        assert!(khipu.model.read_with(&cx, |model, _| matches!(model.view, crate::app::View::List)));
        if way == "enter" {
            stage.keys(&mut cx, way);
        } else {
            stage.tab_to(&mut cx, way);
            stage.keys(&mut cx, "space");
        }
        assert!(!open(&cx), "{way}");
        assert_eq!(khipu.model.read_with(&cx, |model, _| model.settings.whats_new_seen.clone()).as_deref(), Some(RELEASE));
        stage.settle(&mut cx);
        // Gone, and the list has its shortcuts back.
        stage.keys(&mut cx, "ctrl-n");
        assert!(!khipu.model.read_with(&cx, |model, _| matches!(model.view, crate::app::View::List)));
    }
}

#[test]
fn it_is_read_in_a_short_window() {
    let (mut cx, khipu, stage) = show("news-short", (620.0, 540.0), 1.0);
    save(&stage.shoot(&mut cx), "news-short");
    stage.wheel(&mut cx, 310.0, 280.0, ScrollDelta::Pixels(point(px(0.0), px(-400.0))));
    stage.settle(&mut cx);
    save(&stage.shoot(&mut cx), "news-short-end");
    let read = stage.heard(&mut cx, "Novedades").and_then(|node| node.description().map(str::to_owned)).unwrap_or_default();
    for item in khipu.model.read_with(&cx, |model, _| items(model)) {
        assert!(read.contains(item.title) && read.contains(&item.line), "{}", item.title);
    }
}

#[test]
fn it_rises_and_falls() {
    for (theme, palette) in themes().into_iter().take(2) {
        let (mut cx, khipu, stage) = open(sample("news-film", &[";hola", ";firma"]), WINDOW, 1.0, MainWindow::new);
        cx.update(|cx| put_on(palette, cx));
        stage.settle(&mut cx);
        cx.update(|cx| khipu.change(cx, |model| model.whats_new_open = true));
        save(&stage.film(&mut cx, [200.0, 0.0, 500.0, 600.0], 16, 8), &format!("film-news-in-{theme}"));
        cx.update(|cx| khipu.change(cx, |model| model.dismiss_whats_new()));
        save(&stage.film(&mut cx, [200.0, 0.0, 500.0, 600.0], 12, 6), &format!("film-news-out-{theme}"));
    }
}
