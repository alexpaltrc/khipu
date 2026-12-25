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

//! Where every letter of a field is: its text shaped, broken into rows, and the way between a place
//! in the text and a point on the page.
//!
//! A row is made of pieces side by side, letters or a pill, and a pill is one piece: that is why a row
//! is never broken inside one, and why it has the room of a chip without any sign standing in for it.
//! Rows are broken where GPUI breaks them, by the same rules, but by what the letters measure once
//! shaped. A paragraph that is the same as before keeps its rows, so a key costs what its own does.
//!
//! Everything here is from the top left of the text, before any scrolling, in whole rows. A place at
//! which a paragraph goes on in the next row is two points: `up` says it is the end of the row above.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{App, Bounds, Font, Hsla, Pixels, Point, ShapedLine, SharedString, TextAlign, TextRun, TruncateFrom, Window, point, px, size};
use icu_segmenter::LineSegmenter;
use unicode_segmentation::UnicodeSegmentation;

use super::draft::Pill;

/// Inside a chip, at each side of its words.
pub(super) const CHIP_PAD: Pixels = px(8.0);
/// Round a chip, so two of them and the rows do not touch.
pub(crate) const CHIP_GAP: Pixels = px(1.0);
/// What a selected line break looks like.
const BREAK: Pixels = px(5.0);

/// What the letters are drawn with.
#[derive(Clone, PartialEq)]
pub(super) struct Ink {
    pub font: Font,
    pub size: Pixels,
    /// The height of a row, in whole device pixels.
    pub row: Pixels,
    /// See [`crate::Face::lift`].
    pub lift: Pixels,
    pub text: Hsla,
    pub pill: Hsla,
}

impl Ink {
    pub fn shape(&self, text: SharedString, color: Hsla, window: &Window) -> ShapedLine {
        let run = TextRun { len: text.len(), font: self.font.clone(), color, background_color: None, underline: None, strikethrough: None };
        window.text_system().shape_line(text, self.size, &[run], None)
    }

    /// The words on a pill, as many as fit in `most`.
    fn face(&self, pill: &Pill, most: Option<Pixels>, window: &Window) -> ShapedLine {
        let line = self.shape(pill.face.clone(), self.pill, window);
        let Some(most) = most.filter(|most| line.width() > *most) else { return line };
        let mut wrapper = window.text_system().line_wrapper(self.font.clone(), self.size);
        let (cut, _) = wrapper.truncate_line(pill.face.clone(), most, "…", &[], TruncateFrom::End);
        self.shape(cut, self.pill, window)
    }
}

#[derive(Clone)]
pub(super) struct Piece {
    range: Range<usize>,
    x: Pixels,
    width: Pixels,
    pub line: ShapedLine,
    /// Which pill it is.
    pub pill: Option<usize>,
}

impl Piece {
    /// How far into the piece a place in the text is.
    fn x_of(&self, at: usize) -> Pixels {
        match self.pill {
            Some(_) if at > self.range.start => self.width,
            Some(_) => px(0.0),
            None => self.line.x_for_index(at.saturating_sub(self.range.start)),
        }
    }
}

pub(super) struct Row {
    pub range: Range<usize>,
    pub pieces: Vec<Piece>,
    /// The paragraph goes on in the next row.
    wraps: bool,
}

impl Row {
    fn x_of(&self, at: usize) -> Pixels {
        x_of(&self.pieces, at)
    }

    fn end(&self) -> Pixels {
        self.pieces.last().map_or(px(0.0), |piece| piece.x + piece.width)
    }

    /// The same row, of a paragraph that starts at `by` and comes after so many pills.
    fn moved(&self, by: usize, pills: usize) -> Self {
        let moved = |range: &Range<usize>| range.start + by..range.end + by;
        let piece = |piece: &Piece| Piece { range: moved(&piece.range), pill: piece.pill.map(|pill| pill + pills), ..piece.clone() };
        Self { range: moved(&self.range), pieces: self.pieces.iter().map(piece).collect(), wraps: self.wraps }
    }
}

fn x_of(pieces: &[Piece], at: usize) -> Pixels {
    let i = pieces.partition_point(|piece| piece.range.end < at);
    pieces.get(i).or(pieces.last()).map_or(px(0.0), |piece| piece.x + piece.x_of(at))
}

/// What is laid out by itself: the text between two line breaks and the pills in it, counted from
/// its own start.
#[derive(PartialEq, Eq, Hash)]
pub(super) struct Paragraph {
    text: String,
    pills: Vec<Pill>,
}

pub(super) struct Lines {
    pub rows: Vec<Row>,
    /// The rows of each paragraph, counted from its start too.
    pub paragraphs: HashMap<Paragraph, Rc<[Row]>>,
    pub ink: Ink,
    /// How wide the widest row is.
    pub width: Pixels,
}

