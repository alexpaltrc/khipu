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

//! What Khipu wears: the theme chosen in Ajustes, read against Windows' own and put on the kit, the
//! tray and the motion.
//!
//! Windows says that something changed before all of it has, so it is read again for a moment after.
//! A contrast theme wins over whatever was chosen.
//!
//! **Not here:** the colours themselves (`khipu_kit::Palette`), and hearing about the change
//! (`crate::sysevents`).

use std::time::Duration;

use gpui::{Context, Pixels, Task};
use khipu_kit::{Accent, Contrast, Palette, Theme};

use super::Shell;
use crate::display;
use crate::theme::{self, ContrastPalette, ThemeMode};

const SETTLES: Duration = Duration::from_millis(1500);
const EVERY: Duration = Duration::from_millis(150);
/// How often Windows is asked, when it could not be listened to and there is a window to dress.
const ASK: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct Appearance {
    settling: Option<Task<()>>,
    asking: Option<Task<()>>,
}

fn palette(mode: ThemeMode, light: bool, accent: Accent, contrast: Option<ContrastPalette>) -> Palette {
    if let Some(c) = contrast {
        return Palette::contrast(Contrast {
            window: c.window,
            text: c.text,
            highlight: c.highlight,
            highlight_text: c.highlight_text,
            hotlight: c.hotlight,
            gray: c.gray,
            button_face: c.button_face,
            button_text: c.button_text,
        });
    }
    match mode {
        ThemeMode::Khipu => Palette::khipu(),
        ThemeMode::UltraDark => Palette::ultra_dark(accent),
        _ if light => Palette::light(accent),
        _ => Palette::dark(accent),
    }
}

impl Shell {
    /// Reads Windows once and puts on what it says.
    pub(super) fn dress(&mut self, cx: &mut Context<Self>) {
        let mode = self.khipu.model.read(cx).settings.theme_mode;
        let light = mode.is_light();
        // Before the theme, which asks whether it may move.
        cx.set_reduce_motion(!theme::animations());
        Theme {
            palette: palette(mode, light, theme::system_accent(light), theme::contrast_palette()),
            text_scale: cx.text_scale_factor() * self.work_height(cx).map_or(1.0, display::text_scale),
            mica: theme::mica(),
        }
        .turn(cx);
        let t = self.khipu.model.read(cx).t();
        if let Some(tray) = &mut self.tray {
            // Failing leaves the icon it had.
            let _ = tray.refresh_appearance(t);
        }
    }

    /// Windows says something changed.
    pub(super) fn dress_as_it_settles(&mut self, cx: &mut Context<Self>) {
        self.dress(cx);
        self.appearance.settling = Some(cx.spawn(async move |shell, cx| {
            for _ in 0..SETTLES.as_millis() / EVERY.as_millis() {
                cx.background_executor().timer(EVERY).await;
                if shell.update(cx, |shell, cx| shell.dress(cx)).is_err() {
                    return;
                }
            }
        }));
    }

    /// Without anybody to say so, it is looked at while the window is open.
    pub(super) fn dress_by_asking(&mut self, cx: &mut Context<Self>) {
        if self.signals.theme.is_some() {
            return;
        }
        self.appearance.asking = Some(cx.spawn(async move |shell, cx| {
            loop {
                cx.background_executor().timer(ASK).await;
                let open = shell.update(cx, |shell, cx| {
                    shell.dress(cx);
                    shell.main.is_open()
                });
                if !open.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    /// How tall the screen of the window is without its taskbar.
    fn work_height(&self, cx: &mut Context<Self>) -> Option<Pixels> {
        let of_window = self.main.handle().and_then(|main| main.update(cx, |_, window, cx| window.display(cx)).ok().flatten());
        of_window.or_else(|| cx.primary_display()).map(|screen| screen.visible_bounds().size.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCENT: Accent = Accent { fill: [0, 103, 192], text: [0, 62, 146] };

    #[test]
    fn a_contrast_theme_wins_over_the_one_chosen() {
        let c = [0x20; 3];
        let contrast = ContrastPalette {
            window: c,
            text: [0xFF; 3],
            highlight: c,
            highlight_text: c,
            hotlight: c,
            gray: c,
            button_face: c,
            button_text: c,
        };
        for mode in [ThemeMode::Light, ThemeMode::Khipu, ThemeMode::UltraDark] {
            assert!(palette(mode, true, ACCENT, Some(contrast)).contrast);
        }
    }

    #[test]
    fn the_theme_chosen_wins_over_the_one_of_windows() {
        assert_eq!(palette(ThemeMode::UltraDark, true, ACCENT, None), Palette::ultra_dark(ACCENT));
        assert_eq!(palette(ThemeMode::Khipu, false, ACCENT, None), Palette::khipu());
        assert_eq!(palette(ThemeMode::System, true, ACCENT, None), Palette::light(ACCENT));
        assert_eq!(palette(ThemeMode::System, false, ACCENT, None), Palette::dark(ACCENT));
    }
}
