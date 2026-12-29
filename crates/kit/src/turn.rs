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

//! From one theme to the next: every colour goes its own way there, evenly and as long as Windows
//! takes to turn Mica.
//!
//! Words and icons do not go through grey, where they would be lost in the page: they change at
//! once, at the moment the new ones start to read better than the old.
//!
//! While it lasts [`Theme::of`] says the colours of the moment, the same ones to every window. At the
//! end nothing is left asking for frames.

use std::time::{Duration, Instant};

use gpui::{App, Global, Hsla, Rgba, Task, Window};

use crate::theme::{Palette, Theme, apart, mix};

/// What Windows takes to turn Mica from light to dark.
const TURN: Duration = Duration::from_millis(260);

/// There only while it lasts.
struct Turn {
    from: Palette,
    to: Palette,
    since: Instant,
    /// Puts the new theme on for good, even if no window is there to draw the last frame.
    _end: Task<()>,
}

impl Global for Turn {}

impl Theme {
    /// Puts it on little by little, from the colours that are seen now. At once if either is a
    /// contrast theme, if Windows asks for no animations, or if nobody is looking.
    pub fn turn(self, cx: &mut App) {
        let shown = Theme::of(cx);
        let bound = cx.try_global::<Turn>().map_or(shown.palette, |turn| turn.to);
        if bound == self.palette && cx.has_global::<Turn>() {
            // Already on its way: only what is not a colour can be new.
            return Theme { palette: shown.palette, ..self }.wear(cx);
        }
        let fades = bound != self.palette && !cx.reduce_motion() && !shown.palette.contrast && !self.palette.contrast && !cx.windows().is_empty();
        if !fades {
            return self.install(cx);
        }
        let end = cx.spawn(async move |cx| {
            cx.background_executor().timer(TURN).await;
            cx.update(|cx| Theme { palette: self.palette, ..Theme::of(cx) }.install(cx));
        });
        // The edges of the windows and Mica set off with the rest.
        self.dress_windows(cx);
        cx.set_global(Turn { from: shown.palette, to: self.palette, since: cx.background_executor().now(), _end: end });
        Theme { palette: shown.palette, ..self }.wear(cx);
        // Later, as one of them may be the one that asked.
        cx.defer(|cx| {
            for window in cx.windows() {
                // One that has just closed has nothing to turn.
                let _ = window.update(cx, |_, window, _| follow(window));
            }
        });
    }
}

/// Whatever was turning stops here.
pub(crate) fn stop(cx: &mut App) {
    if cx.has_global::<Turn>() {
        cx.remove_global::<Turn>();
    }
}

fn follow(window: &Window) {
    window.on_next_frame(|window, cx| {
        let now = cx.background_executor().now();
        let Some(turn) = cx.try_global::<Turn>() else { return };
        let share = now.duration_since(turn.since).as_secs_f32() / TURN.as_secs_f32();
        let palette = turn.from.toward(&turn.to, share.min(1.0));
        Theme { palette, ..Theme::of(cx) }.wear(cx);
        window.refresh();
        follow(window);
    });
}

/// A wash on its way to another, each given with the page it lies on: the one that makes the same
/// step from the page as both would. Mixed as colours they would shine halfway.
fn wash((a, on_a): (Hsla, Hsla), (b, on_b): (Hsla, Hsla), share: f32) -> Hsla {
    let alpha = a.a + (b.a - a.a) * share;
    if alpha <= 0.0 {
        return b;
    }
    let over = |wash: Hsla, page: Hsla| mix(page, wash.alpha(1.0), wash.a);
    let (page, seen) = (mix(on_a, on_b, share).to_rgb(), mix(over(a, on_a), over(b, on_b), share).to_rgb());
    let laid = |page: f32, seen: f32| (page + (seen - page) / alpha).clamp(0.0, 1.0);
    Rgba { r: laid(page.r, seen.r), g: laid(page.g, seen.g), b: laid(page.b, seen.b), a: alpha }.into()
}

