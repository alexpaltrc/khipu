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

//! Letters: the type scale, and the one element that writes a line of it.
//!
//! GPUI centres a line by the ascent and descent its font declares. Segoe UI declares more room
//! above its capitals than below its baseline, so words centred that way sit low beside an icon. A
//! [`Label`] puts its capitals in the middle of its line instead, from the font's own measurements:
//! no number is tuned by eye, and it holds at every size and scale.
//!
//! The difference is a margin of whole device pixels, inside the label's box. It is part of the
//! layout, so labels of different faces still share a baseline in an `items_baseline()` row, and
//! the box keeps the height of its line. No screen moves text by hand.
//!
//! Each size takes the cut of Segoe UI Variable drawn for it: Small, Text or Display.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Div, ElementId, Font, FontWeight, Global, HighlightStyle, Hsla, IntoElement, Pixels, RenderOnce, Role, SharedString, Size,
    StyledText, TextRun, Window, black, canvas, div, prelude::*, px, size,
};

use crate::chips;
use crate::letters::{Letters, Spelled};
use crate::theme::Theme;
use crate::tip::Tipped;
use crate::voice;

/// One size of the scale: a cut, its size and the height of its line.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Face {
    cut: Cut,
    size: f32,
    line: f32,
    weight: FontWeight,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cut {
    Small,
    Text,
    Display,
    Code,
}

/// Which families this Windows lacks. Windows 10 has neither the variable Segoe UI nor the new icons.
#[derive(Clone, Copy, Default)]
struct Missing {
    variable: bool,
    code: bool,
    icons: bool,
}

impl Global for Missing {}

/// Looks once at which families there are.
pub(crate) fn choose_families(cx: &mut App) {
    if cx.has_global::<Missing>() {
        return;
    }
    let names = cx.text_system().all_font_names();
    let lacks = |family: &str| !names.iter().any(|name| name == family);
    cx.set_global(Missing {
        variable: lacks("Segoe UI Variable Text"),
        code: lacks("Cascadia Mono"),
        icons: lacks("Segoe Fluent Icons"),
    });
}

pub(crate) fn icon_family(cx: &App) -> &'static str {
    if lacking(cx).icons { "Segoe MDL2 Assets" } else { "Segoe Fluent Icons" }
}

pub(crate) fn lacks_fluent_icons(cx: &App) -> bool {
    lacking(cx).icons
}

fn lacking(cx: &App) -> Missing {
    cx.try_global().copied().unwrap_or_default()
}

/// No letter is smaller, on however short a screen.
const LEAST: f32 = 12.0;

impl Face {
    pub const CAPTION: Self = Self::new(Cut::Small, 12.0, 16.0, FontWeight::NORMAL);
    pub const BODY: Self = Self::new(Cut::Text, 14.0, 20.0, FontWeight::NORMAL);
    pub const STRONG: Self = Self::new(Cut::Text, 14.0, 20.0, FontWeight::SEMIBOLD);
    pub const SUBTITLE: Self = Self::new(Cut::Display, 20.0, 28.0, FontWeight::SEMIBOLD);
    pub const TITLE: Self = Self::new(Cut::Display, 28.0, 36.0, FontWeight::SEMIBOLD);
    pub const CODE: Self = Self::new(Cut::Code, 13.0, 20.0, FontWeight::NORMAL);

    const fn new(cut: Cut, size: f32, line: f32, weight: FontWeight) -> Self {
        Self { cut, size, line, weight }
    }

    pub fn font(self, cx: &App) -> Font {
        let missing = lacking(cx);
        let family = match self.cut {
            Cut::Code if missing.code => "Consolas",
            Cut::Code => "Cascadia Mono",
            _ if missing.variable => "Segoe UI",
            Cut::Small => "Segoe UI Variable Small",
            Cut::Text => "Segoe UI Variable Text",
            Cut::Display => "Segoe UI Variable Display",
        };
        Font { weight: self.weight, ..gpui::font(family) }
    }

