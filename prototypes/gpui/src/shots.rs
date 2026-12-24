//! The window drawn without a window, by GPUI's own renderer and with the letters Windows really
//! has: every theme at every scale, and the alignment of each kind of line measured on the pixels.
//!
//! `cargo test` checks the measurements. With `SHOTS` set to a folder, it leaves the pictures there.

use gpui::{AnyWindowHandle, AppContext as _, Context, Focusable as _, Modifiers, MouseMoveEvent, Render, TestAppContext, Window, div, point, prelude::*, px, size};
use image::RgbaImage;
use khipu_i18n::Lang;

use crate::main_view::MainView;
use crate::theme::ThemeMode;
use crate::type_scale::{BODY, CAPTION, CODE, Face, STRONG, TITLE};
use crate::field::Field;
use crate::palette::Palette;
use crate::{Args, field, main_view};

const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];

fn studio() -> TestAppContext {
    let cx = TestAppContext::builder()
        .with_text_system(gpui_platform::current_text_system())
        .with_renderer_factory(gpui_platform::current_headless_renderer)
        .build();
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        field::bind(cx);
        main_view::bind(cx);
    });
    cx
}

fn shoot(cx: &mut TestAppContext, window: AnyWindowHandle) -> RgbaImage {
    for _ in 0..2 {
        cx.update_window(window, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap_or_else(|e| panic!("{e}"));
        cx.run_until_parked_with_frame();
    }
    let shot = cx.capture_screenshot(window).unwrap_or_else(|e| panic!("{e}"));
    let size = shot.size();
    let mut image = RgbaImage::from_raw(size.width.into(), size.height.into(), shot.into_bytes()).unwrap_or_default();
    image.pixels_mut().for_each(|p| p.0.swap(0, 2));
    image
}

fn at_scale(cx: &TestAppContext, window: AnyWindowHandle, scale: f32) {
    if let Some(window) = cx.platform().window(window) {
        window.simulate_scale_factor_change(scale);
    }
}

/// Two columns of lines: each face alone with an «H» in boxes of every height the window uses, and
/// a trigger's «H» beside a name's.
struct Ruler;

const HEIGHTS: [f32; 6] = [18.0, 20.0, 24.0, 32.0, 34.0, 36.0];
const FACES: [Face; 5] = [CAPTION, BODY, STRONG, CODE, TITLE];

impl Render for Ruler {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let cell = |el: gpui::Div| div().w(px(40.0)).h(px(40.0)).child(el);
        div().size_full().bg(gpui::white()).text_color(gpui::black()).flex().flex_col().children(HEIGHTS.map(|h| {
            div()
                .flex()
                .children(FACES.map(|face| cell(face.line(h, window).child("H"))))
                .child(cell(CODE.beside(STRONG, h, window).child("H")))
        }))
    }
}

/// The first and last rows with ink in a cell, in device pixels from its top.
fn ink(image: &RgbaImage, column: usize, row: usize, scale: f32) -> (f32, f32) {
    let edge = |i: usize| (i as f32 * 40.0 * scale).round() as u32;
    let rows: Vec<u32> = (edge(row)..edge(row + 1))
        .filter(|&y| (edge(column)..edge(column + 1)).any(|x| image.get_pixel(x, y).0[0] < 128))
        .collect();
    let top = edge(row) as f32;
    (rows.first().map_or(0.0, |y| *y as f32 - top), rows.last().map_or(0.0, |y| *y as f32 + 1.0 - top))
}

/// Capitals stand in the middle of their line, and a trigger on the baseline of the name beside
/// it, at every scale, to within the pixel that cannot be halved.
#[test]
fn letters_stand_where_they_should_at_every_scale() {
    let mut cx = studio();
    for scale in SCALES {
        let window = cx
            .open_headless_window(size(px(280.0), px(280.0)), |_, cx| cx.new(|_| Ruler))
            .unwrap_or_else(|e| panic!("{e}"));
        at_scale(&cx, window.into(), scale);
        let image = shoot(&mut cx, window.into());
        for (row, height) in HEIGHTS.iter().enumerate() {
            for column in 0..FACES.len() {
                let (top, bottom) = ink(&image, column, row, scale);
                assert!(bottom > top, "nothing drawn for face {column} at {height}");
                let off = (top + bottom) / 2.0 - height * scale / 2.0;
                assert!(off.abs() <= 1.0, "face {column}, box {height}, scale {scale}: {off} px from the middle");
            }
            let (name, trigger) = (ink(&image, 2, row, scale).1, ink(&image, 5, row, scale).1);
            assert_eq!(name, trigger, "box {height}, scale {scale}: two baselines");
        }
    }
}

/// Every theme at every scale draws; the pictures are for looking at.
#[test]
fn every_theme_draws_at_every_scale() {
    let folder = std::env::var_os("SHOTS").map(std::path::PathBuf::from);
    let mut cx = studio();
    let themes = [("light", ThemeMode::Light), ("dark", ThemeMode::Dark), ("ultra", ThemeMode::UltraDark), ("khipu", ThemeMode::Khipu)];
    for (name, theme) in themes {
        for scale in SCALES {
            let args = Args { theme, count: 0, size: (1000.0, 700.0), lang: Lang::Es, compact: false, opaque: true, behind: true };
            let window = cx
                .open_headless_window(size(px(1000.0), px(700.0)), |window, cx| cx.new(|cx| MainView::new(args, window, cx)))
                .unwrap_or_else(|e| panic!("{e}"));
            let window: AnyWindowHandle = window.into();
            at_scale(&cx, window, scale);
            let _ = cx.update_window(window, |_, window, cx| {
                let event = MouseMoveEvent { position: point(px(484.0), px(300.0)), pressed_button: None, modifiers: Modifiers::default() };
                window.dispatch_event(gpui::PlatformInput::MouseMove(event), cx);
            });
            let image = shoot(&mut cx, window);
            assert_eq!(image.width(), (1000.0 * scale) as u32);
            if let Some(folder) = &folder {
                image.save(folder.join(format!("{name}-{}.png", (scale * 100.0) as u32))).unwrap_or_else(|e| panic!("{e}"));
            }
        }
    }
}

