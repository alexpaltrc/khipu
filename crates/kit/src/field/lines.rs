//! Where every letter of a field is: its text shaped, broken into rows, and the way between a place
//! in the text and a point on the page.
//!
//! A row is made of pieces side by side, letters or a pill, and a pill is one piece: that is why a row
//! is never broken inside one, and why it has the room of a chip without any sign standing in for it.
//! Rows are broken where GPUI breaks them, by the same rules, but by what the letters measure once
//! shaped.
//!
//! Everything here is from the top left of the text, before any scrolling, in whole rows. A place at
//! which a paragraph goes on in the next row is two points: `up` says it is the end of the row above.

use std::collections::VecDeque;
use std::ops::Range;

use gpui::{App, Bounds, Font, Hsla, Pixels, Point, ShapedLine, SharedString, TextAlign, TextRun, TruncateFrom, Window, point, px, size};
use icu_segmenter::LineSegmenter;
use unicode_segmentation::UnicodeSegmentation;

use super::draft::Pill;

/// Inside a chip, at each side of its words.
pub(super) const CHIP_PAD: Pixels = px(8.0);
/// Round a chip, so two of them and the rows do not touch.
pub(super) const CHIP_GAP: Pixels = px(1.0);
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
}

fn x_of(pieces: &[Piece], at: usize) -> Pixels {
    let i = pieces.partition_point(|piece| piece.range.end < at);
    pieces.get(i).or(pieces.last()).map_or(px(0.0), |piece| piece.x + piece.x_of(at))
}

pub(super) struct Lines {
    pub rows: Vec<Row>,
    pub ink: Ink,
    /// How wide the widest row is.
    pub width: Pixels,
}

impl Lines {
    pub fn shape(text: &str, pills: &[Pill], ink: Ink, wrap: Option<Pixels>, window: &Window) -> Self {
        let mut rows = Vec::new();
        let mut start = 0;
        for paragraph in text.split('\n') {
            let range = start..start + paragraph.len();
            let pieces = pieces(text, range.clone(), pills, &ink, wrap, window);
            let cuts = wrap.map(|wrap| cuts(text, range.clone(), &pieces, wrap)).unwrap_or_default();
            break_at(&cuts, range.clone(), pieces, &mut rows);
            start = range.end + 1;
        }
        let width = rows.iter().map(Row::end).fold(px(0.0), Pixels::max);
        Self { rows, ink, width }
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

/// A paragraph as one long row.
fn pieces(text: &str, range: Range<usize>, pills: &[Pill], ink: &Ink, wrap: Option<Pixels>, window: &Window) -> Vec<Piece> {
    let (mut out, mut at, mut x) = (Vec::new(), range.start, px(0.0));
    let mut push = |range: Range<usize>, line: ShapedLine, around: Pixels, pill| {
        let width = line.width() + around;
        out.push(Piece { range, x, width, line, pill });
        x += width;
    };
    let letters = |range: Range<usize>| ink.shape(text[range].to_owned().into(), ink.text, window);
    for (i, pill) in pills.iter().enumerate().filter(|(_, pill)| range.start <= pill.range.start && pill.range.end <= range.end) {
        if at < pill.range.start {
            push(at..pill.range.start, letters(at..pill.range.start), px(0.0), None);
        }
        let around = (CHIP_GAP + CHIP_PAD) * 2.0;
        push(pill.range.clone(), ink.face(pill, wrap.map(|wrap| wrap - around), window), around, Some(i));
        at = pill.range.end;
    }
    if at < range.end {
        push(at..range.end, letters(at..range.end), px(0.0), None);
    }
    out
}

/// Where a paragraph goes on in another row. The spaces at the end of one hang past the edge, and a
/// word too long for a whole row is broken between letters.
fn cuts(text: &str, range: Range<usize>, pieces: &[Piece], wrap: Pixels) -> Vec<usize> {
    if pieces.last().is_none_or(|last| last.x + last.width <= wrap) {
        return Vec::new();
    }
    // To whatever breaks lines, a pill is a word of as many letters as its marker has.
    let mut words = text[range.clone()].to_owned();
    for pill in pieces.iter().filter(|piece| piece.pill.is_some()) {
        words.replace_range(pill.range.start - range.start..pill.range.end - range.start, &"a".repeat(pill.range.len()));
    }
    let in_pill = |at: &usize| pieces.iter().any(|piece| piece.pill.is_some() && piece.range.start < *at && *at < piece.range.end);
    let after_words: Vec<usize> =
        LineSegmenter::new_for_non_complex_scripts(Default::default()).segment_str(&words).map(|i| range.start + i).filter(|at| *at > range.start).collect();
    let after_letters = |from: usize| words[from - range.start..].grapheme_indices(true).map(move |(i, letter)| from + i + letter.len()).filter(|at| !in_pill(at));
    let mut out = Vec::new();
    let mut start = range.start;
    loop {
        let left = x_of(pieces, start);
        let fits = |at: &usize| x_of(pieces, start + words[start - range.start..at - range.start].trim_end_matches(' ').len()) - left <= wrap;
        if fits(&range.end) {
            return out;
        }
        let ahead = after_words.partition_point(|at| *at <= start);
        let word = after_words[ahead..].iter().copied().take_while(fits).last();
        let cut = word.or_else(|| after_letters(start).take_while(fits).last()).or_else(|| after_letters(start).next());
        match cut.filter(|cut| *cut < range.end) {
            Some(cut) => out.push(cut),
            None => return out,
        }
        start = out.last().copied().unwrap_or(range.end);
    }
}

fn break_at(cuts: &[usize], range: Range<usize>, pieces: Vec<Piece>, rows: &mut Vec<Row>) {
    let mut left = VecDeque::from(pieces);
    let mut start = range.start;
    for (i, end) in cuts.iter().copied().chain([range.end]).enumerate() {
        let (mut row, mut x) = (Vec::new(), px(0.0));
        while left.front().is_some_and(|piece| piece.range.start < end)
            && let Some(piece) = left.pop_front()
        {
            let (piece, rest) = split(piece, end);
            if let Some(rest) = rest {
                left.push_front(rest);
            }
            let width = piece.width;
            row.push(Piece { x, ..piece });
            x += width;
        }
        rows.push(Row { range: start..end, pieces: row, wraps: i < cuts.len() });
        start = end;
    }
}

fn split(piece: Piece, at: usize) -> (Piece, Option<Piece>) {
    if piece.range.end <= at {
        return (piece, None);
    }
    let (first, rest) = piece.line.split_at(at - piece.range.start);
    let part = |range: Range<usize>, line: ShapedLine| Piece { range, x: px(0.0), width: line.width(), line, pill: None };
    (part(piece.range.start..at, first), Some(part(at..piece.range.end, rest)))
}