impl Palette {
    /// This one with `share` of the way to `to` gone.
    fn toward(&self, to: &Self, share: f32) -> Self {
        let fill = |role: fn(&Self) -> Hsla| mix(role(self), role(to), share);
        let film = |role: fn(&Self) -> Hsla| wash((role(self), self.window), (role(to), to.window), share);
        let accent_fill = fill(|p| p.accent_fill);
        let (window, card, paper) = (fill(|p| p.window), fill(|p| p.card), fill(|p| p.paper));
        let reads = |p: &Self| [window, card, paper].into_iter().map(|ground| apart(p.text, ground)).fold(f32::MAX, f32::min);
        let turned = if self.light == to.light { share >= 0.5 } else { reads(to) > reads(self) };
        let ink = |role: fn(&Self) -> Hsla| {
            if self.light == to.light { mix(role(self), role(to), share) } else { role(if turned { to } else { self }) }
        };
        let on_accent = if apart(to.on_accent, accent_fill) > apart(self.on_accent, accent_fill) { to.on_accent } else { self.on_accent };
        let number = |role: fn(&Self) -> f32| role(self) + (role(to) - role(self)) * share;
        Self {
            light: if turned { to.light } else { self.light },
            contrast: false,
            solid: number(|p| p.solid),
            depth: number(|p| p.depth),
            window,
            card,
            sunken: fill(|p| p.sunken),
            paper,
            control: fill(|p| p.control),
            control_hover: fill(|p| p.control_hover),
            control_pressed: fill(|p| p.control_pressed),
            control_text: ink(|p| p.control_text),
            hairline: fill(|p| p.hairline),
            line_strong: fill(|p| p.line_strong),
            stroke: fill(|p| p.stroke),
            text: ink(|p| p.text),
            secondary: ink(|p| p.secondary),
            tertiary: ink(|p| p.tertiary),
            disabled: ink(|p| p.disabled),
            hover: film(|p| p.hover),
            selected: film(|p| p.selected),
            selected_hover: film(|p| p.selected_hover),
            danger: ink(|p| p.danger),
            caution: ink(|p| p.caution),
            success: ink(|p| p.success),
            accent: fill(|p| p.accent),
            accent_text: ink(|p| p.accent_text),
            accent_fill,
            on_accent,
            spotlight: fill(|p| p.spotlight),
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, div, px};

    use super::*;
    use crate::Label;
    use crate::studio::{self, Stage, themes};

    struct Page;

    impl Render for Page {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::of(cx);
            let p = theme.palette;
            let card = div().p(px(12.0)).bg(theme.laid(p.card)).border_1().border_color(p.hairline);
            div().size_full().p(px(12.0)).bg(theme.page()).text_color(p.text).child(card.child(Label::new("Khipu")))
        }
    }

    fn named(name: &str) -> Palette {
        themes().into_iter().find(|(is, _)| *is == name).map(|(_, p)| p).expect("a theme of the studio")
    }

    fn page(from: &str) -> (TestAppContext, Stage<Page>) {
        let mut cx = studio::app();
        cx.update(|cx| studio::put_on(named(from), cx));
        let stage = Stage::open(&mut cx, (160.0, 80.0), 1.0, |_, _| Page);
        stage.settle(&mut cx);
        (cx, stage)
    }

    fn turn_to(name: &str, cx: &mut TestAppContext) {
        let palette = named(name);
        cx.update(|cx| Theme { palette, ..Theme::of(cx) }.turn(cx));
        cx.run_until_parked();
    }

    fn worn(cx: &mut TestAppContext) -> Palette {
        cx.update(|cx| Theme::of(cx).palette)
    }

    fn lightness(cx: &mut TestAppContext) -> f32 {
        worn(cx).window.l
    }

    /// The start, the middle, the end, and nothing after it.
    #[test]
    fn it_goes_little_by_little_and_ends() {
        for (from, to) in [("light", "dark"), ("dark", "light"), ("dark", "ultra"), ("khipu", "dark")] {
            let (mut cx, stage) = page(from);
            turn_to(to, &mut cx);
            assert_eq!(worn(&mut cx), named(from), "{from} to {to}: nothing jumps at the start");
            stage.play(&mut cx, TURN / 2);
            let (middle, a, b) = (lightness(&mut cx), named(from).window.l, named(to).window.l);
            assert!((middle - (a + b) / 2.0).abs() < 0.05, "{from} to {to}: {middle} between {a} and {b}");
            stage.play(&mut cx, TURN);
            assert_eq!(worn(&mut cx), named(to));
            assert!(stage.settle(&mut cx) <= studio::FRAME * 2, "{from} to {to}: still asking for frames");
        }
    }

