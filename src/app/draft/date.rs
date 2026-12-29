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

//! How the date inside a text is written: one of the ready formats, or one built from blocks.

use crate::i18n::Lang;
use crate::yaml::date_blocks::{self, Block};
use crate::yaml::model::VarEntry;
use crate::yaml::presets::{DatePreset, build_custom_date_var, month_lang_of};

const DATE_VAR_NAME: &str = "fecha";

/// How the date a text holds as `{{fecha}}` is written. Kept while its pill is out of the text, so
/// cutting it and putting it back does not lose the format.
#[derive(Debug, Clone, PartialEq)]
pub struct DateChoice {
    /// The name inside its `{{...}}`.
    pub name: String,
    pub preset: Option<DatePreset>,
    pub custom_format: String,
    pub custom_tz: String,
    /// Which language a written-out month or weekday is spelled in, stored in the expansion itself
    /// so it reads the same on every machine it's shared with.
    pub month_lang: Lang,
}

impl Default for DateChoice {
    fn default() -> Self {
        let preset = DatePreset::IsoDateOnly;
        Self {
            name: DATE_VAR_NAME.to_string(),
            preset: Some(preset),
            custom_format: preset.format().to_string(),
            custom_tz: String::new(),
            month_lang: Lang::En,
        }
    }
}

impl DateChoice {
    pub(super) fn of(var: &VarEntry) -> Self {
        Self {
            name: var.name.clone(),
            preset: DatePreset::detect(var),
            custom_format: var.param_str("format").unwrap_or("").to_string(),
            custom_tz: var.param_str("tz").unwrap_or("").to_string(),
            month_lang: month_lang_of(var),
        }
    }

    /// Picks one of the four formats, or with `None` starts building one.
    pub fn choose(&mut self, preset: Option<DatePreset>) {
        match preset {
            Some(p) => {
                self.custom_format = p.format().to_string();
                self.custom_tz = p.tz().unwrap_or("").to_string();
            }
            // Arriving at "Personalizado" starts from nothing.
            //
            // It used to inherit whatever preset was selected a moment ago, which meant the block
            // builder only appeared if that preset happened to be one the blocks can express —
            // coming from the ISO date it showed up, coming from any of the other three it silently
            // did not. Starting empty removes that entirely, and it is the better first impression
            // anyway: an empty row that says where to drop things explains itself, a row pre-filled
            // with somebody else's format does not.
            None if self.preset.is_some() => {
                self.custom_format.clear();
                self.custom_tz.clear();
            }
            None => {}
        }
        self.preset = preset;
    }

    /// The format being built, as blocks, or `None` when the blocks cannot express it.
    ///
    /// Only formats the blocks can carry *back out* go to the builder. The blocks hold one
    /// time zone between them — UTC or the machine's own — and when they are rebuilt they
    /// write the whole `tz` field from that. So a match carrying `tz: Europe/Madrid` handed
    /// to the builder would come back with its time zone deleted the first time any block
    /// was touched: the same silent loss the written field beside the builder exists to prevent,
    /// which is where such a format goes.
    ///
    /// The comparison ignores case for the same reason the preview does: `tz: utc` is read as
    /// UTC, and the two must not disagree about what it means.
    pub fn blocks(&self) -> Option<Vec<Block>> {
        let tz = self.custom_tz.trim();
        let tz_is_utc = tz.eq_ignore_ascii_case("UTC");
        (tz.is_empty() || tz_is_utc).then(|| date_blocks::parse(&self.custom_format, tz_is_utc)).flatten()
    }

    /// Takes the blocks as they stand now.
    pub fn build_from(&mut self, blocks: &[Block]) {
        self.custom_format = date_blocks::to_format(blocks);
        self.custom_tz = date_blocks::timezone_for(blocks).unwrap_or("").to_string();
    }

    /// What the format being built writes right now.
    pub fn custom_sample(&self) -> String {
        let tz = self.custom_tz.trim();
        crate::datefmt::sample(&self.custom_format, (!tz.is_empty()).then_some(tz), self.month_lang)
    }

    /// The `date` variable the file holds.
    pub(super) fn var(&self) -> VarEntry {
        match self.preset {
            Some(p) => p.build_var(&self.name, self.month_lang),
            None => build_custom_date_var(&self.name, &self.custom_format, Some(&self.custom_tz), self.month_lang),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn building_a_format_starts_from_nothing_and_goes_only_to_blocks_that_can_carry_it() {
        let mut date = DateChoice::default();
        date.choose(None);
        assert_eq!((date.custom_format.as_str(), date.blocks()), ("", Some(Vec::new())));
        date.build_from(&[Block::HourUtc, Block::Separator(':'), Block::Minute]);
        assert_eq!((date.custom_format.as_str(), date.custom_tz.as_str()), ("%H:%M", "UTC"));
        // Chosen again, it keeps what was built.
        date.choose(None);
        assert_eq!(date.custom_format, "%H:%M");
        date.custom_tz = "Europe/Madrid".into();
        assert_eq!(date.blocks(), None);
    }
}
