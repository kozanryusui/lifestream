//! Dialog windows, their slot configuration and the dialog host.
//!
//! Scripts address dialog slots through [`WindowId`] (`0..=3`).
//! [`DialogHost`] owns the slots of the active field or world scene and
//! advances them on the fixed tick.

mod host;

pub use host::{
    ui_accept_dialog_requests, ui_advance_dialog_windows, ui_apply_dialog_config,
    ui_interpolate_dialog_reveal, ui_reset_dialog_windows, DialogClosure, DialogHost, DialogPhase,
    DialogPlane, DialogReveal, DialogSlot, FieldDialogText,
};

use bevy::prelude::*;
use lifestream_types::{WindowId, WindowMode};

/// Identifies the dialog slot of a window root.
///
/// [`DialogHost`] inserts it on the windows it spawns. Clock content finds its
/// window through it.
#[derive(Component, Debug)]
pub struct DialogWindow {
    /// Slot that the window occupies.
    pub window: WindowId,
}

/// Supplies dialog geometry and playback policy independently of its script owner.
#[derive(Component, Debug)]
pub struct DialogContent {
    /// Width in logical UI pixels.
    pub width: u16,
    /// Height in logical UI pixels.
    pub height: u16,
    /// Current display mode.
    pub mode: WindowMode,
    /// Whether the window responds to player input (confirm to
    /// advance/dismiss). Non-interactable windows skip the end-of-text
    /// confirm wait.
    pub interactable: bool,
    /// Playback rules of the scene that owns the window.
    pub rules: TextRules,
    /// Whether text bypasses credit accumulation and emits an immediate batch.
    pub immediate: bool,
}

/// Selects the text playback rules of a dialog window.
///
/// | Rule | Field | World |
/// | --- | --- | --- |
/// | text plays while the window | is open or shrinks | is open |
/// | held confirm accelerates by | 2 per frame | 1 per frame |
/// | a character needs credits | at least its cost | above its cost |
/// | input permission | [`DialogInputPolicy`](crate::text::stream::DialogInputPolicy) | always |
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRules {
    /// Field dialog playback.
    Field,
    /// World dialog playback.
    World,
}

/// State for an active dialog with selectable choices.
///
/// Present on dialog windows that show `ShowAsk` content. Tracks the
/// selectable range and the current cursor position. Inserted as a
/// separate component so it can be attached via deferred commands on
/// freshly-spawned window entities.
#[derive(Component, Debug, Clone, Copy)]
pub struct AskState {
    /// First selectable choice line (absolute 0-indexed).
    pub first: u8,
    /// Last selectable choice line (absolute 0-indexed).
    pub last: u8,
    /// Current cursor position (absolute 0-indexed line).
    pub selection: u8,
}

/// Marks a window whose closure started after a confirm or a script request.
///
/// [`DialogHost`] reports `ask_selection` when the window reaches zero size,
/// also when a script closes a choice before the player confirms it.
#[derive(Component, Debug, Clone)]
pub struct PendingClose {
    /// The choice selection, if the window showed a choice.
    pub ask_selection: Option<u8>,
}

/// Stored geometry and display settings for one dialog window slot.
///
/// Scripts change it through [`DialogHost`]. The host spawns the next window
/// of the slot from it.
#[derive(Debug, Clone)]
pub struct DialogWindowConfig {
    /// X position in logical UI pixels with a top-left origin.
    pub x: i16,
    /// Y position in logical UI pixels with a top-left origin.
    pub y: i16,
    /// Width in logical UI pixels.
    pub w: u16,
    /// Height in logical UI pixels.
    pub h: u16,
    /// Current display mode.
    pub mode: WindowMode,
    /// Whether the window responds to player input.
    pub interactable: bool,
    /// Whether text reveals an immediate batch instead of normal credit accumulation.
    pub immediate: bool,
}

impl DialogWindowConfig {
    /// Returns the default geometry for the given window slot.
    ///
    /// A script window reset restores these values. Window `1`
    /// defaults to the top of the screen (`y = 8`); all other windows default
    /// to the bottom area (`y = 149`). Width is `304` logical UI pixels and
    /// height is `74` logical UI pixels for all slots.
    pub(crate) fn wrest_default(slot: usize) -> Self {
        let y = if slot == 1 { 8 } else { 149 };
        Self {
            x: 8,
            y,
            w: 304,
            h: 74,
            mode: WindowMode::Normal,
            interactable: true,
            immediate: false,
        }
    }
}
