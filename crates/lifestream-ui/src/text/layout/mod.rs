//! Bitmap text layout for streamed dialogs and static menu strings.
//!
//! Converts a resolved `Vec<Character>` into a flat list of
//! [`StreamAction`] entries ready for sequential playback by the
//! streaming system. Handles line wrapping, tabs, newlines, automatic
//! page scrolls, and color changes. Control codes that affect streaming
//! are interleaved with glyph emissions so the streamer can process
//! everything in a single pass.

use crate::resources::{FontColor, GuiResources, TextFont, UiArtSet};

use bevy::prelude::*;
use lifestream_formats::common::text::{japanese::JapaneseGlyph, ButtonCode, Character, TextColor};
use log::warn;

// ---------------------------------------------------------------------------
// Layout constants
// ---------------------------------------------------------------------------

/// Vertical distance between baselines in logical UI pixels.
const LINE_HEIGHT: f32 = 16.0;

/// Horizontal inset from the window's left edge.
const LEFT_MARGIN: f32 = 8.0;

/// Vertical inset from the window's top edge.
const TOP_MARGIN: f32 = 6.0;

/// Right-side margin subtracted from window width for word-wrap threshold.
const WRAP_MARGIN: f32 = 3.0;

/// Vertical border and baseline allowance used by the field window page check.
const PAGE_HEIGHT_MARGIN: u16 = 9;

/// Size of Japanese dialog glyphs relative to their cell size in menus, in both axes.
///
/// One font texel draws as 1/6 logical UI pixel: `64 / 6` = 10.67 for a cell, against the
/// 12 of the menus. This is measured from original screenshots of field `shpin_3`.
const DIALOG_JAPANESE_SCALE: f32 = 8.0 / 9.0;

/// Space in logical UI pixels from the end of the widest dialog line to the right
/// window edge of a window sized from its text.
///
/// This is measured on Japanese text: 14.4 for dialog 5 and 13.8 for dialog 11 of field
/// `shpin_3`. Dialog 14 measures 16.6, so the original's rule is not fully known. Windows
/// of other fonts that grow to fit their text use the same space.
const DIALOG_WINDOW_RIGHT_SPACE: f32 = 14.0;

/// Side of a button image in logical UI pixels, the line height.
const BUTTON_SIZE: f32 = 16.0;

/// Cursor advance of a button image in logical UI pixels.
const BUTTON_ADVANCE: f32 = 17.0;

// ---------------------------------------------------------------------------
// Layout types
// ---------------------------------------------------------------------------

/// Visual effect applied to a glyph during rendering.
#[derive(Clone, Debug)]
pub(super) enum GlyphEffect {
    /// No special effect.
    None,
    /// Rainbow color cycling. `char_index` offsets the cycle phase.
    Rainbow { char_index: usize },
    /// Flash: visibility toggles on a 4-frame cycle.
    Flash,
}

/// Horizontal spacing mode for printable text layout.
#[derive(Clone, Copy, Debug)]
pub enum TextKerning {
    /// Uses menu and battle text placement with pre-advance applied only to the following cursor.
    Normal,
    /// Uses dialog text placement with pre-advance applied before the glyph.
    Dialog,
    /// Uses dialog text placement with a fixed advance of
    /// [`MONOSPACE_ADVANCE`] and no pre-advance, toggled by
    /// [`Character::MonospaceToggle`].
    Monospace,
}

/// Defines the glyph advance of [`TextKerning::Monospace`] in logical UI pixels.
///
/// The high-resolution renderer advances `0x1a` = 26 pixels, which is 13 at
/// half scale.
pub(super) const MONOSPACE_ADVANCE: f32 = 13.0;

/// Image that a laid-out glyph draws.
#[derive(Debug)]
pub(crate) enum GlyphImage {
    /// Raw printable text byte in Final Fantasy 7 font-table units.
    Font(u8),
    /// Cell of a Japanese font sheet.
    Japanese(JapaneseGlyph),
    /// Image of a controller button on the active input device.
    Button(ButtonCode),
}

/// Positioned glyph ready for spawning as a Bevy entity.
#[derive(Debug)]
pub struct GlyphData {
    /// Image of the glyph.
    pub(crate) image: GlyphImage,
    /// X position relative to the window's top-left in logical UI pixels.
    pub x: f32,
    /// Y position relative to the window's top-left in logical UI pixels.
    pub y: f32,
    /// Quad width in logical UI pixels.
    pub width: f32,
    /// Quad height in logical UI pixels.
    pub height: f32,
    /// Sampled glyph source width in logical UI pixels; the atlas crop is twice as wide in texels.
    pub texture_width: f32,
    /// Text color for this glyph.
    pub color: FontColor,
    /// Visual effect active on this glyph.
    pub(super) effect: GlyphEffect,
}

/// Actions produced by the layout engine for sequential playback.
///
/// The streaming system walks this list one entry at a time. Glyph
/// entries are spawned as visible entities; control entries pause or
/// reset the stream.
#[derive(Debug)]
pub(super) enum StreamAction {
    /// Spawn a glyph at the given position.
    EmitGlyph(GlyphData),
    /// Pause until the player presses confirm.
    WaitForInput,
    /// Pause for a fixed duration in game ticks.
    WaitTimed(u16),
    /// Clear the window and continue with the next page.
    ClearWindow,
    /// Scroll existing text up and wait for confirm.
    ScrollWait,
    /// Wait for confirm and scroll existing text up by one line.
    AutoPageScroll,
}

// ---------------------------------------------------------------------------
// Layout algorithm
// ---------------------------------------------------------------------------

mod dialog;

mod engine;
mod plain;

pub(crate) use dialog::dialog_size;
pub(super) use dialog::layout_text;
pub(crate) use dialog::DialogGlyph;
use engine::layout_glyph;
pub use plain::layout_plain_text;
