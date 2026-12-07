//! Fade commands of field scripts.

use lifestream_types::FadeProfile;

/// A screen fade that scripts send to the [`crate::FieldHost`].
#[derive(Debug, Clone, PartialEq)]
pub enum FadeCommand {
    /// Start a screen fade using a resolved host-facing fade profile.
    Fade {
        r: u8,
        g: u8,
        b: u8,
        profile: FadeProfile,
    },
}