    pub fn size(self, cx: &App) -> Pixels {
        px((self.size * Theme::of(cx).text_scale).round().max(LEAST))
    }

    pub fn line_height(self, cx: &App) -> Pixels {
        px((self.line * Theme::of(cx).text_scale).round())
    }

    /// How tall something is that is `usual` tall around one line of this: larger letters make it grow
    /// as much as the line did.
    pub fn around(self, usual: Pixels, cx: &App) -> Pixels {
        usual + (self.line_height(cx) - px(self.line)).max(px(0.0))
    }

    /// How much higher than GPUI's own place a line has to be for its capitals to stand in its
    /// middle, in whole device pixels. For text painted by hand, such as a field's.
    pub fn lift(self, window: &Window, cx: &App) -> Pixels {
        let (font, size, line) = (self.font(cx), self.size(cx), window.pixel_snap(self.line_height(cx)));
        let text = window.text_system();
        let id = text.resolve_font(&font);
        let device = |length: Pixels| (f32::from(length) * window.scale_factor()).round();
        // Windows draws the letter at a whole number of pixels to the em, and so tall are its capitals.
        let drawn = px(device(size) / window.scale_factor());
        // A half goes down: whatever centres the line rounds its own half up, and they cancel out.
        let wanted = ((device(line) + device(text.cap_height(id, drawn))) / 2.0).round();
        window.pixel_snap(text.baseline_offset(id, size, line)) - px(wanted / window.scale_factor())
    }

    /// How much room `text` takes, in lines no wider than `most`.
    pub fn measure(self, text: impl Into<SharedString>, most: Pixels, window: &Window, cx: &App) -> Size<Pixels> {
        let text = text.into();
        let run = self.run(&text, cx);
        let lines = window.text_system().shape_text(text, self.size(cx), &[run], Some(most), None).unwrap_or_default();
        let width = lines.iter().map(|line| line.content_width()).fold(px(0.0), Pixels::max);
        let rows: usize = lines.iter().map(|line| line.row_count()).sum();
        size(room(width, window), self.line_height(cx) * rows.max(1) as f32)
    }

    /// How wide a line is, for the columns of a table.
    pub fn width(self, line: &str, window: &Window, cx: &App) -> Pixels {
        room(window.text_system().layout_line(line, self.size(cx), &[self.run(line, cx)], None).width, window)
    }

    /// The narrowest `text` can be with no more lines than it takes in `most`: a centred paragraph
    /// of this width does not leave its last word alone.
    pub fn balanced(self, text: impl Into<SharedString>, most: Pixels, window: &Window, cx: &App) -> Pixels {
        let text = text.into();
        let tall = |width: Pixels| self.measure(text.clone(), width, window, cx).height;
        let (whole, mut narrow, mut wide) = (tall(most), px(0.0), most);
        while wide - narrow > px(1.0) {
            let half = ((narrow + wide) / 2.0).ceil();
            if tall(half) > whole { narrow = half } else { wide = half }
        }
        room(wide, window)
    }

    fn run(self, text: &str, cx: &App) -> TextRun {
        TextRun { len: text.len(), font: self.font(cx), color: black(), background_color: None, underline: None, strikethrough: None }
    }

    /// Sets this face on an element, for whatever text it holds.
    pub fn on<E: Styled>(self, element: E, cx: &App) -> E {
        element.font(self.font(cx)).text_size(self.size(cx)).line_height(self.line_height(cx))
    }
}

/// How wide an element is for `words` to stay on their line in it. Its edges go to whole pixels of the
/// screen, which can take one from it.
fn room(words: Pixels, window: &Window) -> Pixels {
    (words + px(1.0 / window.scale_factor())).ceil()
}

/// The colour of words, by what they say.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ink {
    Text,
    Secondary,
    Tertiary,
    Disabled,
    Accent,
    /// On a fill in the accent.
    OnAccent,
    Danger,
    Caution,
    Success,
}

