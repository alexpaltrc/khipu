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

//! A custom date format as blocks — *Año*, *Mes (nombre)*, *Día*, and separators — instead of as
//! strftime, a notation that explains nothing to anyone who has not already learned it.
//!
//! ## The format string stays the single source of truth
//!
//! There is deliberately no separate list-of-blocks in the app's state. The blocks are *parsed out
//! of* the format string every frame and written straight back into it when they change. Keeping a
//! parallel structure would mean keeping two things in step, and the moment they disagreed — a
//! hand-edited field, an expansion imported from a colleague — one of them would be silently wrong.
//! This way the text field and the blocks cannot drift apart, because there is only one of them.
//!
//! A format the blocks cannot express (anything with a token outside the set below) is not a
//! failure: [`parse`] says so, and whoever draws the builder shows the text field instead.
//!
//! **Not here:** drawing them, and the four ready-made formats ([`super::presets`]).

use crate::i18n::Strings;

/// One piece of a date format: either a value Windows fills in, or a literal character between two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Year,
    MonthName,
    MonthNumber,
    Day,
    /// The hour on this machine's clock.
    Hour,
    /// The same instant expressed in UTC. A time zone belongs to the whole variable, not to one
    /// field of it, so choosing this puts the entire date into UTC — see `timezone_for`.
    HourUtc,
    Minute,
    Separator(char),
}

/// The value blocks, in the order they appear in the palette — roughly largest unit to smallest,
/// which is how people say dates out loud.
#[expect(dead_code, reason = "for the editor screen")]
pub const FIELDS: [Block; 7] = [
    Block::Year,
    Block::MonthName,
    Block::MonthNumber,
    Block::Day,
    Block::Hour,
    Block::HourUtc,
    Block::Minute,
];

/// The separators. Unlike the value blocks these are meant to be used over and over, so the palette
/// never greys them out.
#[cfg_attr(not(test), expect(dead_code, reason = "for the editor screen"))]
pub const SEPARATORS: [Block; 6] = [
    Block::Separator('-'),
    Block::Separator('/'),
    // A colon is how a time is written, so building "14:30" out of blocks needs one.
    Block::Separator(':'),
    Block::Separator(','),
    Block::Separator(' '),
    Block::Separator('_'),
];

impl Block {
    /// The strftime this block stands for.
    ///
    /// Numbers are all zero-padded: `09/08/2026` rather than `9/08/2026`. Predictability matters
    /// more here than typographic polish — the presets already cover the written-out forms, and a
    /// builder whose output changes width depending on the day would be a strange thing to hand
    /// somebody who came here to avoid surprises.
    pub fn token(self) -> String {
        match self {
            Block::Year => "%Y".to_string(),
            Block::MonthName => "%B".to_string(),
            Block::MonthNumber => "%m".to_string(),
            Block::Day => "%d".to_string(),
            Block::Hour | Block::HourUtc => "%H".to_string(),
            Block::Minute => "%M".to_string(),
            Block::Separator(c) => c.to_string(),
        }
    }

    #[expect(dead_code, reason = "for the editor screen")]
    pub fn label(self, t: &'static Strings) -> String {
        match self {
            Block::Year => t.block_year.to_string(),
            Block::MonthName => t.block_month_name.to_string(),
            Block::MonthNumber => t.block_month_number.to_string(),
            Block::Day => t.block_day.to_string(),
            Block::Hour => t.block_hour.to_string(),
            Block::HourUtc => t.block_hour_utc.to_string(),
            Block::Minute => t.block_minute.to_string(),
            // A space has nothing to show, so it is named instead of drawn.
            Block::Separator(' ') => t.block_space.to_string(),
            Block::Separator(c) => c.to_string(),
        }
    }

    #[expect(dead_code, reason = "for the editor screen")]
    pub fn is_separator(self) -> bool {
        matches!(self, Block::Separator(_))
    }
}

/// Turns a sequence of blocks back into the strftime string that gets saved.
pub fn to_format(blocks: &[Block]) -> String {
    blocks.iter().map(|b| b.token()).collect()
}

/// Reads a format string as blocks, or returns `None` if it contains anything the builder cannot
/// represent — in which case the caller shows the text field alone rather than a builder that would
/// quietly discard part of the format.
#[cfg_attr(not(test), expect(dead_code, reason = "for the editor screen"))]
pub fn parse(format: &str, tz_is_utc: bool) -> Option<Vec<Block>> {
    let mut blocks = Vec::new();
    let mut chars = format.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '%' {
            let spec = chars.next()?;
            blocks.push(match spec {
                'Y' => Block::Year,
                'B' => Block::MonthName,
                'm' => Block::MonthNumber,
                'd' => Block::Day,
                // Local and UTC produce the same code; which one it was is recorded in the
                // expansion's time zone, not in the format string.
                'H' => {
                    if tz_is_utc {
                        Block::HourUtc
                    } else {
                        Block::Hour
                    }
                }
                'M' => Block::Minute,
                _ => return None,
            });
        } else if SEPARATORS.contains(&Block::Separator(c)) {
            blocks.push(Block::Separator(c));
        } else {
            return None;
        }
    }

    Some(blocks)
}

/// The time zone the assembled expansion should carry, if any.
///
/// One time zone applies to the whole date variable, so a single UTC hour makes the entire
/// expansion UTC — the year, month and day come from the UTC clock too. That is almost always what
/// somebody asking for a UTC time wants (a timestamp is only coherent if all of it agrees), but it
/// is not obvious, so the builder says so on screen whenever this returns `Some`.
pub fn timezone_for(blocks: &[Block]) -> Option<&'static str> {
    blocks
        .iter()
        .any(|b| matches!(b, Block::HourUtc))
        .then_some("UTC")
}

