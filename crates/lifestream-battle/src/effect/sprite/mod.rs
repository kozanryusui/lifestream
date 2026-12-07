//! Plays finite sprite frames and presents oriented world attachments.
//!
//! Effect owners supply scene roots, frame handles and sampled attachments.
//! Fixed execution selects frames while render presentation applies the current
//! camera basis. Parent teardown cancels the sprite and its retained handles.

mod facing;
mod render;
pub(crate) mod sequence;
mod state;
mod tint;
pub(crate) mod track;

/// Supplies birth-owned quad bases and Euler motion to sprite presentation.
pub(crate) use facing::{FacingBasis, SpriteFacing};
pub(crate) use render::{present, Billboard, SpriteLead, ViewLocked};
pub(crate) use sequence::{
    SpriteDisplay, SpriteFrame, SpriteFramePart, SpriteFrameVisibility, SpriteSequence,
};
pub(crate) use state::{advance, SpriteAnimation, SpriteGrowth};
/// Presents birth-owned sprite colors before render extraction.
pub(crate) use tint::present as present_color;
/// Supplies controller-owned normalized RGBA interpolation samples.
pub(crate) use tint::SpriteModulation;
