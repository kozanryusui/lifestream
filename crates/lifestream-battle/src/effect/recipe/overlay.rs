//! Defines requests to the scene's white screen overlay.
//!
//! The overlay is shared by every effect in a scene. A rise restarts it from
//! black; a reverse fades it from its current intensity. The screen worker owns
//! the intensity and draws it on each battle frame.

use std::num::NonZeroU8;

/// Changes the direction of the scene's white screen overlay.
#[derive(Clone, Debug)]
pub enum OverlayRamp {
    /// Restarts the overlay from black and raises it to full white over `updates` battle frames.
    ///
    /// Full white holds until a reverse request.
    Rise {
        /// Definition-owned rise duration in battle frames.
        updates: NonZeroU8,
    },
    /// Lowers the current overlay to black over `updates` battle frames.
    ///
    /// A reverse without a live overlay does nothing.
    Reverse {
        /// Definition-owned fade duration in battle frames.
        updates: NonZeroU8,
    },
}
