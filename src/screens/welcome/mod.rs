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

//! The first time: what Khipu does, shown typing by itself, and a box to try it in. Four steps with
//! one idea each, and one way out, which is the end of them.
//!
//! One step leaves before the next comes in: what is on the page is never of two at once. The next
//! comes a piece after another, from the side it is on, and none of it moves what is round it.
//!
//! **Not here:** what the demonstration types (`crate::app::welcome`), and what the box does with
//! what is typed in it (`crate::app::trial`). How the demonstration is played is [`demo`]'s, and how
//! the icon is dragged [`gesture`]'s.

mod demo;
mod gesture;
mod reel;

#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, BoxShadow, Context, Div, Entity, FocusHandle, Focusable, Pixels, RenderImage, Role, ScrollHandle, Subscription, Task, Window, black,
    div, img, prelude::*, px,
};
use khipu_kit::metrics::{ROW_GAP, SECTION_GAP, TIGHT, WIDE, control_height, grown, page_margin};
use khipu_kit::motion::{ARRIVE, Cascade, LEAVE, SETTLE, Spring};
use khipu_kit::{Button, Face, Ink, Label, Scrolling, Theme};

use self::reel::Reel;
use crate::app::View;
use crate::app::trial::{PATIENCE, PROBE_TRIGGER, went_astray};
use crate::app::welcome::examples;
use crate::app::words::text;
use crate::i18n::fill;
use crate::screens::tips::tray::{self, Moment, Tray};
use crate::screens::{Khipu, picture, trial::Trial};

const STEPS: usize = 4;
/// Which of them has the box to try it in.
const TRYING: usize = 2;
const COLUMN: Pixels = px(560.0);
const PICTURE: Pixels = px(440.0);
/// The tip is one line in every window that has the room.
const TIP: Pixels = px(680.0);
/// Between the words of a step and what they are about.
const APART: Pixels = px(28.0);
const LOGO: f32 = 96.0;
const DOT: f32 = 6.0;
const LONG_DOT: f32 = 20.0;
/// How far to the side each piece starts, and how long after the one before.
const SLIDE: f32 = 14.0;
const EACH: Duration = Duration::from_millis(70);
/// The most pieces a step has, with its tip, which is always the last to come.
const PIECES: usize = 4;
/// So little is left of a step that the next can take its place.
const GONE: f32 = 0.03;

/// What is kept while the window is closed.
#[derive(Default)]
pub struct Memory {
    step: usize,
}

pub struct Welcome {
    khipu: Khipu,
    root: FocusHandle,
    next: FocusHandle,
    trial: Entity<Trial>,
    /// The step in sight, which is the one before until it has gone, how much of it is left, and the
    /// side it came from.
    shown: usize,
    left: Spring,
    side: f32,
    pieces: Cascade,
    scroll: ScrollHandle,
    dots: [Spring; STEPS],
    back: Spring,
    reel: Reel,
    logo: Option<(u32, Arc<RenderImage>)>,
    /// What the box holds, since when, and what looks at it again once nobody is typing.
    probe: String,
    since: Instant,
    patience: Option<Task<()>>,
    /// How much there is of what is said when it worked, and when it did not.
    worked: Spring,
    hint: Spring,
    _watching: [Subscription; 3],
}