/// Where a chip was drawn, as much of it as [`insert_index`] asks about.
#[derive(Clone, Copy)]
pub struct Drawn {
    pub top: f32,
    pub bottom: f32,
    pub middle: f32,
}

/// How many chips come before the pointer, which is the slot a dropped block goes into.
///
/// Reading order, not x order. The row is two lines high as soon as the format is long, and an
/// x-only test counts every chip on the *second* line whose centre happens to sit left of the
/// pointer as coming before it — even while the pointer is still on the first. A block dropped
/// halfway along line one then landed one slot too far for each of them. Lines are compared first:
/// a chip that ends above the pointer is behind it whatever its x, and only the chips the pointer
/// is level with are split into left and right.
#[cfg_attr(not(test), expect(dead_code, reason = "for the editor screen"))]
pub fn insert_index(chips: &[Drawn], x: f32, y: f32) -> usize {
    chips.iter().filter(|c| c.bottom <= y || (c.top <= y && c.middle < x)).count()
}

/// The row with the block at `from` carried to the slot `insert_at`, or `None` when there is no such
/// block.
#[cfg_attr(not(test), expect(dead_code, reason = "for the editor screen"))]
pub fn reordered(blocks: &[Block], from: usize, insert_at: usize) -> Option<Vec<Block>> {
    if from >= blocks.len() {
        return None;
    }
    let mut reordered = blocks.to_vec();
    let block = reordered.remove(from);
    // Removing the block first shifts everything after it down by one, so a target past it
    // has to come back by one too — otherwise every move to the right lands one slot late.
    let to = if insert_at > from { insert_at - 1 } else { insert_at };
    reordered.insert(to.min(reordered.len()), block);
    Some(reordered)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two lines of three chips each, the shape a long format takes once the row breaks.
    /// Line one runs y 100..126, line two y 132..158; chips are 100 wide with a 20 gap.
    fn two_lines() -> Vec<Drawn> {
        let line = |top: f32| {
            (0..3).map(move |i| Drawn { top, bottom: top + 26.0, middle: 60.0 + i as f32 * 120.0 })
        };
        line(100.0).chain(line(132.0)).collect()
    }

    #[test]
    fn before_everything_inserts_at_the_front() {
        assert_eq!(insert_index(&two_lines(), 5.0, 112.0), 0);
    }

    #[test]
    fn the_end_of_the_first_line_does_not_reach_into_the_second() {
        // The x-only test this replaced counted the three chips of line two as well, since all
        // three centres sit left of x=400 — a block dropped here landed at slot 6, not 3.
        assert_eq!(insert_index(&two_lines(), 400.0, 112.0), 3);
    }

    #[test]
    fn a_pointer_on_the_second_line_counts_the_whole_first_one() {
        assert_eq!(insert_index(&two_lines(), 5.0, 145.0), 3);
        // In the gap between the first and second chip of line two, so before the second: the
        // three of line one, plus the one whose centre the pointer has passed.
        assert_eq!(insert_index(&two_lines(), 120.0, 145.0), 4);
        assert_eq!(insert_index(&two_lines(), 400.0, 145.0), 6);
    }

    #[test]
    fn the_gap_between_lines_belongs_to_the_line_above() {
        assert_eq!(insert_index(&two_lines(), 5.0, 129.0), 3);
    }

    #[test]
    fn below_the_last_line_inserts_at_the_end() {
        assert_eq!(insert_index(&two_lines(), 5.0, 200.0), 6);
    }

    #[test]
    fn a_single_line_still_splits_on_x_alone() {
        let one: Vec<Drawn> = two_lines().into_iter().take(3).collect();
        assert_eq!(insert_index(&one, 5.0, 112.0), 0);
        assert_eq!(insert_index(&one, 70.0, 112.0), 1);
        assert_eq!(insert_index(&one, 190.0, 112.0), 2);
        assert_eq!(insert_index(&one, 400.0, 112.0), 3);
    }

    #[test]
    fn an_empty_row_always_inserts_at_the_front() {
        assert_eq!(insert_index(&[], 400.0, 112.0), 0);
    }

    #[test]
    fn a_format_survives_becoming_blocks_and_back() {
        for format in ["%Y-%m-%d", "%d/%m/%Y %H:%M", "%B_%Y,", ""] {
            let blocks = parse(format, false).unwrap_or_else(|| panic!("{format} is made of blocks"));
            assert_eq!(to_format(&blocks), format);
        }
        assert!(parse("%A %d", false).is_none(), "a weekday has no block");
        assert!(parse("%Y.%m", false).is_none(), "nor has a full stop");
    }

    #[test]
    fn a_utc_hour_makes_the_whole_date_utc() {
        assert_eq!(parse("%H", true).as_deref().and_then(timezone_for), Some("UTC"));
        assert_eq!(parse("%H", false).as_deref().and_then(timezone_for), None);
    }

    #[test]
    fn a_block_lands_in_the_slot_it_was_dropped_on() {
        let row = [Block::Year, Block::MonthNumber, Block::Day];
        let moved = |from, to| reordered(&row, from, to).map(|blocks| to_format(&blocks));
        assert_eq!(moved(0, 3).as_deref(), Some("%m%d%Y"));
        assert_eq!(moved(0, 1).as_deref(), Some("%Y%m%d"), "its own slot");
        assert_eq!(moved(2, 0).as_deref(), Some("%d%Y%m"));
        assert_eq!(moved(3, 0), None);
    }
}
