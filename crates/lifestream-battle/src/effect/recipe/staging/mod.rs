//! Defines finite actor visibility and placement requests for effect staging.
//!
//! Definitions select actors, lifetimes, hinge curves and actor-local motion.
//! Runtime captures actor entities and poses at birth. Actor presentation owns
//! visibility, placement publication and restoration.

mod hinge;
mod motion;
mod selection;
/// Supplies actor pose curves and hinge staging requests.
pub use hinge::{StageFacing, StageHinge, StageOrigin, StagePhase, StageReach, StageRecipe};
/// Supplies the actor-local motion and track rules of staging.
pub use motion::{
    FollowPhase, StageCenter, StageCoincident, StageFollow, StageLevel, StageRelief, StageShadow,
    StageSpin, StageYaw,
};
/// Supplies formation, slot and result-recipient selection.
pub use selection::StageSelection;

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Selects combat actors by formation membership at the operation's birth.
#[derive(Clone, Copy, Debug)]
pub enum ActorGroup {
    /// Selects occupied party slots.
    Party,
    /// Selects occupied enemy slots.
    Enemies,
    /// Selects all combat actors, excluding auxiliary and diagnostic models.
    All,
}

/// Selects the combat actors that an actor fade darkens or tints at its birth.
#[derive(Clone, Copy, Debug)]
pub enum FadeActors {
    /// Selects every combat actor, excluding auxiliary and diagnostic models.
    All,
    /// Selects the invocation's result recipients.
    Recipients,
    /// Selects every combat actor that is not a result recipient.
    Others,
    /// Selects the combat actor with the original's actor index.
    ///
    /// Party slots are 0..=2 and enemy formation slots `4 + slot`.
    Index(
        /// Definition-owned actor index in `0..=9`.
        u16,
    ),
}

/// Moves the base height of selected actors to a world height.
///
/// The write keeps each actor's placement X/Z and facing and outlasts the
/// effect like [`ActorPlacement`]: it stays until an actor stream instruction
/// or a later write changes it. The write takes effect at the end of the
/// operation's fixed update and does not interpolate from the earlier height.
#[derive(Clone, Debug)]
pub struct ActorHeight {
    /// Definition-owned actor selection captured when the operation executes.
    pub selection: StageSelection,
    /// Definition-owned base height in Bevy world units; native Y converts as `-y * 0.01`.
    pub height: f32,
}

impl ActorHeight {
    /// Checks the selection and a finite height.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        if let StageSelection::Actors(slots) = &self.selection {
            ensure!(
                !slots.is_empty() && slots.len() <= 4096,
                "actor height slot count is invalid"
            );
        }
        ensure!(self.height.is_finite(), "actor height is non-finite");
        Ok(())
    }
}

/// Suppresses or permits the meshes of selected actors persistently.
///
/// The write sets the display suppression that actor stream visibility
/// instructions also control, so it outlasts the effect until an instruction
/// or a later write changes it. Hidden actors keep publishing their model
/// points. The write takes effect at the end of the operation's fixed update.
#[derive(Clone, Debug)]
pub struct ActorSuppression {
    /// Definition-owned actor selection captured when the operation executes.
    pub selection: StageSelection,
    /// Definition-owned suppression: true hides the meshes, false permits eligible meshes.
    pub suppressed: bool,
}

impl ActorSuppression {
    /// Checks the selection.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        if let StageSelection::Actors(slots) = &self.selection {
            ensure!(
                !slots.is_empty() && slots.len() <= 4096,
                "actor suppression slot count is invalid"
            );
        }
        Ok(())
    }
}

/// Moves the base placement of selected actors to a world pose.
///
/// The pose replaces each actor's own placement and facing, so it outlasts the
/// effect: it stays until an actor stream instruction, such as the formation
/// restore, or a later write changes it. Active staging tracks still override
/// it for display. The write takes effect at the end of the operation's fixed
/// update and does not interpolate from the earlier placement.
#[derive(Clone, Debug)]
pub struct ActorPlacement {
    /// Definition-owned actor selection captured when the operation executes.
    pub selection: StageSelection,
    /// Definition-owned base position in Bevy world units.
    pub translation: Vec3,
    /// Definition-owned unit facing rotation in Bevy world axes.
    pub rotation: Quat,
}

impl ActorPlacement {
    /// Checks the selection, a finite position and a unit facing.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        if let StageSelection::Actors(slots) = &self.selection {
            ensure!(
                !slots.is_empty() && slots.len() <= 4096,
                "actor placement slot count is invalid"
            );
        }
        ensure!(
            self.translation.is_finite(),
            "actor placement position is non-finite"
        );
        ensure!(
            self.rotation.is_finite() && (self.rotation.length_squared() - 1.0).abs() < 0.001,
            "actor placement facing is not a unit quaternion"
        );
        Ok(())
    }
}

/// Selects what an [`super::EffectOperation::LeaseActors`] lease does to its actors.
#[derive(Clone, Copy, Debug)]
pub enum ActorLeaseKind {
    /// Hides the actors.
    ///
    /// Hidden actors keep publishing their model points, so effects can still
    /// anchor to them.
    Hide,
    /// Holds the motion frames of the actors; held actors wait on motion completion.
    HoldMotion,
    /// Freezes the animation programs, motions and status color pulse of the actors.
    FreezeStatus,
    /// Hides the selection pointer of the actors.
    ///
    /// Effects that hold the fade fields of actors (display bit `0x01` in the
    /// original) use it. The lease does not hold action continuation.
    HidePointer,
}