impl Ink {
    pub fn color(self, cx: &App) -> Hsla {
        let p = Theme::of(cx).palette;
        match self {
            Self::Text => p.text,
            Self::Secondary => p.secondary,
            Self::Tertiary => p.tertiary,
            Self::Disabled => p.disabled,
            Self::Accent => p.accent_text,
            Self::OnAccent => p.on_accent,
            Self::Danger => p.danger,
            Self::Caution => p.caution,
            Self::Success => p.success,
        }
    }
}

/// What a line does when it does not fit.
#[derive(Clone, Copy, PartialEq)]
enum Fit {
    /// Keeps its width.
    Whole,
    /// Ends in «…» after this many lines.
    Cut(usize),
    Wrap,
}

/// Words. In the ink of whatever holds them, unless told otherwise.
#[derive(IntoElement)]
pub struct Label {
    text: SharedString,
    face: Face,
    ink: Option<Ink>,
    fit: Fit,
    marks: Vec<Range<usize>>,
    faint: Vec<Range<usize>>,
    pills: Vec<Range<usize>>,
    letters: Option<(ElementId, Letters)>,
    spoken: Option<ElementId>,
    silent: bool,
    whole: Option<ElementId>,
}

impl Label {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), face: Face::BODY, ink: None, fit: Fit::Whole, marks: Vec::new(), faint: Vec::new(), pills: Vec::new(), letters: None, spoken: None, silent: false, whole: None }
    }

    pub fn caption(text: impl Into<SharedString>) -> Self {
        Self::new(text).face(Face::CAPTION)
    }

    pub fn strong(text: impl Into<SharedString>) -> Self {
        Self::new(text).face(Face::STRONG)
    }

    pub fn title(text: impl Into<SharedString>) -> Self {
        Self::new(text).face(Face::TITLE)
    }

    /// A trigger. Beside words, in an `items_baseline()` row.
    pub fn code(text: impl Into<SharedString>) -> Self {
        Self::new(text).face(Face::CODE)
    }

    pub fn face(mut self, face: Face) -> Self {
        self.face = face;
        self
    }

    pub fn ink(mut self, ink: Ink) -> Self {
        self.ink = Some(ink);
        self
    }

    /// One line that yields to its neighbours and ends in «…».
    pub fn truncate(mut self) -> Self {
        self.fit = Fit::Cut(1);
        self
    }

    /// As many lines as it needs.
    pub fn wrap(mut self) -> Self {
        self.fit = Fit::Wrap;
        self
    }

    /// Up to this many lines, and then «…».
    pub fn lines(mut self, most: usize) -> Self {
        self.fit = Fit::Cut(most.max(1));
        self
    }

    /// Parts to tell from the rest, such as what a search found. Byte ranges, in order.
    pub fn marked(mut self, ranges: impl IntoIterator<Item = Range<usize>>) -> Self {
        self.marks = ranges.into_iter().collect();
        self
    }

    /// Parts that only stand for what is still to come. Byte ranges, in order, none of them marked.
    pub fn faint(mut self, ranges: impl IntoIterator<Item = Range<usize>>) -> Self {
        self.faint = ranges.into_iter().collect();
        self
    }

    /// Parts to show as pills, as a [`crate::TextField`] does. Byte ranges, in order, each with the
    /// two letters at either end that hold it in the text, `[[name]]`: those are not seen, and what
    /// was marked inside a pill is not told apart. Not for a label that comes letter by letter.
    pub fn pills(mut self, ranges: impl IntoIterator<Item = Range<usize>>) -> Self {
        self.pills = ranges.into_iter().collect();
        self
    }

    /// Arrives or leaves letter by letter. `id` remembers how far each letter has got; new words
    /// under the same `id` arrive from the start.
    pub fn letters(mut self, id: impl Into<ElementId>, letters: Letters) -> Self {
        self.letters = Some((id.into(), letters));
        self
    }

    /// Lets Narrator read it by itself, on a page. In a dialog, a notice, a card that opens and under
    /// the title of an [`crate::Expander`] every label already is.
    pub fn spoken(mut self, id: impl Into<ElementId>) -> Self {
        self.spoken = Some(id.into());
        self
    }

    /// Shows all of it in a tooltip, when it does not fit.
    pub fn whole(mut self, id: impl Into<ElementId>) -> Self {
        self.whole = Some(id.into());
        self
    }

    /// It is the name of the control it is in, which Narrator already reads.
    pub fn silent(mut self) -> Self {
        self.silent = true;
        self
    }
}

