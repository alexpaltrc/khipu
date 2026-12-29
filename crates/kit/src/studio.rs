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

//! What is built with the kit, drawn and used without a window: by GPUI's own renderer, with the
//! letters Windows really has, and with a clock, a pointer, a keyboard and a clipboard that are the
//! test's and nobody else's. Nothing appears on the desktop and nothing of the user's is touched.
//!
//! Behind the feature `studio`, for the tests of whatever is built with the kit:
//!
//! ```ignore
//! let mut cx = studio::app();
//! for (name, palette) in studio::themes() {
//!     cx.update(|cx| studio::put_on(palette, cx));
//!     let stage = Stage::open(&mut cx, (800.0, 600.0), 1.5, |window, cx| Library::new(window, cx));
//!     stage.keys(&mut cx, "ctrl-n");
//!     stage.write(&mut cx, "hola");
//!     stage.settle(&mut cx);
//!     studio::save(&stage.shoot(&mut cx), &format!("library-{name}"));
//!     assert_eq!(stage.focused_name(&mut cx), "Nombre");
//! }
//! ```
//!
//! - The pointer, in logical pixels: [`Stage::point_at`], [`Stage::press`], [`Stage::drag`],
//!   [`Stage::let_go`], [`Stage::click`], [`Stage::wheel`].
//! - Time stands still until it is told to go on: [`Stage::play`], [`Stage::settle`].
//! - What Narrator is told: [`Stage::told`], [`Stage::heard`], [`Stage::focused_name`].
//! - Pictures: [`Stage::shoot`], and [`Stage::film`] for what moves. [`save`] leaves them in the
//!   folder that the variable `SHOTS` names, and without it does nothing.
//!
//! Letters come out in shades of grey here and Mica not at all: how sharp they are, and what shows
//! through the window, can only be judged in the app itself.

use std::path::PathBuf;
use std::time::Duration;

use gpui::accesskit::{Node, TreeUpdate};
use gpui::{
    AnyWindowHandle, App, Context, Div, Entity, FocusHandle, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point,
    Render, Role, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, Window, black, point, prelude::*, px, size, white,
};
pub use image;
use image::RgbaImage;

use crate::{Accent, Contrast, Face, Palette, Theme, keys};

/// The scales Windows offers most: 100, 125, 150 and 200 %.
pub const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];
/// How large Windows can make its letters, up to the largest.
pub const TEXT_SIZES: [f32; 4] = [1.0, 1.35, 1.75, 2.25];
/// What goes by between one frame and the next.
pub const FRAME: Duration = Duration::from_millis(8);
/// Between two frames of a film.
const STEP: Duration = Duration::from_millis(24);

/// Windows' own blue, on light and on dark.
const BLUE: (Accent, Accent) = (Accent { fill: [0x00, 0x67, 0xC0], text: [0x00, 0x3E, 0x92] }, Accent { fill: [0x4C, 0xC2, 0xFF], text: [0x99, 0xEB, 0xFF] });

/// An app with the kit in it, in its light theme.
pub fn app() -> TestAppContext {
    let cx = TestAppContext::builder()
        .with_text_system(gpui_platform::current_text_system())
        .with_renderer_factory(gpui_platform::current_headless_renderer)
        .build();
    cx.update(|cx| {
        keys::bind(cx);
        put_on(Palette::light(BLUE.0), cx);
    });
    cx
}

pub fn put_on(palette: Palette, cx: &mut App) {
    Theme { palette, ..Theme::default() }.install(cx);
}

