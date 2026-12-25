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

//! The screens drawn by Windows' own renderer with no window on the screen: at any scale, in any
//! theme, with the keyboard and the clock moved by hand. With the `SHOTS` variable set to a folder,
//! [`Stage::shoot`] leaves each picture there to be looked at.

use std::time::Duration;

use gpui::{AnyWindowHandle, App, Context, Entity, Render, TestAppContext, Window, prelude::*, px, size};
use image::RgbaImage;
use khipu_kit::{Palette, Theme};

use super::{Khipu, keys, main_window::MainWindow};
use crate::app::{AppState, View, sample};
use crate::i18n::Lang;

pub const FRAME: Duration = Duration::from_millis(8);
const BLUE: [u8; 3] = [0x00, 0x67, 0xC0];

/// One screen on its own window, over a model of its own.
pub struct Stage<V> {
    pub cx: TestAppContext,
    pub khipu: Khipu,
    #[expect(dead_code, reason = "for the tests of the screens to come")]
    pub view: Entity<V>,
    window: AnyWindowHandle,
}

impl<V: Render> Stage<V> {
    pub fn open(
        state: AppState,
        (width, height): (f32, f32),
        scale: f32,
        build: impl FnOnce(&Khipu, &mut Window, &mut Context<V>) -> V + 'static,
    ) -> Self {
        let mut cx = TestAppContext::builder()
            .with_text_system(gpui_platform::current_text_system())
            .with_renderer_factory(gpui_platform::current_headless_renderer)
            .build();
        let khipu = cx.update(|cx| {
            keys::bind(cx);
            keys::speak(state.settings.lang, cx);
            Theme { palette: Palette::light(BLUE), ..Theme::default() }.install(cx);
            Khipu::new(state, cx)
        });
        let model = khipu.clone();
        let window = cx
            .open_headless_window(size(px(width), px(height)), |window, cx| cx.new(|cx| build(&model, window, cx)))
            .unwrap_or_else(|e| panic!("{e}"));
        let view = window.root(&mut cx).unwrap_or_else(|e| panic!("{e}"));
        if let Some(window) = cx.platform().window(window.into()) {
            window.simulate_scale_factor_change(scale);
        }
        let mut stage = Self { cx, khipu, view, window: window.into() };
        stage.with(|window, _| window.activate_window());
        stage.draw();
        stage
    }

    pub fn with<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx.update_window(self.window, |_, window, cx| f(window, cx)).unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn wear(&mut self, palette: Palette) {
        self.cx.update(|cx| Theme { palette, ..Theme::default() }.install(cx));
        self.draw();
    }

    pub fn change(&mut self, change: impl FnOnce(&mut AppState)) {
        let khipu = self.khipu.clone();
        self.cx.update(|cx| khipu.change(cx, change));
        self.draw();
    }

    pub fn draw(&mut self) {
        self.cx.run_until_parked();
        self.with(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        self.cx.run_until_parked();
    }

    /// Lets time go by, a frame at a time.
    pub fn play(&mut self, time: Duration) {
        for _ in 0..time.as_millis() / FRAME.as_millis() {
            self.cx.advance_clock(FRAME);
            self.cx.run_until_parked_with_frame();
        }
    }

    pub fn shoot(&mut self, name: &str) -> RgbaImage {
        self.draw();
        let shot = self.cx.capture_screenshot(self.window).unwrap_or_else(|e| panic!("{e}"));
        let size = shot.size();
        let mut image = RgbaImage::from_raw(size.width.into(), size.height.into(), shot.into_bytes()).unwrap_or_default();
        image.pixels_mut().for_each(|p| p.0.swap(0, 2));
        if let Some(folder) = std::env::var_os("SHOTS") {
            image.save(std::path::Path::new(&folder).join(format!("{name}.png"))).unwrap_or_else(|e| panic!("{e}"));
        }
        image
    }
}

/// A message on any screen but the list comes down at the top and pushes the page; on the list it
/// is the island's, and nothing is said twice.
#[test]
fn a_message_is_said_at_the_top_only_away_from_the_list() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut stage = Stage::open(sample("bar", &[";a"]), (900.0, 600.0), scale, MainWindow::new);
        let quiet = stage.shoot(&format!("window-{scale}"));
        stage.change(|model| model.set_info_banner("Se copió la carpeta."));
        stage.play(Duration::from_millis(600));
        assert_eq!(stage.shoot("list").as_raw(), quiet.as_raw(), "the island says it, once it is drawn");
        stage.change(|model| model.view = View::Tips);
        stage.play(Duration::from_millis(600));
        let said = stage.shoot(&format!("window-message-{scale}"));
        assert_ne!(said.as_raw(), quiet.as_raw());
        stage.play(FRAME * 2);
        assert!(!stage.cx.run_frame(), "still asking for frames at rest");
    }
}

#[test]
fn the_window_draws_in_every_theme_and_language() {
    let mut stage = Stage::open(sample("themes", &[";a"]), (900.0, 600.0), 1.0, MainWindow::new);
    for (name, palette) in [("light", Palette::light(BLUE)), ("dark", Palette::dark([0x4C, 0xC2, 0xFF])), ("ultra", Palette::ultra_dark(BLUE)), ("khipu", Palette::khipu())] {
        stage.wear(palette);
        let shot = stage.shoot(&format!("window-{name}"));
        // The icon and the name are there, on a bar of one colour.
        let bar = shot.get_pixel(450, 4);
        assert!((0..200).any(|x| shot.get_pixel(x, 16) != bar), "{name}");
    }
    for lang in [Lang::Es, Lang::En, Lang::Fil, Lang::Hi] {
        stage.change(|model| model.settings.lang = lang);
    }
}
