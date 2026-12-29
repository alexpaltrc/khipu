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

//! The folders for what is held: a chip for each, the ones used lately first, as many as fit; then all
//! the others, the way out of a folder, and a new one. The one under the pointer grows, and the pill
//! with it.
//!
//! Whoever holds the cards hears that they were let go after the island does, and takes them back if
//! nobody has filed them: a new folder is not there until it has a name.
//!
//! **Not here:** naming it ([`super::naming`]), and the cards on their way in
//! (`crate::screens::library`). With the keyboard the same is done from the menu of a row.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyElement, App, Context, MouseButton, SharedString, Window, div, prelude::*, px};
use khipu_kit::metrics::grown;
use khipu_kit::motion::{ARRIVE, Cascade, LEAVE, Spring, span};
use khipu_kit::{Face, Icon, Label, Theme, glyph, mix};

use super::Island;
use super::mark::Sign;
use super::pill::{pill, taller};
use super::slot::{Content, Ground, Room};
use crate::app::{AppState, words};
use crate::folders::{self, Place};

const CHIP: f32 = 30.0;
const PAD: f32 = 12.0;
const ICON: f32 = 16.0;
const ICON_GAP: f32 = 6.0;
const APART: f32 = 4.0;
const END: f32 = 7.0;
/// On each side of the rule, over what is between two chips.
const RULE: f32 = 4.0;
/// How much wider the chip under the pointer is.
const SWELL: f32 = 8.0;
/// The letters of a name that are read, of a long one.
const NAME: usize = 20;
const OPENS: Duration = Duration::from_millis(120);
const STEP: Duration = Duration::from_millis(30);

/// Where what is held can be let go.
#[derive(Clone, PartialEq, Debug)]
pub enum Target {
    /// A folder, or none.
    Folder(Option<String>),
    /// To choose among all of them.
    More,
    New,
}

struct Chip {
    target: Target,
    icon: Option<&'static str>,
    words: SharedString,
    /// All that is held is in it already.
    full: bool,
    /// The folder used last.
    latest: bool,
    width: f32,
    lit: Spring,
}

pub struct Folders {
    chips: Vec<Chip>,
    /// Whether the room there is has been shared out.
    laid: bool,
    shown: Cascade,
    over: Rc<Cell<Option<usize>>>,
}

impl Folders {
    pub fn new(model: &AppState, held: &[String]) -> Self {
        let names = model.settings.all_folder_names();
        let t = model.t();
        let chip = |target, icon, words: &str| Chip {
            target,
            icon,
            words: words.to_owned().into(),
            full: false,
            latest: false,
            width: 0.0,
            lit: Spring::phase(0.0),
        };
        let mut chips = Vec::new();
        let mut loose = None;
        for (place, takes) in folders::places(&model.settings, &names, held, &model.recent_folders, "", t.no_folder) {
            match place {
                Place::Folder(name) => {
                    let latest = model.recent_folders.first() == Some(&name);
                    let read = short(&name);
                    chips.push(Chip { full: !takes, latest, ..chip(Target::Folder(Some(name)), Some(glyph::FOLDER), &read) });
                }
                Place::Loose => loose = Some(chip(Target::Folder(None), None, t.no_folder)),
                Place::New(_) => {}
            }
        }
        chips.push(chip(Target::More, None, words::text(model, "Más…", "More…", "Higit pa…", "और…")));
        chips.extend(loose);
        chips.push(chip(Target::New, Some(glyph::ADD), words::text(model, "Nueva", "New", "Bago", "नया")));
        let mut shown = Cascade::new(STEP);
        shown.show(OPENS);
        Self { chips, laid: false, shown, over: Rc::default() }
    }

    /// Keeps as many folders as there is room for, and «Más…» only if that is not all of them.
    fn lay(&mut self, most: f32, window: &Window, cx: &App) {
        for chip in &mut self.chips {
            let words = Face::BODY.measure(chip.words.clone(), gpui::Pixels::MAX, window, cx).width;
            chip.width = PAD * 2.0 + f32::from(words) + chip.icon.map_or(0.0, |_| f32::from(grown(px(ICON), cx)) + ICON_GAP);
        }
        let is_folder = |chip: &Chip| matches!(chip.target, Target::Folder(Some(_)));
        let more = |chip: &Chip| chip.target == Target::More;
        let folders = self.chips.iter().filter(|chip| is_folder(chip)).count();
        let whole: f32 = self.chips.iter().filter(|chip| !more(chip)).map(|chip| chip.width + APART).sum();
        let ends = END * 2.0 - APART + SWELL + self.rule().map_or(0.0, |_| RULE * 2.0 + 1.0);
        if whole + ends <= most {
            return self.chips.retain(|chip| !more(chip));
        }
        let fixed: f32 = self.chips.iter().filter(|chip| !is_folder(chip)).map(|chip| chip.width + APART).sum();
        let mut left = most - ends - fixed;
        let fit = self.chips[..folders].iter().take_while(|chip| {
            left -= chip.width + APART;
            left >= 0.0
        });
        let fit = fit.count();
        self.chips.drain(fit..folders);
    }