/// A field of several lines, narrow enough to wrap, and what is typed in it.
fn writing(text: &str, cx: &mut TestAppContext) -> (gpui::Entity<Field>, AnyWindowHandle) {
    struct Page(gpui::Entity<Field>);
    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().p(px(10.0)).child(self.0.clone())
        }
    }
    let palette = Palette::of(ThemeMode::Light);
    let window = cx
        .open_headless_window(size(px(220.0), px(300.0)), |window, cx| {
            let field = cx.new(|cx| Field::new("", "", true, BODY, palette, window, cx));
            window.focus(&field.focus_handle(cx), cx);
            field.update(cx, |field, cx| field.set_text(text, cx));
            cx.new(|_| Page(field))
        })
        .unwrap_or_else(|e| panic!("{e}"));
    let field = window.root(cx).unwrap_or_else(|e| panic!("{e}")).read_with(cx, |page, _| page.0.clone());
    shoot(cx, window.into());
    (field, window.into())
}

fn press(keys: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(window, key);
        shoot(cx, window);
    }
}

/// Up, Down, Home and End go by the rows that are seen, though the end of one is the start of the
/// next, and never stay stuck between them.
#[test]
fn the_caret_goes_by_the_rows_that_are_seen() {
    let mut cx = studio();
    let text = "Hola, tu pedido ya salió y llega mañana por la tarde a la dirección de siempre, como quedamos el martes pasado.";
    let (field, window) = writing(text, &mut cx);
    let caret = |cx: &TestAppContext| field.read_with(cx, |f, _| f.caret_seen());
    press("ctrl-home", window, &mut cx);
    let mut rows = vec![caret(&cx)];
    for _ in 0..3 {
        press("down", window, &mut cx);
        rows.push(caret(&cx));
    }
    assert!(rows.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1.y < w[1].1.y), "{rows:?}");
    assert!(rows.iter().all(|r| r.1.x == px(0.0)), "{rows:?}");
    press("up home", window, &mut cx);
    assert_eq!(caret(&cx), rows[2]);
    press("end", window, &mut cx);
    let end = caret(&cx);
    assert_eq!((end.0, end.1.y), (rows[3].0, rows[2].1.y), "the end of a row is where the next begins");
    press("home", window, &mut cx);
    assert_eq!(caret(&cx), rows[2]);
}

/// A question is one thing to every key that moves or erases, and undo brings it back whole.
#[test]
fn a_question_is_never_cut_in_half() {
    let mut cx = studio();
    for (keys, left) in [
        ("backspace", "Hola "),
        ("ctrl-backspace", "Hola "),
        ("left delete", "Hola "),
        ("ctrl-left ctrl-delete", "Hola "),
        ("shift-left backspace", "Hola "),
        ("backspace ctrl-z", "Hola [[nombre]]"),
        ("backspace ctrl-z ctrl-y", "Hola "),
    ] {
        let (field, window) = writing("Hola [[nombre]]", &mut cx);
        press(keys, window, &mut cx);
        assert_eq!(field.read_with(&cx, |f, _| f.text().to_owned()), left, "after {keys}");
    }
}

/// What an IME composes is one step of undo, and leaves nothing behind when the field is left.
#[test]
fn composing_is_one_step() {
    use gpui::EntityInputHandler as _;
    let mut cx = studio();
    let (field, window) = writing("a", &mut cx);
    let _ = cx.update_window(window, |_, window, cx| {
        field.update(cx, |f, cx| {
            f.replace_and_mark_text_in_range(None, "に", None, window, cx);
            f.replace_and_mark_text_in_range(None, "にほん", None, window, cx);
            f.replace_text_in_range(None, "日本", window, cx);
        });
    });
    assert_eq!(field.read_with(&cx, |f, _| f.text().to_owned()), "a日本");
    press("ctrl-z", window, &mut cx);
    assert_eq!(field.read_with(&cx, |f, _| f.text().to_owned()), "a");
}

/// Tab goes through everything that can be pressed and comes back to where it began.
#[test]
fn tab_reaches_every_button() {
    let mut cx = studio();
    let args = Args { theme: ThemeMode::Light, count: 0, size: (1000.0, 700.0), lang: Lang::Es, compact: false, opaque: true, behind: true };
    let window = cx
        .open_headless_window(size(px(1000.0), px(700.0)), |window, cx| cx.new(|cx| MainView::new(args, window, cx)))
        .unwrap_or_else(|e| panic!("{e}"));
    let window: AnyWindowHandle = window.into();
    shoot(&mut cx, window);
    let mut seen = Vec::new();
    loop {
        press("tab", window, &mut cx);
        let on = cx.update_window(window, |_, window, cx| window.focused(cx)).unwrap_or_else(|e| panic!("{e}"));
        if on.is_none() || seen.contains(&on) || seen.len() > 20 {
            break;
        }
        seen.push(on);
    }
    assert_eq!(seen.len(), 7, "view, pause, more, search, folders, favourites and «+»");
}
