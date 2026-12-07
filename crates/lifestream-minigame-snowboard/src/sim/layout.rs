//! Holds the snowboard HUD values that differ per language.
//!
//! [`SnowboardSim`](super::SnowboardSim) selects a [`HudLayout`] at the start of
//! the run. The HUD items and the view read it for the run. The coordinates are
//! in screen pixels (640 by 480). Each translated font moves the word labels of
//! the race time and the speed, so the values follow the label widths.

use crate::{data, tables::Glyph};

use lifestream_vfs::Language;

/// Lists the places of the speed text.
#[derive(Debug)]
pub(crate) enum SpeedLayout {
    /// Shows the label and the digits in a row that starts at `x`.
    Row {
        /// Label X.
        x: i32,
    },
    /// Shows the digits below the label.
    Rows {
        label_x: i32,
        /// X of the digit row, which starts with two spaces.
        digits_x: i32,
        /// Y distance from the label to the digit row.
        digits_dy: i32,
    },
}

/// Holds the HUD values of a language.
#[derive(Debug)]
pub(crate) struct HudLayout {
    /// X of the race time and best time values.
    pub time_value_x: i32,
    /// Places of the speed text.
    pub speed: SpeedLayout,
    /// X of the record list title.
    pub record_title_x: i32,
    /// Distance that each menu of [`data::MENUS`] moves its labels to the right, in its order.
    pub menu_shift: [i32; 6],
    /// New record banner: left, top, right and bottom.
    pub new_record_rect: [i32; 4],
    /// Bottom V of the new record banner.
    pub new_record_v: f32,
    /// Boost banner: left, top, right and bottom.
    pub boost_rect: [i32; 4],
    /// Right U and bottom V of the boost banner.
    pub boost_uv: [f32; 2],
    /// Font records that replace records of [`data::GLYPHS`], by font code.
    glyphs: &'static [(u8, Glyph)],
}

impl HudLayout {
    /// Returns the layout of `language`.
    pub(crate) fn of(language: &Language) -> &'static Self {
        match language {
            Language::En | Language::Ja => &ENGLISH,
            Language::Fr => &FRENCH,
            Language::De => &GERMAN,
            Language::Es => &SPANISH,
        }
    }

    /// Returns the font record of `code`, or `None` when the font has no such code.
    pub(crate) fn glyph(&self, code: u8) -> Option<&'static Glyph> {
        self.glyphs
            .iter()
            .find(|(replaced, _)| *replaced == code)
            .map(|(_, glyph)| glyph)
            .or_else(|| {
                code.checked_sub(data::FIRST_GLYPH)
                    .and_then(|index| data::GLYPHS.get(usize::from(index)))
            })
    }
}

/// English values. [`data::GLYPHS`] holds the English font records.
static ENGLISH: HudLayout = HudLayout {
    time_value_x: 0x58,
    speed: SpeedLayout::Row { x: 0x197 },
    record_title_x: 0xd8,
    menu_shift: [0; 6],
    new_record_rect: [90, 134, 550, 284],
    new_record_v: 1.0,
    boost_rect: [140, 124, 500, 196],
    boost_uv: [0.703_125, 0.5625],
    glyphs: &[],
};

/// French values.
static FRENCH: HudLayout = HudLayout {
    time_value_x: 0x98,
    speed: SpeedLayout::Row { x: 0x176 },
    record_title_x: 0xc8,
    menu_shift: [0; 6],
    new_record_rect: [95, 134, 555, 230],
    new_record_v: 0.782_258_1,
    boost_rect: [142, 125, 498, 193],
    boost_uv: [0.695_312_5, 0.531_25],
    glyphs: &[
        (
            0x1c,
            Glyph {
                origin: [140, 120],
                size: [80, 22],
            },
        ),
        (
            0x24,
            Glyph {
                origin: [0, 120],
                size: [106, 22],
            },
        ),
    ],
};

/// German values.
static GERMAN: HudLayout = HudLayout {
    time_value_x: 0x78,
    speed: SpeedLayout::Rows {
        label_x: 0x18e,
        digits_x: 0x1de,
        digits_dy: 0x1a,
    },
    record_title_x: 0xd8,
    menu_shift: [16, 16, 0, 0, 16, 16],
    new_record_rect: [95, 134, 555, 230],
    new_record_v: 0.782_258_1,
    boost_rect: [140, 124, 500, 194],
    boost_uv: [0.703_125, 0.546_875],
    glyphs: &[
        (
            0x1c,
            Glyph {
                origin: [140, 164],
                size: [64, 22],
            },
        ),
        (
            0x24,
            Glyph {
                origin: [0, 212],
                size: [226, 18],
            },
        ),
    ],
};

/// Spanish values.
static SPANISH: HudLayout = HudLayout {
    time_value_x: 0x7a,
    speed: SpeedLayout::Row { x: 0x154 },
    record_title_x: 0xd8,
    menu_shift: [0; 6],
    new_record_rect: [98, 134, 558, 230],
    new_record_v: 0.782_258_1,
    boost_rect: [140, 125, 500, 193],
    boost_uv: [0.703_125, 0.531_25],
    glyphs: &[
        (
            0x1c,
            Glyph {
                origin: [140, 142],
                size: [95, 22],
            },
        ),
        (
            0x1e,
            Glyph {
                origin: [0, 188],
                size: [105, 24],
            },
        ),
        (
            0x24,
            Glyph {
                origin: [0, 142],
                size: [140, 22],
            },
        ),
    ],
};
