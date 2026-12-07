//! Defines and emits script-selected particle patterns from an actor's preceding pose.
//!
//! Byte codes are validated at the VM boundary. Each pattern contains effect
//! identities and world-space motion; runtime work only rotates that motion.

mod radial;
mod scripted;

use super::{emission::WorldEffects, EffectKind};
use crate::{angle, camera::WorldCameraMode, WorldPhysicalEntity};
use anyhow::Result;
use bevy::prelude::*;
use lifestream_fixed::Angle;
use lifestream_vm_world::host::presentation::effect::ScriptEffect;
use rand::{rngs::SmallRng, RngExt};

/// Selects the headings that rotate a particle's offset, velocity and ground plane.
enum EmissionHeading {
    /// Actor yaw in radians for all three.
    Actor,
    /// Actor yaw with a random byte multiplied by 16 native units for all three.
    Randomized,
    /// Actor yaw for the offset and the plane; the velocity turns by
    /// `random byte * 8 - 0x400` native units from the actor yaw.
    ///
    /// The offset then stays behind the actor while the velocity spreads
    /// within a quarter turn either side of the actor yaw.
    Spread,
}

/// Defines a particle's initial world-space motion relative to its actor.
struct EmissionSpec {
    /// Clip and appearance selected for this particle.
    pub effect: EffectKind,
    /// Initial offset in world X/Y/Z units before heading rotation.
    pub offset: Vec3,
    /// Per-tick displacement in world X/Y/Z units before rotation.
    pub velocity: Vec3,
    /// Downward world Y acceleration per 30 Hz tick.
    pub gravity: f32,
    /// Headings that rotate world X/Z offset, velocity and the ground plane.
    pub heading: EmissionHeading,
}

/// Radian heading contributed by each random byte unit, derived from 16 native units.
const RANDOM_HEADING_STEP: f32 = Angle::radians_from_units(16.0);

/// Selects the fixed motion pattern for a script request.
fn emissions(kind: &ScriptEffect, camera: &WorldCameraMode) -> &'static [EmissionSpec] {
    let distant = *camera == WorldCameraMode::Distant;
    match kind {
        ScriptEffect::Radial => radial::RADIAL,
        ScriptEffect::Smoke => scripted::SMOKE,
        ScriptEffect::Trail => scripted::TRAIL,
        ScriptEffect::SpriteA => scripted::SPRITE_A,
        ScriptEffect::SpriteB => scripted::SPRITE_B,
        ScriptEffect::Spark => scripted::SPARK,
        ScriptEffect::AirA if distant => scripted::AIR_A_DISTANT,
        ScriptEffect::AirA => scripted::AIR_A_NEAR,
        ScriptEffect::AirB if distant => scripted::AIR_B_DISTANT,
        ScriptEffect::AirB => scripted::AIR_B_NEAR,
        ScriptEffect::AirC if distant => scripted::AIR_C_DISTANT,
        ScriptEffect::AirC => scripted::AIR_C_NEAR,
        ScriptEffect::AirD if distant => scripted::AIR_D_DISTANT,
        ScriptEffect::AirD => scripted::AIR_D_NEAR,
        ScriptEffect::NoOp => &[],
    }
}

/// Describes a particle with world-space motion ready for the effect owner.
pub(crate) struct EffectSpawn {
    /// Named clip and frame behavior.
    pub(super) kind: EffectKind,
    /// Initial position in Bevy world units.
    pub(super) position: Vec3,
    /// Displacement per 30 Hz tick in Bevy world units.
    pub(super) velocity: Vec3,
    /// Downward Y acceleration per 30 Hz tick.
    pub(super) gravity: f32,
    /// Ground-plane yaw in radians.
    pub(super) heading: f32,
}

/// Resolves a script burst while consuming random bytes in instruction order.
pub(crate) fn plan_burst(
    kind: ScriptEffect,
    actor: &WorldPhysicalEntity,
    camera: &WorldCameraMode,
    rng: &mut SmallRng,
) -> Vec<EffectSpawn> {
    emissions(&kind, camera)
        .iter()
        .map(|spec| {
            let (heading, velocity_heading) = match spec.heading {
                EmissionHeading::Actor => (actor.heading, actor.heading),
                EmissionHeading::Randomized => {
                    let heading =
                        actor.heading + f32::from(rng.random::<u8>()) * RANDOM_HEADING_STEP;
                    (heading, heading)
                }
                EmissionHeading::Spread => {
                    let turn = f32::from(rng.random::<u8>()) * 8.0 - 1024.0;
                    (actor.heading, actor.heading + angle::from_native(turn))
                }
            };
            let offset = Quat::from_rotation_y(heading) * spec.offset;
            let velocity = Quat::from_rotation_y(velocity_heading) * spec.velocity;
            EffectSpawn {
                kind: spec.effect,
                position: actor.previous_position + offset,
                velocity,
                gravity: spec.gravity,
                heading,
            }
        })
        .collect()
}

impl WorldEffects {
    /// Emits a recurring burst during the effect owner's fixed update.
    pub fn burst(
        &mut self,
        kind: ScriptEffect,
        actor: &WorldPhysicalEntity,
        camera: &WorldCameraMode,
        rng: &mut SmallRng,
    ) -> Result<()> {
        for spawn in plan_burst(kind, actor, camera, rng) {
            self.spawn(
                spawn.kind,
                spawn.position,
                spawn.velocity,
                spawn.gravity,
                spawn.heading,
            )?;
        }
        Ok(())
    }
}
