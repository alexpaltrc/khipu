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

//! Consejos in the studio: what opens, where it goes and what the arrows lead to, and pictures of it.

use std::time::Duration;

use gpui::{TestAppContext, prelude::*};
use khipu_kit::studio::{SCALES, Stage, page, put_on, save, themes};

use super::*;
use crate::app::{AppState, sample};
use crate::i18n::Lang;
use crate::screens::main_window::MainWindow;
use crate::screens::shots::{WINDOW, open};

const TALL: (f32, f32) = (900.0, 900.0);

fn tips(name: &str, size: (f32, f32), scale: f32) -> (TestAppContext, Khipu, Stage<MainWindow>) {
    let mut state = sample(name, &[";hola"]);
    state.view = View::Tips;
    let (mut cx, khipu, stage) = open(state, size, scale, MainWindow::new);
    stage.settle(&mut cx);
    (cx, khipu, stage)
}

fn read<T>(khipu: &Khipu, cx: &TestAppContext, look: impl Fn(&AppState) -> T) -> T {
    khipu.model.read_with(cx, |model, _| look(model))
}

/// Opens every one of these, wherever they were.
fn unfold(khipu: &Khipu, cx: &mut TestAppContext, topics: &[usize]) {
    cx.update(|cx| {
        khipu.memory.tips.update(cx, |memory, cx| {
            memory.open = topics.iter().copied().collect();
            cx.notify();
        })
    });
}

#[test]
fn consejos_in_every_theme_scale_and_language() {
    let (mut cx, khipu, stage) = tips("tips-looks", TALL, 1.5);
    for (theme, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        for (what, topics) in [("shut", [].as_slice()), ("tray", &[9]), ("keys", &[12])] {
            unfold(&khipu, &mut cx, topics);
            stage.settle(&mut cx);
            if !topics.is_empty() {
                let handle = cx.update(|cx| khipu.memory.tips.read(cx).scroll.clone());
                handle.scroll_to_bottom();
                stage.draw(&mut cx);
            }
            save(&stage.shoot(&mut cx), &format!("tips-{what}-{theme}"));
            cx.update(|cx| khipu.memory.tips.update(cx, |memory, _| memory.scroll = ScrollHandle::new()));
        }
    }
    cx.update(|cx| put_on(themes()[0].1, cx));
    unfold(&khipu, &mut cx, &[]);
    for scale in SCALES {
        stage.rescale(&mut cx, scale);
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("tips-{scale}"));
    }
}

/// All of it open at once, in the narrowest window there is, in each language.
#[test]
fn everything_said_fits_in_every_language() {
    for lang in [Lang::Es, Lang::En, Lang::Fil, Lang::Hi] {
        let (mut cx, khipu, stage) = tips("tips-said", (620.0, 5200.0), 1.0);
        cx.update(|cx| {
            keys::speak(lang, cx);
            khipu.change(cx, |model| model.settings.lang = lang);
        });
        unfold(&khipu, &mut cx, &(0..13).collect::<Vec<_>>());
        stage.settle(&mut cx);
        let whole = cx.update(|cx| khipu.memory.tips.read(cx).scroll.max_offset());
        assert_eq!(whole.y, px(0.0), "{lang:?} is taller than this window: a part of it is not in the picture");
        save(&stage.shoot(&mut cx), &format!("tips-all-{lang:?}"));
        let said = cx.update(|cx| topics(khipu.model.read(cx), cx));
        for topic in &said {
            assert!(stage.heard(&mut cx, topic.title).is_some(), "{}", topic.title);
        }
        // No blank left to be filled.
        let words = said.iter().flat_map(|topic| &topic.parts).filter_map(|part| match part {
            Part::Text(text) | Part::About(_, text) => Some(text),
            _ => None,
        });
        for text in words {
            assert!(!["{keys}", "{settings}", "{options}", "{all}", "{pause}", "{transfer}"].iter().any(|blank| text.contains(blank)), "{text}");
        }
    }
}

/// The table is that of the window, in the names the keys have in this language.
#[test]
fn the_shortcuts_are_those_of_the_table() {
    let (mut cx, _, stage) = tips("tips-keys", TALL, 1.0);
    stage.tab_to(&mut cx, "Atajos de teclado");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    for keys in ["Ctrl+N", "Ctrl+L o Ctrl+F", "↑ ↓", "Entrar", "Supr", "F2", "Ctrl+Z Ctrl+Y", "Ctrl+S", "Esc", "Ctrl+clic", "Mayús+clic"] {
        assert!(stage.heard(&mut cx, keys).is_some(), "{keys}");
    }
}

