//! Clock and counter window content rendering.
//!
//! This module owns the `MM:SS` overlay attached to a chrome-bearing UI
//! dialog window. The field script host opens the window through the dialog
//! host and queues [`ClockRequest`] values there; this module creates clock glyph
//! children under [`UiWindowContentRoot`], and the update system reads the
//! countdown snapshot supplied by the field adapter.
//!
//! [`ui_update_number_windows`] draws decimal counters with the same digit
//! glyphs from the [`WindowNumber`] state of a dialog slot.

mod resource;

pub(super) use resource::load_clock_from_unified_atlas;
pub use resource::ClockResource;
pub(crate) use resource::CLOCK_PALETTE_INDEX;

use crate::{
    animation::WindowPhase,
    atlas::{UiAtlasSprite, UiGlyphMaterial},
    dialog::{DialogContent, DialogHost, DialogWindow},
    resources::GuiResources,
    window::{self, UiWindow, UiWindowContentRoot, UiWindowId},
};

use bevy::prelude::*;
use lifestream_state::CountdownTimer;
use lifestream_types::WindowId;
use log::warn;

/// Clock request of a dialog slot.
///
/// The dialog host queues it; [`ui_handle_clock_requests`] applies it in the
/// render update after the fixed tick that opened the window.
#[derive(Debug, Clone)]
pub enum ClockRequest {
    /// Shows a clock overlay inside the addressed field dialog window.
    Show {
        /// Which field dialog slot receives the clock.
        window: WindowId,
        /// X position in window-local logical UI pixels with a top-left origin.
        x: u8,
        /// Y position in window-local logical UI pixels with a top-left origin.
        y: u8,
    },
    /// Removes clock overlay content from the addressed field dialog window.
    Clear {
        /// Which field dialog slot loses the clock.
        window: WindowId,
    },
}

/// Marker component for a clock glyph child entity.
#[derive(Component, Debug, Clone)]
pub struct ClockGlyph {
    /// Field dialog slot that owns this glyph.
    window: WindowId,
    /// Which display position this glyph represents.
    slot: ClockGlyphSlot,
}

/// Display position for a clock glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClockGlyphSlot {
    /// Tens digit of the minute display.
    MinuteTens,
    /// Ones digit of the minute display.
    MinuteOnes,
    /// Blinking colon between minutes and seconds.
    Colon,
    /// Tens digit of the second display.
    SecondTens,
    /// Ones digit of the second display.
    SecondOnes,
}

impl ClockResource {
    /// Returns the atlas sprite for a timer display slot.
    fn glyph_for_timer_slot(
        &self,
        timer: &CountdownTimer,
        slot: &ClockGlyphSlot,
    ) -> &UiAtlasSprite {
        let minutes = u16::from(timer.hours)
            .saturating_mul(60)
            .saturating_add(u16::from(timer.minutes))
            .min(99);
        let seconds = timer.seconds.min(59);
        let minute_tens = (minutes / 10) as u8;
        let minute_ones = (minutes % 10) as u8;
        let second_tens = seconds / 10;
        let second_ones = seconds % 10;

        match slot {
            ClockGlyphSlot::MinuteTens => self.glyph_for_digit(minute_tens),
            ClockGlyphSlot::MinuteOnes => self.glyph_for_digit(minute_ones),
            ClockGlyphSlot::Colon => {
                if seconds.is_multiple_of(2) {
                    &self.colon_even
                } else {
                    &self.colon_odd
                }
            }
            ClockGlyphSlot::SecondTens => self.glyph_for_digit(second_tens),
            ClockGlyphSlot::SecondOnes => self.glyph_for_digit(second_ones),
        }
    }

    /// Returns the display width for a clock slot in logical UI pixels.
    fn slot_width(&self, slot: &ClockGlyphSlot) -> f32 {
        match slot {
            ClockGlyphSlot::Colon => self.colon_even.width,
            ClockGlyphSlot::MinuteTens
            | ClockGlyphSlot::MinuteOnes
            | ClockGlyphSlot::SecondTens
            | ClockGlyphSlot::SecondOnes => self.digits[0].width,
        }
    }

    /// Returns the atlas sprite for a decimal digit.
    fn glyph_for_digit(&self, digit: u8) -> &UiAtlasSprite {
        &self.digits[usize::from(digit.min(9))]
    }
}

/// Target window entities and geometry for clock attachment.
#[derive(Debug, Clone)]
struct ClockTarget {
    /// Root entity that owns the generic window.
    root: Entity,
    /// Child entity where clock glyphs attach.
    content_root: Entity,
    /// Window width in logical UI pixels.
    width: u16,
    /// Window height in logical UI pixels.
    height: u16,
}

mod number;
mod render;
mod systems;

pub use number::{ui_update_number_windows, WindowNumber};

use render::{clear_clock_glyphs, clock_target, find_content_root, spawn_clock_glyphs};
pub use systems::{ui_handle_clock_requests, ui_update_clock_windows};

/// Supplies the countdown display snapshot for clock drawing.
///
/// The field adapter replaces this before clock messages and glyph updates each
/// Update. The field VM remains authoritative for timer progression.
#[derive(Resource, Default)]
pub struct ClockTimer {
    /// Countdown components supplied by the field adapter for the current Update.
    pub timer: CountdownTimer,
}