    /// What is drawn is what is worn, frame by frame: the page never goes back nor jumps.
    #[test]
    fn the_page_is_drawn_on_its_way() {
        let (mut cx, stage) = page("light");
        let corner = |cx: &mut TestAppContext| i32::from(stage.shoot(cx).get_pixel(2, 2).0[0]);
        let mut last = corner(&mut cx);
        turn_to("dark", &mut cx);
        for _ in 0..TURN.as_millis() / studio::FRAME.as_millis() + 4 {
            stage.play(&mut cx, studio::FRAME);
            let now = corner(&mut cx);
            assert!((0..=12).contains(&(last - now)), "from {last} to {now}");
            last = now;
        }
        assert_eq!(last, 0x20);
    }

    /// Reading Windows again says the same thing, and does not start it over.
    #[test]
    fn being_told_again_does_not_start_it_over() {
        let (mut cx, stage) = page("light");
        turn_to("dark", &mut cx);
        stage.play(&mut cx, TURN / 2);
        let before = worn(&mut cx);
        turn_to("dark", &mut cx);
        assert_eq!(worn(&mut cx), before);
        stage.play(&mut cx, TURN / 2 + studio::FRAME * 2);
        assert_eq!(worn(&mut cx), named("dark"));
    }

    /// If it changes its mind halfway it goes on from the colour that is seen.
    #[test]
    fn it_turns_back_from_where_it_was() {
        let (mut cx, stage) = page("light");
        turn_to("dark", &mut cx);
        stage.play(&mut cx, TURN / 2);
        let before = worn(&mut cx);
        turn_to("light", &mut cx);
        assert_eq!(worn(&mut cx), before);
        stage.play(&mut cx, studio::FRAME * 2);
        let after = lightness(&mut cx);
        assert!(after >= before.window.l && after - before.window.l < 0.1);
        stage.play(&mut cx, TURN);
        assert_eq!(worn(&mut cx), named("light"));
        stage.settle(&mut cx);
    }

    /// With no window, with contrast and without animations there is nothing in between.
    #[test]
    fn it_is_at_once_when_it_has_to_be() {
        let mut cx = studio::app();
        turn_to("dark", &mut cx);
        assert_eq!(worn(&mut cx), named("dark"));
        for (from, to) in [("light", "contrast"), ("split", "dark")] {
            let (mut cx, _stage) = page(from);
            turn_to(to, &mut cx);
            assert_eq!(worn(&mut cx), named(to));
        }
        let (mut cx, stage) = page("light");
        turn_to("dark", &mut cx);
        stage.play(&mut cx, TURN / 3);
        turn_to("contrast", &mut cx);
        assert_eq!(worn(&mut cx), named("contrast"), "contrast does not wait for what was turning");
        cx.update(|cx| cx.set_reduce_motion(true));
        turn_to("contrast", &mut cx);
        turn_to("light", &mut cx);
        assert_eq!(worn(&mut cx), named("light"));
        stage.settle(&mut cx);
    }

    /// The text never gets lost in what is behind it, and neither does what is on the accent.
    #[test]
    fn words_can_be_read_all_the_way() {
        let plain = themes().into_iter().filter(|(_, p)| !p.contrast).collect::<Vec<_>>();
        for (from, a) in &plain {
            for (to, b) in &plain {
                // No grey is further than 4.2:1 from both inks, and the surfaces are not all the same one. Those
                // of the hidden theme are the furthest apart, for a frame or two.
                let least = if [*from, *to].contains(&"khipu") { 2.8 } else { 3.4 };
                for step in 0..=52 {
                    let p = a.toward(b, step as f32 / 52.0);
                    for (ink, ground) in [(p.text, p.window), (p.text, p.card), (p.text, p.paper), (p.on_accent, p.accent_fill)] {
                        let ratio = apart(ink, ground);
                        assert!(ratio >= least, "{from} to {to} at {step}: {ratio}");
                    }
                }
            }
        }
    }

    /// Nothing laid over a page is lighter on the way than the page and itself at both ends.
    #[test]
    fn a_wash_does_not_shine_halfway() {
        for (from, to) in [("light", "dark"), ("dark", "light"), ("dark", "khipu"), ("ultra", "khipu")] {
            let (a, b) = (named(from), named(to));
            let step = |p: &Palette| {
                let over = mix(p.window, p.hover.alpha(1.0), p.hover.a).to_rgb();
                let page = p.window.to_rgb();
                over.g - page.g
            };
            let most = step(&a).abs().max(step(&b).abs());
            for share in [0.25, 0.5, 0.75] {
                let now = step(&a.toward(&b, share)).abs();
                assert!(now <= most + 0.004, "{from} to {to} at {share}: {now} over {most}");
            }
        }
    }
}