    /// The chip that has the rule before it: leaving every folder is not one more of them.
    fn rule(&self) -> Option<usize> {
        self.chips.iter().position(|chip| chip.target == Target::Folder(None))
    }
}

impl Content for Folders {
    fn sign(&self) -> Sign {
        Sign::Nothing
    }

    fn room(&mut self, most: f32, window: &mut Window, cx: &mut App) -> Room {
        if !self.laid {
            self.laid = true;
            self.lay(most, window, cx);
        }
        let mut swell = 0.0;
        for (i, chip) in self.chips.iter_mut().enumerate() {
            // The one that took them goes as it is: to be put out as well would lose its words.
            if self.shown.is_shown() {
                let on = self.over.get() == Some(i) && !chip.full;
                chip.lit.to(f32::from(on), if on { ARRIVE } else { LEAVE });
            }
            swell += SWELL * chip.lit.frame(window, cx);
        }
        let chips: f32 = self.chips.iter().map(|chip| chip.width + APART).sum();
        let rule = self.rule().map_or(0.0, |_| RULE * 2.0 + 1.0);
        Room { width: END * 2.0 - APART + chips + rule, height: pill(cx), swell, calm: true }
    }

    fn leave(&mut self, _: bool) {
        self.shown.hide();
    }

    fn lasts(&self) -> Duration {
        Duration::from_millis(100)
    }

    fn draw(&mut self, ground: &Ground, window: &mut Window, cx: &mut Context<Island>) -> AnyElement {
        let p = Theme::of(cx).palette;
        let shown = self.shown.frame(self.chips.len(), window, cx);
        let rule = self.rule();
        let chip_height = CHIP + taller(cx);
        let mut x = END;
        let mut row = div().absolute().inset_0();
        for (i, chip) in self.chips.iter().enumerate() {
            if rule == Some(i) {
                let line = p.text.opacity(if p.contrast { 1.0 } else { 0.2 });
                row = row.child(div().absolute().left(px(x - APART / 2.0 + RULE)).top(px(13.0 + taller(cx) / 2.0)).w(px(1.0)).h(px(18.0)).bg(line).opacity(shown[i]));
                x += RULE * 2.0 + 1.0;
            }
            let lit = chip.lit.value().clamp(0.0, 1.0);
            let width = chip.width + SWELL * chip.lit.value();
            let rest = if chip.latest && !chip.full && !p.contrast { p.accent_fill.opacity(p.by_depth(0.11, 0.2)) } else { p.accent_fill.opacity(0.0) };
            let fill = if p.contrast { p.melt(p.window, p.accent_fill, lit) } else { mix(rest, p.accent_fill, lit) };
            let ink = if chip.full { if p.contrast { p.disabled } else { p.text.opacity(0.45) } } else { p.melt(p.text, p.on_accent, lit) };
            // Nothing of it is cut by an end of the pill that is still on its way.
            let end = x + width + END;
            let shown = shown[i] * span(ground.width, end - 12.0, end - 1.0);
            let over = self.over.clone();
            let target = chip.target.clone();
            let el = div()
                .id(("chip", i))
                .absolute()
                .left(px(x))
                .top(px((pill(cx) - chip_height) / 2.0))
                .w(px(width))
                .h(px(chip_height))
                .rounded_full()
                .bg(fill)
                .text_color(ink)
                .flex()
                .items_center()
                .justify_center()
                .gap(px(ICON_GAP))
                .opacity(shown)
                .children(chip.icon.map(|icon| Icon::new(icon).size(px(ICON))))
                .child(Label::new(chip.words.clone()).silent())
                .on_hover(cx.listener(move |_, on: &bool, _, cx| {
                    if *on {
                        over.set(Some(i));
                    } else if over.get() == Some(i) {
                        over.set(None);
                    }
                    cx.notify();
                }))
                .when(!chip.full, |el| {
                    el.on_mouse_up(MouseButton::Left, cx.listener(move |island, _, window, cx| island.let_go_on(&target, window, cx)))
                });
            row = row.child(el);
            x += width + APART;
        }
        row.into_any_element()
    }
}

fn short(name: &str) -> String {
    match name.char_indices().nth(NAME) {
        Some((end, _)) => format!("{}…", name[..end].trim_end()),
        None => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_is_read_in_part() {
        assert_eq!(short("Clientes"), "Clientes");
        assert_eq!(short("Condiciones generales del año"), "Condiciones generale…");
        assert_eq!(short("Presupuestos del año que viene"), "Presupuestos del año…");
    }
}
