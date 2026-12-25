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

//! The box as it is used, in both of its places. Every picture that is saved is one worth looking at
//! (`SHOTS`).

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{ClipboardItem, ClipboardKind, TestAppContext};
use khipu_kit::Theme;
use khipu_kit::studio::{self, SCALES, Stage, put_on, save, themes};

use super::*;
use crate::app::sample;
use crate::app::trial::{PROBE_TRIGGER, probe_reply};
use crate::i18n::Lang;
use crate::screens::keys;

/// A page with nothing but the box.
struct Page(Entity<Trial>);

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().p(px(18.0)).bg(Theme::of(cx).palette.card).child(self.0.clone())
    }
}

struct Bench {
    cx: TestAppContext,
    khipu: Khipu,
    stage: Stage<Page>,
}

impl Bench {
    /// With the keyboard in the box.
    fn new(welcome: bool, lang: Lang, scale: f32) -> Self {
        static OPENED: AtomicUsize = AtomicUsize::new(0);
        let mut state = sample(&format!("trial-{}", OPENED.fetch_add(1, Ordering::Relaxed)), &[";a", ";b"]);
        state.settings.lang = lang;
        let mut cx = studio::app();
        let khipu = cx.update(|cx| {
            keys::bind(cx);
            Khipu::new(state, cx)
        });
        let own = khipu.clone();
        let stage = Stage::open(&mut cx, (440.0, 160.0), scale, move |window, cx| {
            let trial = cx.new(|cx| Trial::new(&own, welcome, window, cx));
            window.focus(&trial.focus_handle(cx), cx);
            Page(trial)
        });
        stage.settle(&mut cx);
        Self { cx, khipu, stage }
    }

    fn write(&mut self, text: &str) {
        self.stage.write(&mut self.cx, text);
    }

    fn keys(&mut self, keys: &str) {
        self.stage.keys(&mut self.cx, keys);
    }

    /// What the box holds, which is what the model does.
    fn text(&self) -> String {
        self.cx.read(|cx| {
            let trial = self.stage.view.read(cx).0.read(cx);
            let text = trial.editor.read(cx).text().to_owned();
            assert_eq!(text, held(self.khipu.model.read(cx), trial.welcome));
            text
        })
    }

    fn expanded(&self) -> bool {
        self.khipu.model.read_with(&self.cx, |model, _| model.onboarding_expanded)
    }
}

#[test]
fn the_welcome_answers_its_trigger_in_each_language() {
    for lang in Lang::ALL {
        let mut bench = Bench::new(true, lang, 1.0);
        assert_eq!(bench.stage.focused_name(&mut bench.cx), lang.strings().onboarding_try_placeholder);
        bench.write(";khip");
        assert!(!bench.expanded());
        bench.write("u");
        assert_eq!((bench.text().as_str(), bench.expanded()), (probe_reply(lang), true));
        // The caret is after it, and one step back is the trigger.
        bench.write("!");
        assert_eq!(bench.text(), format!("{}!", probe_reply(lang)));
        bench.keys("ctrl-z ctrl-z");
        assert_eq!(bench.text(), PROBE_TRIGGER);
    }
}

#[test]
fn only_what_is_typed_in_one_go_expands() {
    let mut bench = Bench::new(false, Lang::Es, 1.0);
    bench.write(";");
    // Out of it and back.
    bench.keys("left right");
    bench.write("a");
    assert_eq!(bench.text(), ";a");
    bench.keys("ctrl-a");
    bench.write(";");
    bench.stage.click(&mut bench.cx, 100.0, 36.0);
    bench.write("a");
    assert_eq!(bench.text(), ";a");
    bench.keys("ctrl-a");
    bench.cx.update(|cx| cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(";a".into())));
    bench.keys("ctrl-v");
    assert_eq!(bench.text(), ";a");
    bench.keys("ctrl-a");
    bench.write(";a");
    assert_eq!(bench.text(), "text of ;a");
    // In the middle of a text too.
    bench.keys("home");
    bench.write(";b ");
    assert_eq!(bench.text(), "text of ;b text of ;a");
}

#[test]
fn paused_nothing_expands_and_what_ajustes_forgets_the_box_does_too() {
    let mut bench = Bench::new(false, Lang::Es, 1.0);
    let khipu = bench.khipu.clone();
    bench.cx.update(|cx| khipu.change(cx, |model| model.paused = true));
    bench.write(";a");
    assert_eq!(bench.text(), ";a");
    bench.cx.update(|cx| khipu.change(cx, |model| model.paused = false));
    assert_eq!(bench.text(), ";a", "and it stays through what else changes");
    bench.cx.update(|cx| khipu.change(cx, AppState::close_settings));
    assert_eq!(bench.text(), "");
    assert!(!bench.expanded());
}

#[test]
fn the_box_looks_right_in_every_theme_scale_and_language() {
    for (name, palette) in themes() {
        let mut bench = Bench::new(false, Lang::Es, 1.5);
        bench.cx.update(|cx| put_on(palette, cx));
        bench.write(";a");
        save(&bench.stage.shoot(&mut bench.cx), &format!("trial-{name}"));
    }
    for welcome in [false, true] {
        for scale in SCALES {
            let mut bench = Bench::new(welcome, Lang::Fil, scale);
            save(&bench.stage.shoot(&mut bench.cx), &format!("trial-{}-{scale}", if welcome { "welcome" } else { "ajustes" }));
        }
        for lang in Lang::ALL {
            let mut bench = Bench::new(welcome, lang, 1.0);
            save(&bench.stage.shoot(&mut bench.cx), &format!("trial-{}-{lang:?}", if welcome { "welcome" } else { "ajustes" }));
        }
    }
    // It grows to five lines, and then it scrolls.
    let mut bench = Bench::new(false, Lang::Es, 1.0);
    for _ in 0..8 {
        bench.write(";a");
        bench.keys("enter");
    }
    bench.stage.settle(&mut bench.cx);
    save(&bench.stage.shoot(&mut bench.cx), "trial-long");
}
