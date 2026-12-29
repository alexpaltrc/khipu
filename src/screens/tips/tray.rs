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

//! The picture of the taskbar with its hidden icons open, and Khipu's on its way out of them: still in
//! Consejos, and acted out in the welcome.
//!
//! Drawn and not a photograph, so it is in this theme and this accent, at the time it is, and sharp on
//! any screen. What is where hangs from the clock, as on the real one, and all of it grows with its
//! `scale`. It is a drawing: Narrator is told nothing of it, and whoever shows it says what it shows.
//!
//! **Not here:** when each thing happens (`crate::screens::welcome`).

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, Div, Hsla, Point, RenderImage, RenderOnce, Rgba, Window, div, img, point, prelude::*, px, svg, white};
use khipu_kit::{Face, Icon, Theme, glyph};

use crate::icons::{self, Tones};
use crate::screens::picture;

/// Of the whole picture, before it is enlarged.
pub const SIZE: (f32, f32) = (264.0, 112.0);
const BAR: f32 = 34.0;
const PANEL: (f32, f32) = (96.0, 64.0);
/// The panel floats this high over the taskbar, and comes up from this much lower.
const AIR: f32 = 8.0;
const RISE: f32 = 6.0;
/// The other icons, there and on the taskbar.
const OTHER: f32 = 15.0;
const LANDING: f32 = 17.0;
const MARK: f32 = 16.0;
/// How much larger Khipu's icon is while it is held.
const LIFT: f32 = 0.18;
const CLOCK: f32 = 9.0;

const CHEVRON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M2 8l4-4 4 4" fill="none" stroke="black" stroke-width="1.3"/></svg>"#;
/// Windows' arrow, in white and its edge in black whatever the theme, with its tip at 1, 1.
const ARROW: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 17 17"><path d="M1 1v13l3.4-3.1 2.5 5.3 2.1-.9-2.4-5.1h4.2z"/></svg>"#;
const EDGE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 17 17"><path d="M1 1v13l3.4-3.1 2.5 5.3 2.1-.9-2.4-5.1h4.2z" fill="none" stroke="black"/></svg>"#;
const HAND: f32 = 17.0;

/// Where the pointer can be.
#[derive(Clone, Copy)]
pub enum Spot {
    /// Out of the way, on the taskbar.
    Aside,
    /// On the button of the hidden icons.
    Chevron,
    /// On Khipu's icon, wherever that is.
    Icon,
}

/// What there is to see in one moment. Shares, from 0 to 1.
#[derive(Clone, Copy)]
pub struct Moment {
    /// How lit the button of the hidden icons is.
    pub lit: f32,
    /// How open their panel is.
    pub panel: f32,
    /// How much there is of the outline of the place Khipu's icon is going to.
    pub outline: f32,
    /// How much there is of Khipu's icon, how far it is lifted, and how far on its way it is.
    pub icon: f32,
    pub lifted: f32,
    pub carried: f32,
    /// How much there is of the pointer, whether it is pressing, and how far it is from one spot to
    /// another.
    pub pointer: f32,
    pub pressing: bool,
    pub at: (Spot, Spot, f32),
}

impl Moment {
    /// All of it in one picture: the icon in the pointer's hand, halfway there.
    pub const STILL: Self = Self {
        lit: 1.0,
        panel: 1.0,
        outline: 1.0,
        icon: 1.0,
        lifted: 1.0,
        carried: 0.55,
        pointer: 1.0,
        pressing: true,
        at: (Spot::Icon, Spot::Icon, 0.0),
    };
}

#[derive(IntoElement)]
pub struct Tray {
    moment: Moment,
    scale: f32,
}

impl Tray {
    pub fn new(moment: Moment) -> Self {
        Self { moment, scale: 1.0 }
    }

    /// Enlarges it whole, outlines and letters included.
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }
}

/// Khipu's icon in each of the sizes in pixels it has been seen in, and its colour.
type Marks = HashMap<(u32, [u8; 3]), Arc<RenderImage>>;

fn between(from: Point<f32>, to: Point<f32>, share: f32) -> Point<f32> {
    point(from.x + (to.x - from.x) * share, from.y + (to.y - from.y) * share)
}

impl RenderOnce for Tray {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { moment, scale } = self;
        let p = Theme::of(cx).palette;
        let long = |length: f32| px(length * scale);
        // Something of this size with its middle there.
        let centred = |el: Div, at: Point<f32>, (w, h): (f32, f32)| el.absolute().left(long(at.x - w / 2.0)).top(long(at.y - h / 2.0)).w(long(w)).h(long(h));
        let box_of = |el: Div, radius: f32| el.rounded(long(radius)).bg(p.control).border_1().border_color(p.on_control(p.line_strong));
        let ink = p.on_control(p.secondary);
        let quiet = if p.contrast { p.on_control(p.disabled) } else { p.tertiary.opacity(0.55) };
        let other = |at| centred(div(), at, (OTHER, OTHER)).rounded(long(3.0)).bg(quiet);