impl Welcome {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let next = cx.focus_handle();
        window.focus(&next, cx);
        let step = khipu.memory.welcome.read(cx).step;
        let mut pieces = Cascade::new(EACH);
        pieces.show(Duration::ZERO);
        let mut welcome = Self {
            khipu: khipu.clone(),
            root: cx.focus_handle(),
            next,
            trial: cx.new(|cx| Trial::new(khipu, true, window, cx)),
            shown: step,
            left: Spring::phase(1.0),
            side: 1.0,
            pieces,
            scroll: ScrollHandle::new(),
            dots: std::array::from_fn(|i| Spring::phase(f32::from(i == step))),
            back: Spring::phase(f32::from(step > 0)),
            reel: Reel::default(),
            logo: None,
            probe: String::new(),
            since: cx.background_executor().now(),
            patience: None,
            worked: Spring::phase(f32::from(khipu.model.read(cx).onboarding_expanded)),
            hint: Spring::phase(0.0),
            _watching: [
                cx.observe(&khipu.model, |welcome, _, cx| welcome.follow(cx)),
                cx.observe(&khipu.memory.welcome, |_, _, cx| cx.notify()),
                // What plays by itself stands still behind another window.
                cx.observe_window_activation(window, |_, _, cx| cx.notify()),
            ],
        };
        welcome.follow(cx);
        welcome
    }

    /// Every change of what the box holds is somebody still at it.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let held = &self.khipu.model.read(cx).welcome_trial.text;
        if *held != self.probe {
            self.probe = held.clone();
            self.since = cx.background_executor().now();
            self.patience = Some(cx.spawn(async move |welcome, cx| {
                cx.background_executor().timer(PATIENCE).await;
                let _ = welcome.update(cx, |_, cx| cx.notify());
            }));
        }
        cx.notify();
    }

    fn step(&self, cx: &App) -> usize {
        self.khipu.memory.welcome.read(cx).step
    }

    fn forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let step = self.step(cx) + 1;
        if step == STEPS {
            self.khipu.memory.welcome.update(cx, |memory, _| memory.step = 0);
            self.khipu.change(cx, |model| {
                model.finish_onboarding();
                model.view = View::List;
            });
        } else {
            self.go(step, window, cx);
        }
    }

    fn go(&mut self, step: usize, window: &mut Window, cx: &mut Context<Self>) {
        // Neither the box that is leaving nor a button that is not on the first step keeps the keyboard.
        if step == 0 || self.trial.focus_handle(cx).is_focused(window) {
            window.focus(&self.next, cx);
        }
        self.khipu.memory.welcome.update(cx, |memory, cx| {
            memory.step = step;
            cx.notify();
        });
    }

    /// Moves on what is between one step and another. Returns how much there is of each piece.
    fn turn(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<f32> {
        let step = self.step(cx);
        self.left.to(f32::from(self.shown == step), LEAVE);
        if self.left.frame(window, cx) <= GONE && self.shown != step {
            self.side = if step > self.shown { 1.0 } else { -1.0 };
            self.shown = step;
            self.left.jump(1.0);
            self.pieces = Cascade::new(EACH);
            self.pieces.show(Duration::ZERO);
            self.scroll = ScrollHandle::new();
            self.reel = Reel::default();
            if step == TRYING && !self.khipu.model.read(cx).covered() {
                let field = self.trial.focus_handle(cx);
                window.defer(cx, move |window, cx| window.focus(&field, cx));
            }
        }
        self.pieces.frame(PIECES, window, cx)
    }

    /// A piece of the step, of which `share` has come.
    fn piece(&self, share: f32, piece: impl IntoElement) -> Div {
        let share = share.clamp(0.0, 1.0);
        let aside = SLIDE * (1.0 - share) * self.side;
        div().relative().left(px(aside)).opacity(share * self.left.value().clamp(0.0, 1.0)).flex().flex_col().items_center().w_full().child(piece)
    }

    /// How wide a step can be in this window.
    fn width(&self, window: &Window, cx: &App) -> Pixels {
        let all = window.viewport_size().width;
        grown(COLUMN, cx).min(all - page_margin(all) * 2.0)
    }

    fn body(&mut self, share: &[f32], window: &mut Window, cx: &mut Context<Self>) -> Div {
        let page = div().w_full().max_w(grown(COLUMN, cx)).flex().flex_col().items_center();
        match self.shown {
            0 => self.hello(page, share, window, cx),
            1 => self.what(page, share, window, cx),
            TRYING => self.try_it(page, share, window, cx),
            _ => self.closing(page, share, window, cx),
        }
    }

    fn hello(&mut self, page: Div, share: &[f32], window: &Window, cx: &App) -> Div {
        let version = fill(self.khipu.model.read(cx).t().onboarding_version, &[("version", env!("CARGO_PKG_VERSION"))]);
        let logo = self.logo(window, cx);
        page.child(self.piece(share[0], logo))
            .child(self.piece(share[1], title("Khipu")).pt(px(26.0)))
            .child(self.piece(share[2], Label::new(version).ink(Ink::Secondary).spoken("version")).pt(TIGHT))
    }

    /// The bird on its square, as the taskbar shows it. In any theme: it is who it is.
    fn logo(&mut self, window: &Window, cx: &App) -> Div {
        let side = (LOGO * window.scale_factor()).round() as u32;
        if self.logo.as_ref().is_none_or(|(drawn, _)| *drawn != side) {
            self.logo = Some((side, picture(crate::icons::app(side))));
        }
        let p = Theme::of(cx).palette;
        let ink = black().opacity(p.by_depth(0.18, 0.35));
        let shadow = BoxShadow::new(px(0.0), px(7.0), ink).blur_radius(px(18.0));
        div()
            .size(px(LOGO))
            .rounded(px(LOGO * 0.22))
            .when(!p.contrast, |el| el.shadow(vec![shadow]))
            .children(self.logo.as_ref().map(|(_, logo)| img(logo.clone()).size_full()))
    }

    fn what(&mut self, page: Div, share: &[f32], window: &Window, cx: &mut Context<Self>) -> Div {
        let model = self.khipu.model.read(cx);
        let t = model.t();
        let lang = model.settings.lang;
        let examples = examples(lang, &model.settings.prefix);
        let heads = [text(model, "Activador", "Trigger", "Trigger", "ट्रिगर"), text(model, "Texto", "Text", "Teksto", "टेक्स्ट")];
        let demo = if cx.reduce_motion() {
            demo::still(&examples, heads, window, cx)
        } else {
            let clock = self.reel.frame(|clock| demo::rest(clock, &examples), window, cx);
            demo::playing(&examples, heads, clock, cx)
        };
        page.child(self.piece(share[0], title(t.onboarding_what_title)))
            .child(self.piece(share[1], paragraph("what", t.onboarding_what_body, self.width(window, cx), window, cx)).pt(ROW_GAP))
            .child(self.piece(share[2], demo.max_w(grown(PICTURE, cx))).pt(APART))
    }

    fn try_it(&mut self, page: Div, share: &[f32], window: &Window, cx: &mut Context<Self>) -> Div {
        let model = self.khipu.model.read(cx);
        let (t, worked) = (model.t(), model.onboarding_expanded);
        let waited = cx.background_executor().now().duration_since(self.since);
        self.hint.to(f32::from(went_astray(&self.probe, worked, waited)), ARRIVE);
        let hint = self.hint.frame(window, cx);
        // One goes before the other comes: they are said in the same place.
        if worked && hint <= GONE {
            self.worked.to(1.0, ARRIVE);
        }
        let said = self.worked.frame(window, cx);
        // Both in the one place, which is as tall as the taller: nothing moves when either comes.
        let place = |share: f32, words: AnyElement| div().col_start(1).row_start(1).min_w_0().flex().justify_center().opacity(share).child(words);
        let success = Label::new(t.onboarding_try_ok).ink(Ink::Success).wrap();
        let success = if worked { success.spoken("worked") } else { success.silent() };
        let answers = div()
            .w_full()
            .grid()
            .grid_cols(1)
            .child(place(said, div().text_center().child(success).into_any_element()))
            .child(place(hint, sentence("astray", t.onboarding_try_hint, hint > 0.0, self.width(window, cx), window, cx).into_any_element()));
        page.child(self.piece(share[0], title(t.onboarding_try_title)))
            .child(self.piece(share[1], sentence("try", t.onboarding_try_body, true, self.width(window, cx), window, cx)).pt(ROW_GAP))
            .child(self.piece(share[2], self.trial.clone()).pt(APART))
            .child(self.piece(share[2], answers).pt(SECTION_GAP))
    }

    fn closing(&mut self, page: Div, share: &[f32], window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.khipu.model.read(cx).t();
        let moment = if cx.reduce_motion() { Moment::STILL } else { gesture::moment(self.reel.frame(gesture::rest, window, cx)) };
        let quit = fill(t.onboarding_quit_body, &[("quit", t.tray_quit)]);
        page.child(self.piece(share[0], title(t.onboarding_close_title)))
            .child(self.piece(share[1], paragraph("where", t.onboarding_where_body, self.width(window, cx), window, cx)).pt(ROW_GAP))
            .child(self.piece(share[1], paragraph("quit", &quit, self.width(window, cx), window, cx)).pt(ROW_GAP))
            .child(self.piece(share[2], Tray::new(moment).scale(enlarged(window))).pt(APART))
    }

    fn tip(&self, share: f32, window: &Window, cx: &App) -> Div {
        let model = self.khipu.model.read(cx);
        let t = model.t();
        let tip = match self.shown {
            0 => t.onboarding_welcome_tip.to_owned(),
            1 => t.onboarding_what_tip.to_owned(),
            TRYING => match &model.hotkey {
                Some(_) => fill(t.onboarding_try_launcher_tip, &[("keys", &model.search_shortcut.label(model.settings.lang))]),
                None => t.onboarding_try_tip.to_owned(),
            },
            _ if model.autostart_enabled => t.onboarding_autostart_note.to_owned(),
            _ => t.onboarding_autostart_off_note.to_owned(),
        };
        let most = grown(TIP, cx).min(window.viewport_size().width - page_margin(window.viewport_size().width) * 2.0);
        let wide = Face::CAPTION.balanced(&tip, most, window, cx);
        self.piece(share, div().w(wide).text_center().child(Label::caption(tip).ink(Ink::Secondary).wrap().spoken("tip")))
    }

    /// Back, how far along this is, and on.
    fn foot(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let step = self.step(cx);
        for (i, dot) in self.dots.iter_mut().enumerate() {
            dot.to(f32::from(i == step), SETTLE);
        }
        self.back.to(f32::from(step > 0), if step > 0 { ARRIVE } else { LEAVE });
        let back = self.back.frame(window, cx).clamp(0.0, 1.0);
        let p = Theme::of(cx).palette;
        let dots = self.dots.each_mut().map(|dot| {
            let share = dot.frame(window, cx);
            // The borders of a contrast theme are those of its controls, and this is on the page.
            let still = if p.contrast { p.text } else { p.line_strong };
            let ink = p.melt(still, p.accent, share.clamp(0.0, 1.0));
            div().h(px(DOT)).w(px(DOT + (LONG_DOT - DOT) * share)).rounded_full().bg(ink)
        });
        let model = self.khipu.model.read(cx);
        let t = model.t();
        let (n, total) = ((step + 1).to_string(), STEPS.to_string());
        let place = text(model, "Paso {n} de {total}", "Step {n} of {total}", "Hakbang {n} sa {total}", "चरण {n} / {total}");
        let place = fill(place, &[("n", &n), ("total", &total)]);
        let on = if step + 1 == STEPS { t.onboarding_start } else { t.onboarding_next };
        let going_back = Button::new("back", t.back).on_click(cx.listener(|welcome, _, window, cx| welcome.go(welcome.step(cx).saturating_sub(1), window, cx)));
        let going_on = Button::new("next", on).accent().focus(&self.next).on_click(cx.listener(|welcome, _, window, cx| welcome.forward(window, cx)));
        div()
            .w_full()
            .max_w(grown(COLUMN, cx))
            .h(control_height(cx))
            .flex()
            .items_center()
            .child(div().flex_1().flex().children((back > 0.0).then(|| div().opacity(back).child(going_back.disabled(step == 0)))))
            // The room is that of one long dot, whichever it is.
            .child(div().id("steps").role(Role::Image).aria_label(place).flex().items_center().gap(px(DOT)).children(dots))
            .child(div().flex_1().flex().justify_end().child(going_on))
    }
}