impl RenderOnce for Label {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let spoken = self.spoken.or_else(|| if self.silent { None } else { voice::say(&chips::read(&self.text, &self.pills).into(), cx) });
        let lift = self.face.lift(window, cx);
        let p = Theme::of(cx).palette;
        let mark = p.mark();
        let in_pill = |mark: &&Range<usize>| self.pills.iter().any(|pill| mark.start < pill.end && pill.start < mark.end);
        let mut parts: Vec<_> = self.marks.iter().filter(|mark| !in_pill(mark)).map(|range| (range.clone(), mark)).collect();
        let faint = HighlightStyle { color: Some(p.secondary), ..Default::default() };
        parts.extend(self.faint.iter().map(|range| (range.clone(), faint)));
        parts.extend(self.pills.iter().flat_map(|pill| {
            let inside = chips::inside(pill);
            let unseen = HighlightStyle { fade_out: Some(1.0), ..Default::default() };
            let ink = HighlightStyle { color: Some(p.accent_text), ..Default::default() };
            [(pill.start..inside.start, unseen), (inside.clone(), ink), (inside.end..pill.end, unseen)]
        }));
        parts.sort_by_key(|(range, _)| range.start);
        let words = StyledText::new(self.text.clone()).with_highlights(parts);
        let behind = (!self.pills.is_empty()).then(|| {
            let (layout, text, pills) = (words.layout().clone(), self.text.clone(), self.pills.clone());
            canvas(|_, _, _| {}, move |_, _, window, cx| chips::paint(&layout, &text, &pills, lift, window, cx)).absolute().inset_0()
        });
        let whole = self.whole.map(|id| {
            // Known once it is laid out, for whenever the pointer comes.
            let cut = window.use_keyed_state((id.clone(), "cut"), cx, |_, _| Rc::new(Cell::new(false))).read(cx).clone();
            let (layout, text, known) = (words.layout().clone(), self.text.clone(), cut.clone());
            let look = canvas(|_, _, _| {}, move |_, _, _, _| cut.set(layout.text() != *text)).absolute().inset_0();
            (Tipped::new(id, chips::read(&self.text, &self.pills)).only(move || known.get()), look)
        });
        let words = match self.letters {
            Some((id, letters)) => Spelled::new(id, self.text.clone(), words, letters, (self.marks, mark)).into_any_element(),
            None => words.into_any_element(),
        };
        // A flex box: in a block, the margin would pass through to whatever holds the label.
        let line = div().min_w_0().flex_grow_1().mt(-lift).mb(lift).child(words);
        let line: Div = match self.fit {
            Fit::Whole => line.whitespace_nowrap(),
            Fit::Cut(1) => line.overflow_x_hidden().whitespace_nowrap().text_ellipsis(),
            Fit::Cut(lines) => line.line_clamp(lines).text_ellipsis(),
            Fit::Wrap => line,
        };
        let label = self
            .face
            .on(div(), cx)
            .flex()
            .map(|el| if self.fit == Fit::Whole { el.flex_none() } else { el.min_w_0() })
            .when_some(self.ink, |el, ink| el.text_color(ink.color(cx)))
            .children(behind)
            .child(line);
        // A spoken name and a tooltip can both be needed on the same line.
        let describe = |label: Div| match spoken {
            Some(id) => label.id(id).role(Role::Label).aria_label(chips::read(&self.text, &self.pills)).into_any_element(),
            None => label.into_any_element(),
        };
        match whole {
            Some((tip, look)) => tip.flex().min_w_0().child(describe(label.child(look))).into_any_element(),
            None => describe(label),
        }
    }
}