        // Everything on the right hangs from how wide the clock is.
        let (time, date) = crate::datefmt::taskbar_clock();
        let small = Face::CAPTION.font(cx);
        let widest = [&time, &date].map(|line| (Face::CAPTION.width(line, window, cx) / Face::CAPTION.size(cx)) * CLOCK).into_iter().fold(0.0, f32::max);
        let middle = SIZE.1 - BAR / 2.0;
        let volume = point(SIZE.0 - 10.0 - widest - 14.0, middle);
        let wifi = point(volume.x - 19.0, middle);
        let landing = point(wifi.x - 29.0, middle);
        let chevron = point(landing.x - 25.0, middle);
        let panel = point(chevron.x - PANEL.0 / 2.0, SIZE.1 - BAR - AIR - PANEL.1);
        let cell = |column: f32, row: f32| point(20.0 + column * 28.0, 18.0 + row * 28.0);

        let start = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .map(|(x, y)| centred(div(), point(20.0 + x * 3.25, middle + y * 3.25), (5.5, 5.5)).rounded(long(1.0)).bg(p.on_control(p.accent)));
        let clock = div()
            .absolute()
            .right(long(10.0))
            .bottom_0()
            .h(long(BAR))
            .flex()
            .flex_col()
            .justify_center()
            .items_end()
            .font(small)
            .text_size(long(CLOCK))
            .line_height(long(12.0))
            .text_color(ink)
            .children([time, date]);
        let signs = [(wifi, glyph::WIFI), (volume, glyph::VOLUME)].map(|(at, sign)| centred(div(), at, (12.0, 12.0)).text_color(ink).child(Icon::new(sign).size(long(12.0)).fixed()));
        let bar = box_of(div().absolute().left_0().right_0().bottom_0().h(long(BAR)), 5.0);
        let button = centred(div(), chevron, (20.0, 26.0)).rounded(long(4.0)).bg(p.on_control(p.tertiary).opacity(0.16 * moment.lit));
        let arrow = centred(div(), chevron, (12.0, 12.0)).text_color(ink).child(Icon::svg(CHEVRON).size(long(12.0)).fixed());
        let place = centred(div(), landing, (LANDING, LANDING)).rounded(long(3.0)).border(long(1.5)).border_color(p.on_control(p.accent)).opacity(moment.outline);

        let below = (1.0 - moment.panel) * RISE;
        let hidden = (moment.panel > 0.0).then(|| {
            box_of(div().absolute().left(long(panel.x)).top(long(panel.y + below)).w(long(PANEL.0)).h(long(PANEL.1)), 8.0)
                .shadow(p.tip_shadow())
                .opacity(moment.panel)
                .children([(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (0.0, 1.0)].map(|(column, row)| other(cell(column, row))))
        });

        let home = panel + cell(1.0, 1.0) + point(0.0, below * (1.0 - moment.carried));
        let icon = between(home, landing, moment.carried);
        let mark = (moment.icon > 0.0).then(|| {
            // In whole pixels, and drawn anew for each size it takes.
            let device = window.scale_factor();
            let side = (MARK * (1.0 + LIFT * moment.lifted) * scale * device).round();
            let tones = if p.light { Tones::LIGHT } else { Tones::DARK };
            let ink = if p.contrast { rgb(p.on_control(p.text)) } else { tones.active };
            let marks = window.use_keyed_state("marks", cx, |_, _| Marks::new());
            let drawn = marks.update(cx, |marks, _| marks.entry((side as u32, ink)).or_insert_with(|| picture(icons::symbol(side as u32, ink))).clone());
            let half = side / device / 2.0;
            // In a contrast theme it takes along what it is seen against.
            img(drawn).absolute().left(long(icon.x) - px(half)).top(long(icon.y) - px(half)).size(px(side / device)).opacity(moment.icon).when(p.contrast, |el| el.bg(p.control))
        });

        let hand = (moment.pointer > 0.0).then(|| {
            let spot = |spot| match spot {
                Spot::Aside => point(chevron.x - 38.0, chevron.y - 7.0),
                Spot::Chevron => point(chevron.x, chevron.y - 3.0),
                Spot::Icon => icon,
            };
            let tip = between(spot(moment.at.0), spot(moment.at.1), moment.at.2) + point(2.0, 1.0);
            // It shrinks towards its tip, which stays where it is.
            let size = HAND * if moment.pressing { 0.92 } else { 1.0 };
            let part = |drawing: &'static [u8], ink: Hsla| svg().data(drawing).absolute().size_full().text_color(ink);
            div()
                .absolute()
                .left(long(tip.x - size / HAND))
                .top(long(tip.y - size / HAND))
                .size(long(size))
                .opacity(moment.pointer)
                .child(part(ARROW, white()))
                .child(part(EDGE, gpui::rgb(0x101010).into()))
        });

        div()
            .id("tray")
            .relative()
            .flex_none()
            .w(long(SIZE.0))
            .h(long(SIZE.1))
            .child(bar)
            .children(start)
            .children([20.0 + 26.0, 20.0 + 52.0].map(|x| other(point(x, middle))))
            .child(button)
            .child(arrow)
            .child(place)
            .children(signs)
            .child(clock)
            .children(hidden)
            .children(mark)
            .children(hand)
    }
}

fn rgb(color: Hsla) -> [u8; 3] {
    let Rgba { r, g, b, .. } = color.to_rgb();
    [r, g, b].map(|part| (part * 255.0).round() as u8)
}
