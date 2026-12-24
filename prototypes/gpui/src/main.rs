//! Khipu's window drawn with GPUI: a prototype to compare with the egui one, side by side and with
//! the same made-up expansions. It has no engine: nothing here expands, reads the keyboard outside
//! its own window, or touches a file. What is created or changed lasts until it is closed.
//!
//! For measuring, it takes `--theme light|dark|ultra|khipu`, `--count N`, `--size WxH`,
//! `--lang es|en|fil|hi`, `--compact`, `--opaque` and `--behind` (opens without taking the focus).

#![windows_subsystem = "windows"]

mod chrome;
mod demo;
mod editor;
mod field;
mod glide;
mod main_view;
mod menu;
mod motion;
mod palette;
mod row;
#[cfg(test)]
mod shots;
#[allow(dead_code)]
#[path = "../../../src/theme.rs"]
mod theme;
mod type_scale;
mod words;

use gpui::{App, AppContext, Bounds, TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowOptions, px, size};
use khipu_i18n::Lang;

use theme::ThemeMode;

pub struct Args {
    pub theme: ThemeMode,
    pub count: usize,
    pub size: (f32, f32),
    pub lang: Lang,
    pub compact: bool,
    pub opaque: bool,
    pub behind: bool,
}

impl Args {
    fn read() -> Self {
        let mut args = Self {
            theme: ThemeMode::System,
            count: 0,
            size: (1240.0, 840.0),
            lang: Lang::of_windows(),
            compact: false,
            opaque: false,
            behind: false,
        };
        let mut words = std::env::args().skip(1);
        while let Some(word) = words.next() {
            match word.as_str() {
                "--compact" => args.compact = true,
                "--opaque" => args.opaque = true,
                "--behind" => args.behind = true,
                "--theme" => {
                    args.theme = match words.next().as_deref() {
                        Some("light") => ThemeMode::Light,
                        Some("dark") => ThemeMode::Dark,
                        Some("ultra") => ThemeMode::UltraDark,
                        Some("khipu") => ThemeMode::Khipu,
                        _ => ThemeMode::System,
                    }
                }
                "--lang" => {
                    args.lang = match words.next().as_deref() {
                        Some("es") => Lang::Es,
                        Some("fil") => Lang::Fil,
                        Some("hi") => Lang::Hi,
                        _ => Lang::En,
                    }
                }
                "--count" => args.count = words.next().and_then(|n| n.parse().ok()).unwrap_or(0),
                "--size" => {
                    if let Some((w, h)) = words.next().as_deref().and_then(|s| s.split_once('x'))
                        && let (Ok(w), Ok(h)) = (w.parse(), h.parse())
                    {
                        args.size = (w, h);
                    }
                }
                _ => {}
            }
        }
        args
    }
}

fn main() {
    let args = Args::read();
    gpui_platform::application().run(move |cx: &mut App| {
        theme::refresh_animations();
        cx.set_reduce_motion(!theme::animations_enabled());
        field::bind(cx);
        main_view::bind(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(args.size.0), px(args.size.1)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(620.0), px(540.0))),
            titlebar: Some(TitlebarOptions { title: Some("Khipu Dev · GPUI".into()), ..Default::default() }),
            window_background: WindowBackgroundAppearance::MicaBackdrop,
            focus: !args.behind,
            // Windows' own slower pace for a window behind another would only make it look worse
            // beside the one it is compared with.
            inactive_frame_interval: None,
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| cx.new(|cx| main_view::MainView::new(args, window, cx))).detach();
    });
}
