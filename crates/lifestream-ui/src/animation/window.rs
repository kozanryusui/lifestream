//! UI window open/close phase.
//!
//! UI windows may start open or open and close with a reveal: the frame grows
//! from zero to full size (opening) or shrinks to zero (closing) around the
//! window center, and the content is clipped to the frame. The dialog host
//! advances the phase and the [`UiWindowReveal`](super::UiWindowReveal) of its
//! windows a frame per fixed tick; other windows stay open.

use bevy::prelude::*;

/// Tracks the open/close phase of a UI window.
///
/// Inserted on the window root entity at creation time. The dialog host owns
/// the transitions of its windows and counts their frames in
/// [`DialogReveal`](crate::dialog::DialogReveal).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowPhase {
    /// Window is expanding from zero to full size.
    Opening,
    /// Window is fully open and displaying content.
    Open,
    /// Window is shrinking from full size to zero before despawn.
    Closing,
}