impl Lines {
    /// `before` is another text of the same field, laid out for the same room and ink.
    pub fn shape(text: &str, pills: &[Pill], ink: Ink, wrap: Option<Pixels>, before: Option<&Self>, window: &Window) -> Self {
        let (mut rows, mut paragraphs) = (Vec::new(), HashMap::new());
        let (mut start, mut before_it) = (0, 0);
        for text in text.split('\n') {
            let end = start + text.len();
            let own = pills[before_it..].iter().take_while(|pill| pill.range.end <= end);
            let own = own.map(|pill| Pill { range: pill.range.start - start..pill.range.end - start, face: pill.face.clone() }).collect();
            let paragraph = Paragraph { text: text.to_owned(), pills: own };
            let known = paragraphs.get(&paragraph).or_else(|| before?.paragraphs.get(&paragraph)).cloned();
            let own: Rc<[Row]> = known.unwrap_or_else(|| paragraph.rows(&ink, wrap, window).into());
            rows.extend(own.iter().map(|row| row.moved(start, before_it)));
            (start, before_it) = (end + 1, before_it + paragraph.pills.len());
            paragraphs.insert(paragraph, own);
        }
        let width = rows.iter().map(Row::end).fold(px(0.0), Pixels::max);
        Self { rows, paragraphs, ink, width }
    }

    pub fn height(&self) -> Pixels {
        self.ink.row * self.rows.len()
    }

    pub fn row_of(&self, at: usize, up: bool) -> usize {
        let row = self.rows.partition_point(|row| row.range.start <= at).saturating_sub(1);
        let before = row.checked_sub(1).filter(|before| up && self.rows[row].range.start == at && self.rows[*before].wraps);
        before.unwrap_or(row)
    }

    /// The top left of the caret.
    pub fn point_of(&self, at: usize, up: bool) -> Point<Pixels> {
        let row = self.row_of(at, up);
        point(self.rows[row].x_of(at), self.ink.row * row)
    }

    /// The place in a row nearest to `x`.
    pub fn nearest_in(&self, row: usize, x: Pixels) -> (usize, bool) {
        let line = &self.rows[row];
        let i = line.pieces.partition_point(|piece| piece.x + piece.width < x);
        let at = match line.pieces.get(i) {
            Some(piece) if piece.pill.is_some() => {
                if x - piece.x < piece.width / 2.0 { piece.range.start } else { piece.range.end }
            }
            Some(piece) => piece.range.start + piece.line.closest_index_for_x(x - piece.x),
            None => line.range.end,
        };
        (at, line.wraps && at == line.range.end)
    }

    pub fn nearest(&self, p: Point<Pixels>) -> (usize, bool) {
        let row = (p.y / self.ink.row).max(0.0) as usize;
        self.nearest_in(row.min(self.rows.len() - 1), p.x)
    }

    /// Every pill and the chip it is drawn as.
    pub fn chips(&self) -> impl Iterator<Item = (usize, Bounds<Pixels>)> {
        self.rows.iter().enumerate().flat_map(move |(row, line)| line.pieces.iter().filter_map(move |piece| Some((piece.pill?, self.chip(row, piece)))))
    }

    pub fn chip(&self, row: usize, piece: &Piece) -> Bounds<Pixels> {
        let room = Bounds::new(point(piece.x, self.ink.row * row), size(piece.width, self.ink.row));
        room.dilate(-CHIP_GAP)
    }

    /// The words on a pill, as they fit, and its chip.
    pub fn words_on(&self, pill: usize) -> Option<(SharedString, Bounds<Pixels>)> {
        let mut pieces = self.rows.iter().enumerate().flat_map(|(row, line)| line.pieces.iter().map(move |piece| (row, piece)));
        pieces.find(|(_, piece)| piece.pill == Some(pill)).map(|(row, piece)| (piece.line.text.clone(), self.chip(row, piece)))
    }

    /// The chip under a point.
    pub fn chip_at(&self, p: Point<Pixels>) -> Option<usize> {
        self.chips().find(|(_, chip)| chip.contains(&p)).map(|(pill, _)| pill)
    }

    /// What a stretch of text covers, a box for each row.
    pub fn boxes(&self, range: &Range<usize>) -> Vec<Bounds<Pixels>> {
        let covered = self.rows.iter().enumerate().filter(|(_, row)| range.start <= row.range.end && range.end >= row.range.start);
        covered
            .filter_map(|(i, row)| {
                let left = row.x_of(range.start.max(row.range.start));
                let right = row.x_of(range.end.min(row.range.end));
                let breaks = !row.wraps && range.end > row.range.end;
                let right = if breaks { right + BREAK } else { right };
                (right > left).then(|| Bounds::new(point(left, self.ink.row * i), size(right - left, self.ink.row)))
            })
            .collect()
    }

