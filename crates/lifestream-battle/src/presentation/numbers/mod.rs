//! Draws battle results with fixed lifetimes and interpolated screen positions.
//!
//! Cue delivery produces number requests. Fixed spawning samples actor attachments
//! and creates palette-bound glyphs. Presentation projects the retained anchor through
//! the current camera and interpolates bounce; scope teardown cancels visual tails.

mod layout;
mod render;
pub(crate) mod state;

pub(crate) use render::{project, spawn};
pub(crate) use state::advance;