/// Every theme there is, and two of contrast: one of Windows' own, and one whose buttons are the
/// other way round from its windows, as anyone can set them.
pub fn themes() -> [(&'static str, Palette); 6] {
    let night = Contrast {
        window: [0x20, 0x20, 0x20],
        text: [0xFF, 0xFF, 0xFF],
        highlight: [0x8E, 0xE3, 0xF0],
        highlight_text: [0x26, 0x3B, 0x50],
        hotlight: [0x75, 0xE9, 0xFC],
        gray: [0xA6, 0xA6, 0xA6],
        button_face: [0x20, 0x20, 0x20],
        button_text: [0xFF, 0xFF, 0xFF],
    };
    let split = Contrast {
        window: [0xFF, 0xFF, 0xFF],
        text: [0x00, 0x00, 0x00],
        highlight: [0x37, 0x00, 0x6E],
        highlight_text: [0xFF, 0xFF, 0xFF],
        hotlight: [0x00, 0x00, 0x9F],
        gray: [0x60, 0x60, 0x60],
        button_face: [0x00, 0x00, 0x00],
        button_text: [0xFF, 0xFF, 0xFF],
    };
    [
        ("light", Palette::light(BLUE.0)),
        ("dark", Palette::dark(BLUE.1)),
        ("ultra", Palette::ultra_dark(BLUE.1)),
        ("khipu", Palette::khipu()),
        ("contrast", Palette::contrast(night)),
        ("split", Palette::contrast(split)),
    ]
}

/// A window with a view in it, and everything a person could do to it.
///
/// A gesture is only told: what it changes is drawn by the next [`Self::draw`], [`Self::play`] or
/// [`Self::settle`]. Keys, clicks and drags draw by themselves.
pub struct Stage<V> {
    pub window: AnyWindowHandle,
    pub view: Entity<V>,
}

impl<V: Render> Stage<V> {
    /// Opens it, in front of any other, drawn once.
    pub fn open(cx: &mut TestAppContext, (w, h): (f32, f32), scale: f32, build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static) -> Self {
        let window = cx
            .open_headless_window(size(px(w), px(h)), |window, cx| cx.new(|cx| build(window, cx)))
            .unwrap_or_else(|e| panic!("{e}"));
        let view = window.root(cx).unwrap_or_else(|e| panic!("{e}"));
        let stage = Self { window: window.into(), view };
        stage.rescale(cx, scale);
        stage.with(cx, |window, _| window.activate_window());
        cx.run_until_parked();
        stage.draw(cx);
        stage
    }

    /// Takes it to a monitor of another scale.
    pub fn rescale(&self, cx: &mut TestAppContext, scale: f32) {
        if let Some(window) = cx.platform().window(self.window) {
            window.simulate_scale_factor_change(scale);
        }
    }

    /// Another window comes to the front.
    pub fn deactivate(&self, cx: &mut TestAppContext) {
        VisualTestContext::from_window(self.window, cx).deactivate_window();
        self.draw(cx);
    }

    pub fn with<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        cx.update_window(self.window, |_, window, cx| f(window, cx)).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Changes the view, and tells it so.
    pub fn change<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut V, &mut Window, &mut Context<V>) -> R) -> R {
        let out = self.with(cx, |window, cx| {
            self.view.update(cx, |view, cx| {
                cx.notify();
                f(view, window, cx)
            })
        });
        cx.run_until_parked();
        out
    }

    // ---- Time ----

    /// Draws it again whether it asks for it or not. No time goes by.
    pub fn draw(&self, cx: &mut TestAppContext) {
        self.with(cx, |window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
    }

    /// Lets time go by, a frame at a time.
    pub fn play(&self, cx: &mut TestAppContext, time: Duration) {
        let mut left = time;
        while !left.is_zero() {
            let step = left.min(FRAME);
            cx.advance_clock(step);
            cx.run_until_parked_with_frame();
            left -= step;
        }
    }

    /// Plays until nothing asks for a frame, and says how long that took. Fails after two seconds:
    /// something is being drawn at rest.
    pub fn settle(&self, cx: &mut TestAppContext) -> Duration {
        cx.run_until_parked();
        for frames in 0..250 {
            if !cx.run_frame() {
                return FRAME * frames;
            }
            cx.advance_clock(FRAME);
            cx.run_until_parked();
        }
        panic!("still asking for frames after two seconds");
    }

    // ---- The pointer ----

    pub fn send(&self, cx: &mut TestAppContext, input: PlatformInput) {
        self.with(cx, |window, cx| window.dispatch_event(input, cx));
        cx.run_until_parked();
    }

    pub fn point_at(&self, cx: &mut TestAppContext, x: f32, y: f32) {
        self.send(cx, PlatformInput::MouseMove(MouseMoveEvent { position: at(x, y), pressed_button: None, modifiers: Modifiers::default() }));
    }

    pub fn press(&self, cx: &mut TestAppContext, x: f32, y: f32) {
        self.press_with(cx, MouseButton::Left, (x, y), 1, Modifiers::default());
    }

    /// With any button and any key held, `clicks` being how many of a double or a triple click it
    /// makes.
    pub fn press_with(&self, cx: &mut TestAppContext, button: MouseButton, (x, y): (f32, f32), clicks: usize, modifiers: Modifiers) {
        self.send(cx, PlatformInput::MouseDown(MouseDownEvent { button, position: at(x, y), modifiers, click_count: clicks, first_mouse: false }));
    }

    /// Moves the pointer with the left button held.
    pub fn drag(&self, cx: &mut TestAppContext, x: f32, y: f32) {
        self.send(cx, PlatformInput::MouseMove(MouseMoveEvent { position: at(x, y), pressed_button: Some(MouseButton::Left), modifiers: Modifiers::default() }));
        self.draw(cx);
    }

    pub fn let_go(&self, cx: &mut TestAppContext, x: f32, y: f32) {
        self.let_go_of(cx, MouseButton::Left, x, y);
    }

    pub fn let_go_of(&self, cx: &mut TestAppContext, button: MouseButton, x: f32, y: f32) {
        self.send(cx, PlatformInput::MouseUp(MouseUpEvent { button, position: at(x, y), modifiers: Modifiers::default(), click_count: 1 }));
    }

    /// Goes there, clicks, and waits for whatever that starts.
    pub fn click(&self, cx: &mut TestAppContext, x: f32, y: f32) {
        self.point_at(cx, x, y);
        self.press(cx, x, y);
        self.let_go(cx, x, y);
        self.settle(cx);
    }

    pub fn wheel(&self, cx: &mut TestAppContext, x: f32, y: f32, delta: ScrollDelta) {
        self.send(cx, PlatformInput::Scroll(ScrollEvent { position: at(x, y), delta, ..Default::default() }));
    }

    // ---- The keyboard ----

    /// Presses keys one after another, `"down down ctrl-enter"`, and draws after each.
    pub fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        for key in keys.split(' ') {
            cx.simulate_keystrokes(self.window, key);
            cx.run_until_parked();
            self.draw(cx);
        }
    }

    /// Writes where the keyboard is, letter by letter and with no frame in between.
    pub fn write(&self, cx: &mut TestAppContext, text: &str) {
        cx.simulate_input(self.window, text);
        cx.run_until_parked();
        self.draw(cx);
    }

    /// Presses Tab until the keyboard is on the control of that name.
    pub fn tab_to(&self, cx: &mut TestAppContext, name: &str) {
        for _ in 0..60 {
            if self.focused_name(cx) == name {
                return;
            }
            self.keys(cx, "tab");
        }
        panic!("Tab never gets to {name}");
    }

    // ---- Narrator ----

    /// Everything Narrator is told: every control with its role, its name and its state.
    pub fn told(&self, cx: &mut TestAppContext) -> TreeUpdate {
        VisualTestContext::from_window(self.window, cx).simulate_accessibility_activation();
        self.draw(cx);
        self.with(cx, |window, _| window.last_a11y_tree_update().cloned()).unwrap_or_else(|| panic!("nothing told"))
    }

    /// What Narrator is told of the first thing of that name.
    pub fn heard(&self, cx: &mut TestAppContext, name: &str) -> Option<Node> {
        self.told(cx).nodes.into_iter().map(|(_, node)| node).find(|node| node.label() == Some(name))
    }

    /// What Narrator says the keyboard is on.
    pub fn focused(&self, cx: &mut TestAppContext) -> Option<Node> {
        let told = self.told(cx);
        told.nodes.into_iter().find(|(id, _)| *id == told.focus).map(|(_, node)| node)
    }

    pub fn focused_name(&self, cx: &mut TestAppContext) -> String {
        self.focused(cx).and_then(|node| node.label().map(str::to_owned)).unwrap_or_default()
    }

    // ---- Pictures ----

    pub fn shoot(&self, cx: &mut TestAppContext) -> RgbaImage {
        let shot = cx.capture_screenshot(self.window).unwrap_or_else(|e| panic!("{e}"));
        let size = shot.size();
        let mut image = RgbaImage::from_raw(size.width.into(), size.height.into(), shot.into_bytes()).unwrap_or_default();
        image.pixels_mut().for_each(|p| p.0.swap(0, 2));
        image
    }

    /// A part of the window, given by its corner and its size, every 24 ms from now on: so many
    /// frames, in rows of `columns`. What is still moving after them is left to arrive.
    pub fn film(&self, cx: &mut TestAppContext, [x, y, w, h]: [f32; 4], frames: u32, columns: u32) -> RgbaImage {
        const APART: u32 = 4;
        let scale = self.with(cx, |window, _| window.scale_factor());
        let [x, y, w, h] = [x, y, w, h].map(|length| (length * scale).round() as u32);
        let mut strip = RgbaImage::new((w + APART) * columns, (h + APART) * frames.div_ceil(columns));
        for i in 0..frames {
            let frame = image::imageops::crop_imm(&self.shoot(cx), x, y, w, h).to_image();
            image::imageops::replace(&mut strip, &frame, i64::from(i % columns * (w + APART)), i64::from(i / columns * (h + APART)));
            self.play(cx, STEP);
        }
        self.settle(cx);
        strip
    }
}

