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

//! The theme and the language, as two icons beside the cross of Ajustes. The theme goes on to the next
//! with each press; the language opens the four, each written in itself, so that whoever cannot read
//! the one that is on still finds theirs.
//!
//! The hidden theme that has just been found (`AppState::khipu_spotlight`) is pointed out for a moment:
//! the button is ringed and has the keyboard, and its next press puts that theme on. It is offered, and
//! never put on by itself.
//!
//! **Not here:** what comes after each theme (`crate::theme`), and what wearing one changes
//! (`crate::shell`).

use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{Context, FocusHandle, Instant, Subscription, Task, Window, div, prelude::*, px};
use khipu_kit::metrics::{RADIUS, TIGHT};
use khipu_kit::motion::span;
use khipu_kit::{Button, Flyout, Item, Place, Theme, glyph};

use crate::i18n::{Lang, Strings};
use crate::screens::Khipu;
use crate::theme::ThemeMode;

pub(super) const SPOTLIGHT: Duration = Duration::from_secs(4);
/// One beat of its light, in seconds.
const BEAT: f32 = 1.2;
const LANGUAGES: gpui::Pixels = px(160.0);

pub struct Look {
    khipu: Khipu,
    theme: FocusHandle,
    /// Since when the button is lit, and what puts the light out.
    lit: Option<(Instant, Task<()>)>,
    _watching: Subscription,
}

fn theme_name(t: &Strings, mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::System => t.theme_system,
        ThemeMode::Light => t.theme_light,
        ThemeMode::Dark => t.theme_dark,
        ThemeMode::UltraDark => t.theme_ultra_dark,
        ThemeMode::Khipu => t.theme_khipu,
    }
}

fn theme_icon(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::System => glyph::THEME_SYSTEM,
        ThemeMode::Light => glyph::SUN,
        ThemeMode::Dark => glyph::MOON,
        ThemeMode::UltraDark => glyph::MOON_FILLED,
        ThemeMode::Khipu => glyph::SPARKLE,
    }
}

impl Look {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            khipu: khipu.clone(),
            theme: cx.focus_handle(),
            lit: None,
            _watching: cx.observe_in(&khipu.model, window, |look, _, window, cx| look.follow(window, cx)),
        }
    }

    pub(super) fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let found = self.khipu.model.read(cx).khipu_spotlight.is_some_and(|at| at.elapsed() < SPOTLIGHT);
        if !found {
            self.lit = None;
        } else if self.lit.is_none() {
            window.focus(&self.theme, cx);
            let out = cx.spawn(async move |look, cx| {
                cx.background_executor().timer(SPOTLIGHT).await;
                let _ = look.update(cx, |look, cx| look.khipu.change(cx, |model| model.khipu_spotlight = None));
            });
            self.lit = Some((cx.background_executor().now(), out));
        }
    }

    fn next_theme(&mut self, cx: &mut Context<Self>) {
        let offered = self.lit.is_some();
        self.khipu.change(cx, |model| {
            let settings = &model.settings;
            let next = if offered { ThemeMode::Khipu } else { settings.theme_mode.next(settings.khipu_theme_found) };
            model.khipu_spotlight = None;
            model.set_theme_mode(next);
        });
    }

    /// The light round the button: its edge, and three rings that fade outwards and beat.
    fn light(&self, window: &Window, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (since, _) = self.lit.as_ref()?;
        let gone = cx.background_executor().now().duration_since(*since).as_secs_f32();
        let left = 1.0 - gone / SPOTLIGHT.as_secs_f32();
        let still = cx.reduce_motion();
        if !still {
            window.request_animation_frame();
        }
        let glow = if still { 1.0 } else { left * (0.6 + 0.4 * (gone / BEAT * TAU).cos()) };
        let p = Theme::of(cx).palette;
        // A colour of a contrast theme is there or is not.
        let edge = if still || p.contrast { 1.0 } else { span(left, 0.0, 0.1) };
        let ring = |out: f32, share: f32| div().absolute().inset(px(-out)).rounded(RADIUS + px(out)).border_color(p.spotlight.opacity(share));
        let around = (1..=3).filter(|_| !p.contrast).map(move |step| ring(step as f32, glow * (4 - step) as f32 / 3.0 * 0.55).border_1());
        Some(div().absolute().inset_0().children(around).child(ring(0.0, edge).border(px(1.5))))
    }
}

impl Render for Look {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let light = self.light(window, cx);
        let settings = &self.khipu.model.read(cx).settings;
        let (t, mode, lang) = (settings.t(), settings.theme_mode, settings.lang);
        let theme = Button::icon("theme", theme_icon(mode), format!("{}: {}", t.appearance_section, theme_name(t, mode)))
            .turning()
            .focus(&self.theme)
            .on_click(cx.listener(|look, _, _, cx| look.next_theme(cx)));
        let khipu = self.khipu.clone();
        let language = Button::icon("language", glyph::LANGUAGE, format!("{}: {}", t.language_section, lang.native_name()));
        let language = Flyout::new(language).place(Place::below().end().width(LANGUAGES)).menu(move |menu, _, _| {
            menu.items(Lang::ALL.map(|one| {
                let khipu = khipu.clone();
                Item::new(one.native_name()).checked(one == lang).on_pick(move |_, _, cx| khipu.change(cx, |model| model.set_language(one)))
            }))
        });
        div().flex().gap(TIGHT).child(div().relative().child(theme).children(light)).child(language)
    }
}