/// With Tab: the way back, the way to make one, and the topics from the first. One at the foot of the
/// window is all in sight once it is open.
#[test]
fn a_topic_that_opens_is_gone_to() {
    for still in [false, true] {
        let (mut cx, khipu, stage) = tips("tips-open", WINDOW, 1.0);
        cx.update(|cx| cx.set_reduce_motion(still));
        let mut seen = Vec::new();
        for _ in 0..3 {
            stage.keys(&mut cx, "tab");
            seen.push(stage.focused_name(&mut cx));
        }
        assert_eq!(seen, ["Volver", "Nueva expansión", "Iniciar con Windows"]);
        stage.tab_to(&mut cx, "Atajos de teclado");
        stage.settle(&mut cx);
        stage.keys(&mut cx, "space");
        stage.settle(&mut cx);
        let last = stage.heard(&mut cx, "Mayús+clic").and_then(|node| node.bounds());
        assert!(last.is_some_and(|at| at.y1 <= f64::from(WINDOW.1)), "{last:?}");
        // Shut again, nothing is left of it.
        stage.keys(&mut cx, "space");
        stage.settle(&mut cx);
        assert!(stage.heard(&mut cx, "Mayús+clic").is_none());
        assert!(cx.update(|cx| khipu.memory.tips.read(cx).open.is_empty()));
    }
}

#[test]
fn the_ways_out() {
    for (keys, to_list) in [("escape", true), ("ctrl-n", false)] {
        let (mut cx, khipu, stage) = tips("tips-out", WINDOW, 1.0);
        stage.keys(&mut cx, keys);
        assert_eq!(read(&khipu, &cx, |model| matches!(model.view, View::List)), to_list);
        assert!(to_list || read(&khipu, &cx, |model| matches!(model.view, View::Edit(_))));
    }
}

#[test]
fn the_arrows_lead_to_the_hidden_theme() {
    let (mut cx, khipu, stage) = tips("tips-secret", WINDOW, 1.0);
    let found = |cx: &TestAppContext| read(&khipu, cx, |model| model.settings.khipu_theme_found && model.settings_open);
    // One held with Ctrl begins it again.
    stage.keys(&mut cx, "up up down down left ctrl-right left right");
    assert!(!found(&cx));
    // On a control, or on nothing.
    stage.keys(&mut cx, "up tab up up down down left right left right");
    assert!(found(&cx));
    // Ajustes is over it now, and what is pressed there is not said here.
    cx.update(|cx| khipu.change(cx, |model| model.khipu_spotlight = None));
    stage.keys(&mut cx, "up up down down left right left right");
    assert!(read(&khipu, &cx, |model| model.khipu_spotlight.is_none()));
}

#[test]
fn a_topic_opens_frame_by_frame() {
    for (theme, palette) in themes().into_iter().take(2) {
        let (mut cx, _, stage) = tips("tips-film", WINDOW, 1.0);
        cx.update(|cx| put_on(palette, cx));
        stage.tab_to(&mut cx, "Pausar y usar la bandeja");
        stage.settle(&mut cx);
        stage.keys(&mut cx, "enter");
        save(&stage.film(&mut cx, [0.0, 40.0, 900.0, 560.0], 12, 4), &format!("film-topic-{theme}"));
        assert_eq!(stage.settle(&mut cx), Duration::ZERO);
    }
}

/// The picture by itself, large, to look at.
#[test]
fn the_tray_in_every_theme() {
    for (theme, palette) in themes() {
        for scale in [1.0, 1.25, 2.0] {
            let mut cx = khipu_kit::studio::app();
            cx.update(|cx| put_on(palette, cx));
            let stage = page(&mut cx, (460.0, 340.0), scale, |_, cx| {
                let ground = Theme::of(cx).palette.window;
                div().child(div().size_full().bg(ground).p(px(24.0)).flex().flex_col().gap(px(24.0)).child(Tray::new(Moment::STILL)).child(Tray::new(Moment::STILL).scale(1.5)))
            });
            save(&stage.shoot(&mut cx), &format!("tray-{theme}-{scale}"));
        }
    }
}