/// A point of the window, in logical pixels.
pub fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

/// Leaves a picture in the folder that `SHOTS` names, if it names one.
pub fn save(image: &RgbaImage, name: &str) {
    if let Some(folder) = std::env::var_os("SHOTS") {
        image.save(PathBuf::from(folder).join(format!("{name}.png"))).unwrap_or_else(|e| panic!("{e}"));
    }
}

type Draw = dyn FnMut(&mut Window, &mut App) -> Div;

/// A view that is only what a closure draws, in black on white. Tab goes round it.
pub struct Page {
    draw: Box<Draw>,
    /// Where the keyboard starts.
    focus: FocusHandle,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let drawn = (self.draw)(window, cx).size_full().bg(white()).text_color(black());
        Face::BODY
            .on(drawn, cx)
            .id("page")
            .role(Role::Window)
            .track_focus(&self.focus)
            .on_action(|_: &keys::NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &keys::PreviousControl, window, cx| window.focus_prev(cx))
    }
}

pub fn page(cx: &mut TestAppContext, size: (f32, f32), scale: f32, draw: impl FnMut(&mut Window, &mut App) -> Div + 'static) -> Stage<Page> {
    Stage::open(cx, size, scale, |window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Page { draw: Box::new(draw), focus }
    })
}

/// Where in a part of a picture there is anything darker than `below`: its left, top, right and
/// bottom, in device pixels. The part is given the same way in logical ones.
pub fn extent(image: &RgbaImage, area: [f32; 4], scale: f32, below: u8) -> [f32; 4] {
    let [x0, y0, x1, y1] = area.map(|edge| (edge * scale).round() as u32);
    let mut found = [f32::MAX, f32::MAX, 0.0_f32, 0.0_f32];
    for y in y0..y1 {
        for x in x0..x1 {
            if image.get_pixel(x, y).0[0] < below {
                let (x, y) = (x as f32, y as f32);
                found = [found[0].min(x), found[1].min(y), found[2].max(x + 1.0), found[3].max(y + 1.0)];
            }
        }
    }
    assert!(found[2] > found[0], "nothing drawn in {area:?}");
    found
}

/// Where the dark letters or lines of a part of a picture are.
pub fn ink(image: &RgbaImage, area: [f32; 4], scale: f32) -> [f32; 4] {
    extent(image, area, scale, 128)
}

pub fn middle([left, top, right, bottom]: [f32; 4]) -> (f32, f32) {
    ((left + right) / 2.0, (top + bottom) / 2.0)
}
