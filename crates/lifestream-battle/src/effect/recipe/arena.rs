//! Defines finite color curves for arena fades, modulations, backdrops, mesh hiding and actor fades.
//!
//! Behaviors supply a color and a weight for each battle frame. The arena fade
//! lease owns arena playback; stage presentation applies the weight to every
//! arena material, or to the backdrop that replaces or covers the stage, until
//! the lease expires or its effect is canceled. A fade mixes toward the color;
//! a modulation multiplies by white mixed toward the color. Actor fades instead
//! write a Q12 fade word on each battle frame or leave it, so that a pulsing
//! status of the actor keeps stepping the word.

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::borrow::Cow;

/// Selects the arena meshes that a mesh-hiding lease hides.
#[derive(Clone, Debug)]
pub enum ArenaMeshes {
    /// Hides the sky meshes: the original's stage flag 4.
    ///
    /// The stage styles that draw a sky (every style except the scrolling
    /// pairs) skip stage meshes 2 through 4. Other styles hide nothing.
    Sky,
    /// Hides every drawn instance of the listed stage polygon members.
    ///
    /// Members are zero-based: the original's one-based stage mesh `n` is member
    /// `n - 1`. Members that the stage style does not draw hide nothing.
    Members(
        /// Definition-owned zero-based member indices, with 1..=32 entries.
        &'static [usize],
    ),
}

/// Mixes or modulates the arena or the backdrop toward a color over a finite curve.
#[derive(Clone, Debug)]
pub struct ArenaFadeRecipe {
    /// Definition-owned mix weights in `0..=1`, one per battle frame from birth.
    ///
    /// The curve holds 1..=4096 samples. Zero shows the ordinary colors; one
    /// shows `color`, or multiplies by it for a modulation. The original's stage
    /// fade `f` (Q12) maps to `min(f >> 4, 255) / 255`.
    pub samples: Cow<'static, [f32]>,
    /// Definition-owned normalized RGB target in `0..=1`; black darkens the arena or the actors.
    ///
    /// A modulation uses the original's stage color bytes divided by 255.
    pub color: Vec3,
}

impl ArenaFadeRecipe {
    /// Checks the curve length and weight range before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            (1..=4096).contains(&self.samples.len())
                && self
                    .samples
                    .iter()
                    .all(|weight| weight.is_finite() && (0.0..=1.0).contains(weight)),
            "effect arena fade curve is invalid"
        );
        ensure!(
            self.color.is_finite()
                && self.color.cmpge(Vec3::ZERO).all()
                && self.color.cmple(Vec3::ONE).all(),
            "effect arena fade color is invalid"
        );
        Ok(())
    }
}

/// Writes the fade word of birth-selected actors on a battle frame.
#[derive(Clone, Copy, Debug)]
pub enum FadeWrite {
    /// Assigns the signed Q12 fade word; `0x1000` and more show the full color.
    Set(i16),
    /// Leaves the word, so that a pulsing status steps it by `0x80` on the frame.
    Hold,
}

/// Mixes birth-selected actors toward a color through a finite list of fade word writes.
///
/// A fade word `f` mixes by `1 - c / 255`, with the control byte
/// `c = (255 - (f >> 4)) & 0xff` for `f >> 4 < 256` and zero otherwise. A
/// negative word therefore gives a small control byte and an almost full mix.
#[derive(Clone, Debug)]
pub struct ActorFadeRecipe {
    /// Definition-owned writes, one per battle frame from birth.
    ///
    /// The list holds 1..=4096 writes and starts with a [`FadeWrite::Set`].
    pub writes: Cow<'static, [FadeWrite]>,
    /// Definition-owned normalized RGB target in `0..=1`; black darkens the actors.
    pub color: Vec3,
}

impl ActorFadeRecipe {
    /// Checks the write count, the first write and the color before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            (1..=4096).contains(&self.writes.len())
                && matches!(self.writes.first(), Some(FadeWrite::Set(_))),
            "effect actor fade writes are invalid"
        );
        ensure!(
            self.color.is_finite()
                && self.color.cmpge(Vec3::ZERO).all()
                && self.color.cmple(Vec3::ONE).all(),
            "effect actor fade color is invalid"
        );
        Ok(())
    }
}

/// Selects the stage change that an [`super::EffectOperation::ArenaFade`] lease applies.
#[derive(Clone, Debug)]
pub enum ArenaTarget {
    /// Mixes the arena toward the color.
    Mix,
    /// Multiplies the arena by white mixed toward the color.
    ///
    /// This is the original's stage color with a stage fade: a weight of zero
    /// keeps the arena colors, so white leaves the arena unchanged at every
    /// weight. A black color darkens the arena as [`Self::Mix`] does.
    Modulate,
    /// Shows a flat backdrop in the color scaled by the curve.
    ///
    /// A weight of zero shows black; one shows the full color. Without a depth
    /// it hides the stage, covers its viewport region behind every actor and
    /// effect and leaves the rest of the background black. With a depth the
    /// stage stays and the backdrop hides everything beyond that view distance.
    /// Screen flashes draw over the backdrop.
    Backdrop {
        /// Definition-owned logical viewport width and height in pixels from the
        /// top-left corner of the 320 by 240 view, each at least one.
        extent: UVec2,
        /// Definition-owned view distance in Bevy battle world units.
        ///
        /// `None` hides the stage and draws the backdrop behind every model. A
        /// positive distance keeps the stage visible and hides stage geometry,
        /// models and effects beyond that distance from the camera.
        depth: Option<f32>,
    },
    /// Hides selected arena meshes while the curve lasts; the weights and the color have no effect.
    ///
    /// The other stage meshes and the background stay. Expiry and cancellation
    /// show the meshes again; concurrent leases hide the union of their meshes.
    /// The original's sky flag and its mesh removal both use this lease, so the
    /// arena geometry stays unchanged.
    HideMeshes(
        /// Definition-owned mesh selection.
        ArenaMeshes,
    ),
}

impl ArenaTarget {
    /// Defines the battle viewport, logical columns 0..320 and rows 0..166.
    pub const VIEWPORT: UVec2 = UVec2::new(320, 166);

    /// Checks the backdrop region and depth and the mesh selection before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        match self {
            Self::Mix | Self::Modulate | Self::HideMeshes(ArenaMeshes::Sky) => {}
            Self::Backdrop { extent, depth } => {
                ensure!(
                    (1..=320).contains(&extent.x) && (1..=240).contains(&extent.y),
                    "effect backdrop region is invalid"
                );
                ensure!(
                    depth.is_none_or(|depth| depth.is_finite() && depth > 0.0),
                    "effect backdrop depth is invalid"
                );
            }
            Self::HideMeshes(ArenaMeshes::Members(members)) => ensure!(
                (1..=32).contains(&members.len()),
                "arena mesh hiding requires 1..=32 members"
            ),
        }
        Ok(())
    }
}