fn title(words: &'static str) -> impl IntoElement {
    div().id("title").role(Role::Heading).aria_label(words).text_center().child(Label::title(words).wrap().silent())
}

/// With no word left alone in its last line.
fn paragraph(id: &'static str, words: &str, most: Pixels, window: &Window, cx: &App) -> Div {
    let wide = Face::BODY.balanced(words, most, window, cx);
    div().w(wide).text_center().child(Label::new(words.to_owned()).ink(Ink::Secondary).wrap().spoken(id))
}

/// `words`, with the trigger that is tried here in them, as a trigger is written everywhere. A word at
/// a time if they are too long for one line, for it to break where it would.
fn sentence(id: &'static str, words: &str, said: bool, most: Pixels, window: &Window, cx: &App) -> impl IntoElement {
    let fits = Face::BODY.width(&fill(words, &[("trigger", PROBE_TRIGGER)]), window, cx) + WIDE < most;
    let parts: Vec<&str> = match words.split_once("{trigger}") {
        Some((before, after)) if fits => vec![before.trim(), "{trigger}", after.trim()],
        _ => words.split(' ').collect(),
    };
    let word = |word: &str| match word {
        "{trigger}" => Label::code(PROBE_TRIGGER).ink(Ink::Accent).silent(),
        _ => Label::new(word.to_owned()).ink(Ink::Secondary).silent(),
    };
    // What a space is wide in this face.
    let gap = Face::BODY.size(cx) * 0.27;
    div()
        .id(id)
        .when(said, |el| el.role(Role::Label).aria_label(fill(words, &[("trigger", PROBE_TRIGGER)])))
        .flex()
        .flex_wrap()
        .justify_center()
        .items_baseline()
        .gap_x(gap)
        .children(parts.into_iter().map(word))
}

/// How much larger the picture of the taskbar is, for a window this tall. Its height is whole.
fn enlarged(window: &Window) -> f32 {
    let room = ((f32::from(window.viewport_size().height) - 620.0) / 160.0).clamp(0.0, 1.0);
    (tray::SIZE.1 * (1.0 + room / 2.0)).round() / tray::SIZE.1
}

impl Focusable for Welcome {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let margin = page_margin(window.viewport_size().width);
        let share = self.turn(window, cx);
        let body = self.body(&share, window, cx);
        let tip = self.tip(share[PIECES - 1], window, cx);
        // A little over the middle, which is where the middle is seen to be.
        let empty = |share: f32| div().flex_grow(share).flex_basis(px(0.0));
        let step = div().min_h_full().px(WIDE).flex().flex_col().items_center().child(empty(0.44)).child(body.flex_none()).child(empty(0.56));
        div()
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .px(margin)
            .pb(margin)
            .child(Scrolling::new(("step", self.shown), &self.scroll).melting(Theme::of(cx).page()).flex_1().self_stretch().mx(-WIDE).child(step))
            .child(tip.flex_none().pt(SECTION_GAP).pb(px(22.0)))
            .child(self.foot(window, cx).flex_none())
    }
}