    /// Draws the letters of a piece of a row, `origin` being the top left of the text.
    pub fn paint(&self, line: &ShapedLine, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
        // Nothing to be done about letters that will not paint; the rest still do.
        let _ = line.paint(at - point(px(0.0), self.ink.lift), self.ink.row, TextAlign::Left, None, window, cx);
    }

    /// Where the letters of a piece begin.
    pub fn origin(&self, row: usize, piece: &Piece) -> Point<Pixels> {
        let inset = if piece.pill.is_some() { CHIP_GAP + CHIP_PAD } else { px(0.0) };
        point(piece.x + inset, self.ink.row * row)
    }
}

impl Paragraph {
    fn rows(&self, ink: &Ink, wrap: Option<Pixels>, window: &Window) -> Vec<Row> {
        let pieces = self.pieces(ink, wrap, window);
        let cuts = wrap.map(|wrap| self.cuts(&pieces, wrap)).unwrap_or_default();
        self.broken_at(cuts, pieces)
    }

    /// All of it as one long row.
    fn pieces(&self, ink: &Ink, wrap: Option<Pixels>, window: &Window) -> Vec<Piece> {
        let (mut out, mut at, mut x) = (Vec::new(), 0, px(0.0));
        let mut push = |range: Range<usize>, line: ShapedLine, around: Pixels, pill| {
            let width = line.width() + around;
            out.push(Piece { range, x, width, line, pill });
            x += width;
        };
        let letters = |range: Range<usize>| ink.shape(self.text[range].to_owned().into(), ink.text, window);
        for (i, pill) in self.pills.iter().enumerate() {
            if at < pill.range.start {
                push(at..pill.range.start, letters(at..pill.range.start), px(0.0), None);
            }
            let around = (CHIP_GAP + CHIP_PAD) * 2.0;
            push(pill.range.clone(), ink.face(pill, wrap.map(|wrap| wrap - around), window), around, Some(i));
            at = pill.range.end;
        }
        if at < self.text.len() {
            push(at..self.text.len(), letters(at..self.text.len()), px(0.0), None);
        }
        out
    }

    /// Where it goes on in another row. The spaces at the end of one hang past the edge, and a word
    /// too long for a whole row is broken between letters.
    fn cuts(&self, pieces: &[Piece], wrap: Pixels) -> Vec<usize> {
        if pieces.last().is_none_or(|last| last.x + last.width <= wrap) {
            return Vec::new();
        }
        // To whatever breaks lines, a pill is a word of as many letters as its marker has.
        let mut words = self.text.clone();
        for Pill { range, .. } in &self.pills {
            words.replace_range(range.clone(), &"a".repeat(range.len()));
        }
        let in_pill = |at: &usize| self.pills.iter().any(|pill| pill.range.start < *at && *at < pill.range.end);
        let after_words: Vec<usize> = LineSegmenter::new_for_non_complex_scripts(Default::default()).segment_str(&words).filter(|at| *at > 0).collect();
        let after_letters = |from: usize| words[from..].grapheme_indices(true).map(move |(i, letter)| from + i + letter.len()).filter(|at| !in_pill(at));
        let (mut out, mut start) = (Vec::new(), 0);
        loop {
            let left = x_of(pieces, start);
            let fits = |at: &usize| x_of(pieces, start + words[start..*at].trim_end_matches(' ').len()) - left <= wrap;
            if fits(&words.len()) {
                return out;
            }
            let ahead = after_words.partition_point(|at| *at <= start);
            let word = after_words[ahead..].iter().copied().take_while(fits).last();
            let cut = word.or_else(|| after_letters(start).take_while(fits).last()).or_else(|| after_letters(start).next());
            let Some(cut) = cut.filter(|cut| *cut < words.len()) else { return out };
            out.push(cut);
            start = cut;
        }
    }

    fn broken_at(&self, cuts: Vec<usize>, pieces: Vec<Piece>) -> Vec<Row> {
        let (last, mut start) = (cuts.len(), 0);
        let ends = cuts.into_iter().chain([self.text.len()]).enumerate();
        let mut rows: Vec<Row> = ends.map(|(i, end)| Row { range: std::mem::replace(&mut start, end)..end, pieces: Vec::new(), wraps: i < last }).collect();
        let mut row = 0;
        for piece in pieces {
            let mut letters = piece.line.cursor();
            let mut from = piece.range.start;
            while from < piece.range.end {
                while rows[row].range.end <= from {
                    row += 1;
                }
                let (x, to) = (rows[row].end(), piece.range.end.min(rows[row].range.end));
                rows[row].pieces.push(if to - from == piece.range.len() {
                    Piece { x, ..piece.clone() }
                } else {
                    let line = letters.take_until(to - piece.range.start);
                    Piece { range: from..to, x, width: line.width(), line, pill: None }
                });
                from = to;
            }
        }
        rows
    }
}
