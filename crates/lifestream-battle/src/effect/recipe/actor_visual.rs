//! Defines the common actor visuals that effect definitions start.
//!
//! The battle scene owns the assets of these visuals: the common impact table,
//! the `SEFFECT1` flash strip, the ground flash emitter and the gun-fire
//! emitter. Definitions select
//! the visual, its placement and its scale; the effect owner holds the started
//! visual until its tail drains or the effect is canceled.
//!
//! | Variant | Visual |
//! | --- | --- |
//! | [`ActorVisual::Impact`] | A row of the 72-row common impact table (standard actor visual codes `0x00..=0x47`). |
//! | [`ActorVisual::GroundFlash`] | Four expanding ground flashes below alternating attachment points of each selected actor. |
//! | [`ActorVisual::Spark`] | The eight-frame `SEFFECT1` flash sprite at a point. |
//! | [`ActorVisual::Gunfire`] | Muzzle flashes, ground glows, shell casings and sparks from a model point of an actor. |

use super::{EffectAnchor, PointSelection, StageSelection};
use lifestream_fixed::Q12;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use lifestream_formats::battle::GunfireWindow;

/// Number of rows in the common impact table.
const IMPACT_ROWS: u8 = 0x48;

/// Selects a common actor visual and its placement.
#[derive(Clone, Debug)]
pub enum ActorVisual {
    /// Plays a common impact table row at an anchor sampled when the operation executes.
    ///
    /// The anchor normally selects an actor's first attachment; actor anchors
    /// also move the sprites along the camera ray by the negative actor extent.
    Impact {
        /// Definition-owned table row in `0x00..=0x47`.
        visual: u8,
        /// Definition-owned dimensionless multiplier of the row's offsets and scales; native Q12 `M` gives `M / 0x1000`, in `(0, 8]`.
        scale: f32,
        /// Definition-owned placement sampled at birth in Bevy world units.
        anchor: EffectAnchor,
        /// Behavior-owned horizontal mirror, the standard actor visual code bit `0x100`.
        ///
        /// A mirrored row negates its camera-plane X offsets and flips its sprites horizontally.
        mirror: bool,
    },
    /// Starts the ground flash emitter for each selected actor.
    ///
    /// Each emitter samples the actor's attachments 11 and 12 on four
    /// consecutive updates and draws an expanding flash on the ground below
    /// each valid point. It captures the actor's placement scale at birth.
    GroundFlash(
        /// Definition-owned actor selection resolved at birth, without coincident-enemy expansion.
        StageSelection,
    ),
    /// Draws the eight-frame `SEFFECT1` flash sprite at a fixed point.
    ///
    /// The sprite moves toward the camera along the camera ray by native
    /// `scale_x * 0x1000 >> 4` units, which is `scale.x * 2.56` Bevy units.
    Spark {
        /// Definition-owned point sampled at birth in Bevy world units.
        anchor: EffectAnchor,
        /// Behavior-owned world offset added to the sampled point, in Bevy world units.
        offset: Vec3,
        /// Definition-owned dimensionless camera-plane X/Y scale; native Q12 `0x1000` is `1.0`.
        scale: Vec2,
    },
    /// Starts the actor gun-fire emitter at a model point of an actor.
    ///
    /// The emitter is the one that actor stream opcodes start: on every second
    /// eligible battle frame it draws a one-frame muzzle flash mesh `offset`
    /// native units along the point's forward axis with a ground glow below,
    /// and, unless `control` bit `0x80` is set, a shell casing with a spark.
    /// The effect owner holds the emitter and its shells.
    Gunfire {
        /// Definition-owned actor index: party slots `0..=2`, enemies `4 + slot`.
        actor: u16,
        /// Definition-owned zero-based model point index of the actor.
        point: usize,
        /// Definition-owned flash offset in native battle units.
        offset: i16,
        /// Definition-owned first eligible emitter age in battle frames.
        start: u8,
        /// Definition-owned emission length and debris choice.
        window: GunfireWindow,
    },
}

impl ActorVisual {
    /// Plays an unmirrored common impact row at the branch recipient's first attachment.
    ///
    /// `q12` is the native Q12 row multiplier; `0x1000` keeps the table's sizes.
    pub const fn recipient_impact(visual: u8, q12: u16) -> Self {
        Self::Impact {
            visual,
            scale: Q12(q12 as i32).to_f32(),
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
            mirror: false,
        }
    }

    /// Checks the table row, the scales and the anchors.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        match self {
            Self::Impact {
                visual,
                scale,
                anchor,
                ..
            } => {
                anchor.check()?;
                ensure!(
                    *visual < IMPACT_ROWS,
                    "common impact row {visual:#04x} exceeds the table"
                );
                ensure!(
                    scale.is_finite() && *scale > 0.0 && *scale <= 8.0,
                    "common impact scale is outside (0, 8]"
                );
            }
            Self::GroundFlash(selection) => {
                if let StageSelection::Actors(slots) = selection {
                    ensure!(
                        !slots.is_empty() && slots.len() <= 10,
                        "ground flash requires 1..=10 actor slots"
                    );
                }
            }
            Self::Spark {
                anchor,
                offset,
                scale,
            } => {
                anchor.check()?;
                ensure!(
                    offset.is_finite() && scale.is_finite() && scale.abs().max_element() <= 8.0,
                    "actor spark offset or scale is invalid"
                );
            }
            Self::Gunfire { actor, .. } => {
                ensure!(
                    *actor <= 2 || (4..10).contains(actor),
                    "gun-fire actor index {actor} is outside the party and enemy slots"
                );
            }
        }
        Ok(())
    }
}