/// Requests a finite actor lease that [`ActorLeaseKind`] selects.
///
/// Leases leave actor display eligibility and placement unchanged and end
/// with their lifetime or their effect.
#[derive(Clone, Debug)]
pub struct ActorLease {
    /// Definition-owned actor selection captured at birth.
    pub selection: StageSelection,
    /// Definition-owned expansion to enemies with exactly matching birth-world X/Z positions.
    pub coincident: StageCoincident,
    /// Definition-owned lifetime in eligible battle frames, from 1 through 4096.
    pub ticks: u16,
}

impl ActorLease {
    /// Checks the slot selection and lifetime.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        if let StageSelection::Actors(slots) = &self.selection {
            ensure!(
                !slots.is_empty() && slots.len() <= 4096,
                "actor hiding slot count is invalid"
            );
        }
        ensure!(
            (1..=4096).contains(&self.ticks),
            "actor hiding duration is invalid"
        );
        Ok(())
    }
}

/// Requests a persistent change of the model scale of actors.
///
/// The change adds `step` to each actor's model scale on each eligible battle
/// frame of its lifetime and stays after the effect ends. It composes with
/// Small. A canceled change keeps the steps applied so far.
#[derive(Clone, Debug)]
pub struct ActorGrowth {
    /// Definition-owned actor selection captured at birth.
    pub selection: StageSelection,
    /// Definition-owned dimensionless scale change per battle frame; native Q12 `0x100` is `1/16`.
    pub step: f32,
    /// Definition-owned number of steps in eligible battle frames, from 1 through 4096.
    pub ticks: u16,
}

impl ActorGrowth {
    /// Checks the slot selection, the step and the lifetime.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        if let StageSelection::Actors(slots) = &self.selection {
            ensure!(
                !slots.is_empty() && slots.len() <= 10,
                "actor growth slot count is invalid"
            );
        }
        ensure!(
            self.step.is_finite() && self.step.abs() <= 1.0,
            "actor growth step is invalid"
        );
        ensure!(
            (1..=4096).contains(&self.ticks),
            "actor growth duration is invalid"
        );
        Ok(())
    }
}

/// Requests a persistent visibility fade of actors.
///
/// A vanish fade tints each actor's body toward black over `ticks` battle
/// frames and then suppresses the mesh, as the actor stream's disappear request
/// does. An appear fade permits the mesh at once and raises the body from black
/// over `ticks` battle frames, as the actor stream's appear request does. The
/// action scope owns the fade, so it completes after the effect ends or is
/// canceled. Without a lease nothing restores the earlier visibility.
#[derive(Clone, Debug)]
pub struct ActorVisibilityFade {
    /// Definition-owned actor selection captured at birth.
    pub selection: StageSelection,
    /// Definition-owned expansion to enemies with exactly matching birth-world X/Z positions.
    pub coincident: StageCoincident,
    /// Definition-owned fade duration in battle frames, from 1 through 255.
    pub ticks: u8,
}

/// Selects the direction and the actors of an [`super::EffectOperation::ActorVisibility`] fade.
#[derive(Clone, Debug)]
pub enum ActorVisibility {
    /// Fades the selected actors out and suppresses their meshes.
    ///
    /// With a lease cap the fade keeps a lease beneath the invocation. Actors
    /// that are hidden at birth stay out of the fade and the lease. An actor
    /// leaves the lease when an appear fade or another owner shows it again;
    /// the lease ends when no actor remains. When the lease expires or its
    /// effect is canceled first, the remaining actors stop their vanish fade
    /// and show at once with their ordinary color.
    Vanish {
        /// Definition-owned selection and fade duration.
        fade: ActorVisibilityFade,
        /// Definition-owned lease cap in eligible battle frames, from 1 through 4096; `None` keeps the actors hidden.
        lease: Option<u16>,
    },
    /// Permits the meshes of the selected actors and fades them in.
    Appear(
        /// Definition-owned selection and fade duration.
        ActorVisibilityFade,
    ),
    /// Fades in the actors that the invocation's vanish leases still hold.
    ///
    /// The appear fade permits their meshes persistently and the leases then
    /// release them. Actors that the leases skipped at birth stay hidden.
    AppearLeased {
        /// Definition-owned fade duration in battle frames, from 1 through 255.
        ticks: u8,
    },
}

impl ActorVisibility {
    /// Checks the fade and the lease cap.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        match self {
            Self::Vanish { fade, lease } => {
                fade.check()?;
                ensure!(
                    lease.is_none_or(|ticks| (1..=4096).contains(&ticks)),
                    "actor vanish lease duration is invalid"
                );
            }
            Self::Appear(fade) => fade.check()?,
            Self::AppearLeased { ticks } => {
                ensure!(*ticks > 0, "vanish lease appear duration is zero")
            }
        }
        Ok(())
    }
}

impl ActorVisibilityFade {
    /// Checks the slot selection and the duration.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        if let StageSelection::Actors(slots) = &self.selection {
            ensure!(
                !slots.is_empty() && slots.len() <= 10,
                "actor visibility fade slot count is invalid"
            );
        }
        ensure!(self.ticks > 0, "actor visibility fade duration is zero");
        Ok(())
    }
}
