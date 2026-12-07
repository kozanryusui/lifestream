//! Text streaming system for dialog windows.
//!
//! Reveals dialog text glyphs one at a time with a typewriter effect.
//! Glyphs are spawned just-in-time as the streaming cursor advances,
//! rather than being pre-spawned and hidden. Automatic page scrolls move
//! existing glyphs through a clipped text viewport before streaming
//! continues on the freed line.
//!
//! Text is buffered in [`PendingText`] until the window's open animation
//! completes, then laid out by [`ui_spawn_pending_text`]. The layout
//! result is stored in [`TextStream`] and consumed by [`ui_stream_text`].

use crate::text::{
    effects::{FlashGlyph, RainbowGlyph, DIALOG_RAINBOW_RATE},
    layout::{layout_text, DialogGlyph, GlyphData, GlyphEffect, StreamAction},
    visual::glyph_visual,
};

use crate::animation::WindowPhase;
use crate::atlas::UiAtlasUv;
use crate::dialog::{AskState, DialogContent, PendingClose, TextRules};
use crate::draw::window_cursor_position;
use crate::resources::{GuiResources, TextFont, UiArtSet};
use crate::window::{UiWindowLayer, UiWindowSurface};
use crate::{LifestreamUi, UiPointLowRes};
use lifestream_app::player_input::{FixedPlayerInput, InputButton};
use lifestream_media::audio::{PlaySound, SoundEffect};

use bevy::camera::visibility::RenderLayers;
use bevy::ecs::message::MessageWriter;
use bevy::prelude::*;
use lifestream_formats::common::text::Character;
use log::debug;

// ---------------------------------------------------------------------------
// Components and resources
// ---------------------------------------------------------------------------

/// Buffers dialog text until the window's open animation completes.
///
/// Inserted by the message handler when `ShowMessage` or `ShowAsk`
/// arrives. Consumed by [`ui_spawn_pending_text`] once the window
/// transitions to [`WindowPhase::Open`].
#[derive(Component, Debug)]
pub struct PendingText {
    /// Resolved dialog characters to lay out and render.
    pub characters: Vec<Character>,
    /// Font that interprets the glyph bytes of [`Self::characters`].
    pub font: TextFont,
    /// Window-local top-left corner of the window's clock in logical UI pixels, if it has one.
    pub clock: Option<(u8, u8)>,
}

/// Tracks the streaming state for one dialog window.
///
/// Holds the pre-computed action list and walks it sequentially,
/// spawning glyphs and executing control actions in order.
#[derive(Component)]
pub struct TextStream {
    /// Sequential action list from [`layout_text`].
    actions: Vec<StreamAction>,
    /// Index of the next action to process.
    cursor: usize,
    /// Fractional credit accumulator for sub-frame advancement.
    accumulator: f32,
    /// Current streaming phase.
    phase: TextStreamPhase,
    /// Committed upward text scroll in logical pixels.
    text_scroll: f32,
}

/// Per-window scroll speed that accelerates while confirm is held
/// (up to 128) and decelerates otherwise (minimum 1).
///
/// Stored as a separate component on the window entity so it
/// persists across consecutive messages in the same window.
#[derive(Component, Debug)]
pub struct ScrollSpeed(
    /// Unitless confirm-held multiplier maintained by dialog streaming in `1..=128`.
    pub f32,
);

/// Phase of the text streaming state machine.
#[derive(Debug, Clone)]
enum TextStreamPhase {
    /// Actively spawning glyphs.
    Streaming,
    /// Waiting for the player to press confirm.
    WaitingForInput,
    /// Waiting for a script text pause; `remaining` counts 30 Hz frames.
    ///
    /// Streaming resumes on the frame after the count reaches zero.
    WaitingTimed { remaining: u16 },
    /// Waiting for confirm before clearing all glyphs and resuming.
    WaitingForClear,
    /// Waiting for confirm before explicit scroll-out.
    WaitingForScrollOut,
    /// Scrolling visible text out before clearing it.
    ScrollingOut {
        /// Total scroll distance in logical pixels from the scroll start.
        target: f32,
        /// Accumulated scroll distance in logical pixels.
        distance: f32,
    },
    /// Waiting for confirm before automatic newline page scroll.
    WaitingForPageScroll,
    /// Animating automatic newline page scroll.
    PageScrolling {
        /// Seconds elapsed since the page scroll started.
        elapsed: f32,
    },
    /// Choice dialog: cursor is visible and the player navigates choices.
    WaitingForAsk,
    /// All actions processed; window stays until closed.
    Done,
}

/// Global text rendering speed derived from the game's speed setting.
///
/// - `chars_per_tick`: base credits gained per game tick (30 Hz).
/// - `cost_per_char`: credit cost to reveal one glyph.
///
/// Lower speed values produce more characters per tick (faster text).
/// Higher values increase the per-character cost (slower text).
/// The default speed `0x80` yields 2 chars/tick at cost 1.
#[derive(Resource, Debug)]
pub struct TextSpeed {
    /// Base credits gained per game tick without scroll acceleration.
    pub(crate) chars_per_tick: f32,
    /// Credit cost to reveal one glyph.
    pub(crate) cost_per_char: f32,
}

impl Default for TextSpeed {
    fn default() -> Self {
        Self {
            chars_per_tick: 2.0,
            cost_per_char: 1.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------

mod clip;
mod glyph;
mod prepare;
mod scroll;
mod update;

use clip::{
    clipped_glyph_mesh, clipped_glyph_mesh_and_position, glyph_intersects_clip_top,
    glyph_local_position,
};
use glyph::{
    despawn_scrolled_out_glyphs, despawn_visible_glyphs, spawn_glyph, update_glyph_clipping,
};
pub use prepare::ui_spawn_pending_text;
use scroll::{begin_scroll_out, clear_visible_text, step_scroll_out};
pub use update::ui_stream_text;
use update::{AskCursorHand, DialogGlyphLayout, LINE_HEIGHT, TEXT_CLIP_TOP, TEXT_TOP};

/// Supplies the input permission of field dialogs.
///
/// The field adapter publishes this before dialog streaming each fixed tick.
/// World playback ignores it.
#[derive(Resource)]
pub struct DialogInputPolicy {
    /// Whether field dialog confirmation and choice input are accepted this tick.
    pub allowed: bool,
}

impl Default for DialogInputPolicy {
    /// Allows dialog input.
    fn default() -> Self {
        Self { allowed: true }
    }
}
