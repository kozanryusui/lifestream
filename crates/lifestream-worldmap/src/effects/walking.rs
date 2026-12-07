//! Emits character particles from accepted terrain and animation state.
//!
//! Accepted on-foot movement selects terrain particles; a moving Warship or
//! Tiny Bronco emits its wake, a moving Submarine emits its wake or its bubbles,
//! a moving controlled Buggy throws up splashes, dust or forest sprites, and a
//! moving chocobo kicks up dust or snow, leaves snow footprints, forest sprites
//! and water splashes. Other vehicle movement does not emit particles here.

use super::{EffectKind, WorldEffects};
use crate::model::WorldModel;
use crate::{
    coordinates::{self, NearbyImage},
    session::WorldSimulation,
    terrain::{TerrainAccess, TerrainType},
    WorldMapKind,
};
use lifestream_fixed::Angle;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_state::HighwindModel;

/// First authored step pose in the walking clip.
const FIRST_STEP_FRAME: i32 = 1;
/// Second authored step pose in the walking clip.
const SECOND_STEP_FRAME: i32 = 8;
/// First footprint offset yaw relative to actor facing, converted from `0xc00`.
const FIRST_STEP_HEADING: f32 = Angle::radians_from_units(3072.0);
/// Second footprint offset yaw relative to actor facing, converted from `0x400`.
const SECOND_STEP_HEADING: f32 = Angle::radians_from_units(1024.0);
/// World distance between an actor origin and its footprint.
const FOOTPRINT_OFFSET: f32 = 40.0;
/// World Y velocity per fixed tick for terrain puffs.
const PUFF_RISE: f32 = 20.0;
/// World Y offset for forest sprites above the actor.
const FOREST_HEIGHT: f32 = 300.0;
/// World distance behind the Warship's previous position for its wake, from native `0xfd44` = -700.
const SHIP_WAKE_OFFSET: f32 = 700.0;
/// Native local X offsets of the two Tiny Bronco wake sprites, `400` and `0xfe0c` = -500.
const BRONCO_WAKE_OFFSETS: [f32; 2] = [400.0, -500.0];
/// Native model-local offset of the surface Submarine wake, `(0, 0xf0, 0xfe0c)`.
///
/// The height of 240 units cancels the Submarine's ground offset of -240, so the wake lies on the water.
const SUBMARINE_WAKE_OFFSET: Vec3 = Vec3::new(0.0, 240.0, -500.0);
/// Native model-local offset of the underwater Submarine bubble, `(0, 200, 0xfe70)`.
const SUBMARINE_BUBBLE_OFFSET: Vec3 = Vec3::new(0.0, 200.0, -400.0);
/// World Y velocity per fixed tick of the underwater Submarine bubble, from native `0x32`.
const SUBMARINE_BUBBLE_RISE: f32 = 50.0;
/// Native model-local offsets of the two Buggy particles: `(0x96, 100, 0xfed4)`
/// and `(0xff6a, 100, 0xfed4)`, so 150 or -150 to the side, 100 up and 300 behind.
const BUGGY_OFFSETS: [Vec3; 2] = [
    Vec3::new(150.0, 100.0, -300.0),
    Vec3::new(-150.0, 100.0, -300.0),
];
/// World Y velocity per fixed tick of the Buggy particles.
const BUGGY_RISE: f32 = 20.0;
/// World Y gravity per fixed tick of the Buggy particles.
const BUGGY_GRAVITY: f32 = 10.0;
/// World Y offset and Y velocity per fixed tick of chocobo dust and snow, from native 100.
const CHOCOBO_KICK_HEIGHT: f32 = 100.0;
/// World Y gravity per fixed tick of chocobo dust and snow, from native 50.
const CHOCOBO_KICK_GRAVITY: f32 = 50.0;
/// World distance between a chocobo and its footprint, from native `0x78` = 120.
const CHOCOBO_FOOTPRINT_OFFSET: f32 = 120.0;
/// World distance behind a chocobo for its splash, from native `0xff9c` = -100.
const CHOCOBO_SPLASH_OFFSET: f32 = 100.0;
/// Walking pose interval for forest emission in 30 Hz ticks.
const FOREST_INTERVAL: i32 = 3;

/// Selects the terrain particle family for a sampled terrain code.
enum WalkingSurface {
    /// Footprints on bare ground.
    Footprints,
    /// Short rising puffs.
    Puff,
    /// Sprite above forest terrain.
    Forest,
    /// Ground trail on marsh terrain.
    Trail,
    /// Terrain without an on-foot particle.
    None,
}

impl WorldEffects {
    /// Emits confirmed character terrain effects before active particles advance.
    pub(super) fn walking(
        &mut self,
        simulation: &WorldSimulation,
        family: &WorldMapKind,
    ) -> Result<()> {
        for (identity, actor) in &simulation.actors {
            // A moving Warship leaves a wake 700 units behind its previous position on
            // every fourth animation frame, controlled or scripted.
            if actor.model.as_ref() == Some(&WorldModel::Warship) && !actor.hidden {
                let frame = actor.animation.phase.floor() as i32;
                let moving = actor.position.x != actor.previous_position.x
                    || actor.position.z != actor.previous_position.z;
                if moving && frame & 3 == 0 {
                    let offset = Quat::from_rotation_y(actor.heading)
                        * Vec3::new(0.0, 0.0, -SHIP_WAKE_OFFSET);
                    self.spawn(
                        EffectKind::ShipWake,
                        actor.previous_position + offset,
                        Vec3::ZERO,
                        0.0,
                        actor.heading,
                    )?;
                }
                continue;
            }
            // A moving Tiny Bronco on the water leaves two wake sprites beside its
            // previous position on every third animation frame, controlled or not.
            if actor.model.as_ref() == Some(&WorldModel::TinyBronco) && !actor.hidden {
                let frame = actor.animation.phase.floor() as i32;
                let moving = actor.position.x != actor.previous_position.x
                    || actor.position.z != actor.previous_position.z;
                if moving && !actor.airborne && frame.rem_euclid(3) == 0 {
                    for side in BRONCO_WAKE_OFFSETS {
                        let offset =
                            Quat::from_rotation_y(actor.heading) * Vec3::new(side, 0.0, 0.0);
                        self.spawn(
                            EffectKind::BroncoWake,
                            actor.previous_position + offset,
                            Vec3::ZERO,
                            0.0,
                            actor.heading,
                        )?;
                    }
                }
                continue;
            }
            // A moving Submarine, controlled or scripted, leaves a wake sprite on every
            // tick on the surface and a rising bubble on every eighth animation frame
            // underwater.
            if actor.model.as_ref() == Some(&WorldModel::Submarine) && !actor.hidden {
                // The clip has six frames, so the frame after the advance never reads
                // zero. The rule reads the frame before the advance.
                let frame = actor.animation.previous.floor() as i32;
                let moving = actor.position.x != actor.previous_position.x
                    || actor.position.z != actor.previous_position.z;
                let pose = Quat::from_rotation_y(actor.heading);
                match family {
                    WorldMapKind::Surface if moving => {
                        let wakes = [
                            EffectKind::SubmarineWake0,
                            EffectKind::SubmarineWake1,
                            EffectKind::SubmarineWake2,
                            EffectKind::SubmarineWake3,
                        ];
                        self.spawn(
                            wakes[(self.ticks & 3) as usize],
                            actor.previous_position + pose * SUBMARINE_WAKE_OFFSET,
                            Vec3::ZERO,
                            0.0,
                            actor.heading,
                        )?;
                    }
                    WorldMapKind::Underwater if moving && frame & 7 == 0 => {
                        self.spawn(
                            EffectKind::SubmarineBubble,
                            actor.previous_position + pose * SUBMARINE_BUBBLE_OFFSET,
                            Vec3::new(0.0, SUBMARINE_BUBBLE_RISE, 0.0),
                            0.0,
                            actor.heading,
                        )?;
                    }
                    _ => {}
                }
                continue;
            }
            // A moving controlled Buggy emits on every third animation frame: a
            // sprite above it in forest, otherwise two particles behind it that
            // follow its heading and tilt, splashes on terrain 4 and dust elsewhere.
            if actor.model.as_ref() == Some(&WorldModel::Buggy) && !actor.hidden {
                let frame = actor.animation.phase.floor() as i32;
                let moving = actor.position.x != actor.previous_position.x
                    || actor.position.z != actor.previous_position.z;
                let controlled = simulation.controlled.as_ref() == Some(identity);
                let Some(terrain) = actor.terrain.as_ref() else {
                    continue;
                };
                if !(moving && controlled && frame.rem_euclid(3) == 0) {
                    continue;
                }
                let code = &terrain.attributes.terrain;
                if matches!(code, TerrainType::Forest | TerrainType::Jungle) {
                    self.spawn(
                        EffectKind::BuggyForest,
                        actor.previous_position + Vec3::new(0.0, FOREST_HEIGHT, 0.0),
                        Vec3::ZERO,
                        0.0,
                        0.0,
                    )?;
                    continue;
                }
                let kind = if *code == TerrainType::RiverCrossing {
                    EffectKind::BuggySplash
                } else {
                    EffectKind::BuggyDust
                };
                let pose = Quat::from_euler(
                    EulerRot::YXZ,
                    actor.heading + actor.display_angles.y,
                    actor.display_angles.x,
                    actor.display_angles.z,
                );
                for offset in BUGGY_OFFSETS {
                    self.spawn(
                        kind,
                        actor.previous_position + pose * offset,
                        Vec3::new(0.0, BUGGY_RISE, 0.0),
                        BUGGY_GRAVITY,
                        0.0,
                    )?;
                }
                continue;
            }
            // A moving chocobo emits on its run frames, the first matching rule
            // winning: dust or snow kicked back on frames 2 and 14, footprints on
            // snow on frames 1 and 13 (snow ends the checks), a sprite above forest
            // on every third frame, and a splash behind it over water on frames 1
            // and 13.
            if actor.model.as_ref().is_some_and(WorldModel::carries_rider) && !actor.hidden {
                let Some(terrain) = actor.terrain.as_ref() else {
                    continue;
                };
                let displacement = coordinates::displacement(
                    &actor.previous_position,
                    &actor.position,
                    NearbyImage::Collision,
                );
                if displacement == Vec2::ZERO {
                    continue;
                }
                let frame = actor.animation.phase.floor() as i32;
                let code = &terrain.attributes.terrain;
                if matches!(frame, 2 | 14) && TerrainAccess::ChocoboKick.allows(code) {
                    // The kick starts a step behind the previous position, 100 units
                    // up, and flies backward and up against gravity 50.
                    let back = Vec3::new(displacement.x, 0.0, displacement.y);
                    self.spawn(
                        if *code == TerrainType::Snow {
                            EffectKind::ChocoboSnow
                        } else {
                            EffectKind::ChocoboDust
                        },
                        actor.previous_position - back + Vec3::new(0.0, CHOCOBO_KICK_HEIGHT, 0.0),
                        Vec3::new(-back.x, CHOCOBO_KICK_HEIGHT, -back.z),
                        CHOCOBO_KICK_GRAVITY,
                        actor.heading,
                    )?;
                    continue;
                }
                if *code == TerrainType::Snow && *family != WorldMapKind::Glacier {
                    if matches!(frame, 1 | 13) {
                        let orientation = actor.heading
                            + if frame == 1 {
                                SECOND_STEP_HEADING
                            } else {
                                FIRST_STEP_HEADING
                            };
                        let offset = Quat::from_rotation_y(orientation)
                            * Vec3::new(0.0, 0.0, CHOCOBO_FOOTPRINT_OFFSET);
                        self.spawn(
                            EffectKind::ChocoboFootprint,
                            actor.previous_position + offset,
                            Vec3::ZERO,
                            0.0,
                            actor.heading,
                        )?;
                    }
                    continue;
                }
                if TerrainAccess::ForestSprite.allows(code)
                    && frame.rem_euclid(FOREST_INTERVAL) == 0
                {
                    self.spawn(
                        EffectKind::ForestSprite,
                        actor.previous_position + Vec3::new(0.0, FOREST_HEIGHT, 0.0),
                        Vec3::ZERO,
                        0.0,
                        actor.heading,
                    )?;
                    continue;
                }
                if matches!(frame, 1 | 13) && TerrainAccess::ChocoboSplash.allows(code) {
                    let offset = Quat::from_rotation_y(actor.heading)
                        * Vec3::new(0.0, 0.0, -CHOCOBO_SPLASH_OFFSET);
                    self.spawn(
                        EffectKind::ChocoboSplash,
                        actor.previous_position + offset,
                        Vec3::ZERO,
                        0.0,
                        actor.heading,
                    )?;
                }
                continue;
            }
            if !actor.model.as_ref().is_some_and(WorldModel::is_leader)
                || actor.hidden
                || actor.retained
            {
                continue;
            }
            let Some(terrain) = &actor.terrain else {
                continue;
            };
            let frame = actor.animation.phase.floor() as i32;
            let controlled = simulation.controlled.as_ref() == Some(identity);
            let displacement = coordinates::displacement(
                &actor.previous_position,
                &actor.position,
                NearbyImage::Collision,
            );
            let moving = displacement != Vec2::ZERO;
            let code = &terrain.attributes.terrain;
            let surface = if TerrainAccess::Footprints.allows(code) {
                WalkingSurface::Footprints
            } else if TerrainAccess::WalkingPuff.allows(code) {
                WalkingSurface::Puff
            } else if TerrainAccess::ForestSprite.allows(code) {
                WalkingSurface::Forest
            } else if TerrainAccess::WalkingTrail.allows(code) {
                WalkingSurface::Trail
            } else {
                WalkingSurface::None
            };
            if controlled
                && moving
                && matches!(surface, WalkingSurface::Footprints)
                && *family != WorldMapKind::Glacier
            {
                if matches!(frame, FIRST_STEP_FRAME | SECOND_STEP_FRAME) {
                    let orientation = actor.heading
                        + if frame == FIRST_STEP_FRAME {
                            FIRST_STEP_HEADING
                        } else {
                            SECOND_STEP_HEADING
                        };
                    let offset =
                        Quat::from_rotation_y(orientation) * Vec3::new(0.0, 0.0, FOOTPRINT_OFFSET);
                    self.spawn(
                        if frame == FIRST_STEP_FRAME {
                            EffectKind::FootstepRight
                        } else {
                            EffectKind::FootstepLeft
                        },
                        actor.previous_position + offset,
                        Vec3::ZERO,
                        0.0,
                        // The step yaw only places the print beside the actor;
                        // the print itself faces along the actor's heading.
                        actor.heading,
                    )?;
                }
                continue;
            }
            if moving
                && matches!(surface, WalkingSurface::Puff)
                && matches!(frame, FIRST_STEP_FRAME | SECOND_STEP_FRAME)
            {
                self.spawn(
                    EffectKind::TerrainPuff,
                    actor.previous_position,
                    Vec3::new(0.0, PUFF_RISE, 0.0),
                    0.0,
                    actor.heading,
                )?;
                continue;
            }
            if !controlled || !moving {
                continue;
            }
            if matches!(surface, WalkingSurface::Forest) && frame.rem_euclid(FOREST_INTERVAL) == 0 {
                self.spawn(
                    EffectKind::ForestSprite,
                    actor.previous_position + Vec3::new(0.0, FOREST_HEIGHT, 0.0),
                    Vec3::ZERO,
                    0.0,
                    actor.heading,
                )?;
            } else if matches!(surface, WalkingSurface::Trail)
                && matches!(frame, FIRST_STEP_FRAME | SECOND_STEP_FRAME)
            {
                // The trail drifts backward, against the step (the original turns
                // the step by `0x800`).
                self.spawn(
                    EffectKind::DustTrail,
                    actor.previous_position,
                    Vec3::new(-displacement.x, 0.0, -displacement.y),
                    0.0,
                    actor.heading,
                )?;
            }
        }
        Ok(())
    }
}

/// Native model-local offsets of the side boosters, `(300, 400, -90)` and `(-300, 400, -90)`.
///
/// The bank lowers the outer booster's height: the right one by `max(bank, 0)`,
/// the left one by `max(-bank, 0)`.
const SIDE_BOOSTERS: [Vec3; 2] = [
    Vec3::new(300.0, 400.0, -90.0),
    Vec3::new(-300.0, 400.0, -90.0),
];
/// Native model-local offset of the rear booster, `(0, 300, -300)`.
const REAR_BOOSTER: Vec3 = Vec3::new(0.0, 300.0, -300.0);
/// Bank in native units times four above which a side booster shows its turning flame, `199`.
const BOOSTER_TURN: i32 = 199;
/// Least summed X and Z step per tick in world units at which the boosters fire, `100`.
const BOOSTER_SPEED: f32 = 100.0;

impl WorldEffects {
    /// Emits the upgraded Highwind's booster flames while it flies fast.
    ///
    /// Each tick the three boosters each emit a flame and a glow. The flame
    /// phase is the tick modulo 3 and the glow phase the tick modulo 6. A side
    /// booster on the outside of a turn sharper than [`BOOSTER_TURN`] shows the
    /// other side's flame.
    pub(super) fn boosters(
        &mut self,
        simulation: &WorldSimulation,
        highwind: &HighwindModel,
    ) -> Result<()> {
        let (Some(flight), Some(identity)) =
            (simulation.flight.as_ref(), simulation.controlled.as_ref())
        else {
            return Ok(());
        };
        if *highwind != HighwindModel::Alternate {
            return Ok(());
        }
        let Some(actor) = simulation.actors.get(identity) else {
            return Ok(());
        };
        if actor.model.as_ref() != Some(&WorldModel::Highwind) || actor.hidden {
            return Ok(());
        }
        let step = coordinates::displacement(
            &actor.previous_position,
            &actor.position,
            NearbyImage::Collision,
        );
        if step.x.abs() + step.y.abs() <= BOOSTER_SPEED {
            return Ok(());
        }
        let phase = (self.ticks % 3) as usize;
        let glow = (self.ticks % 6) as usize;
        let straight = [
            EffectKind::BoosterStraight0,
            EffectKind::BoosterStraight1,
            EffectKind::BoosterStraight2,
        ];
        let mirrored = [
            EffectKind::BoosterMirrored0,
            EffectKind::BoosterMirrored1,
            EffectKind::BoosterMirrored2,
        ];
        let rear = [
            EffectKind::BoosterRear0,
            EffectKind::BoosterRear1,
            EffectKind::BoosterRear2,
        ];
        let glows = [
            EffectKind::BoosterGlow0,
            EffectKind::BoosterGlow1,
            EffectKind::BoosterGlow2,
            EffectKind::BoosterGlow3,
            EffectKind::BoosterGlow4,
            EffectKind::BoosterGlow5,
        ];
        let bank = flight.bank;
        // The flames follow the model's yaw, which leads the heading by four times the bank.
        let pose = Quat::from_rotation_y(actor.heading + actor.display_angles.y);
        let right = SIDE_BOOSTERS[0] - Vec3::new(0.0, bank.max(0) as f32, 0.0);
        let left = SIDE_BOOSTERS[1] + Vec3::new(0.0, bank.min(0) as f32, 0.0);
        let right_flame = if bank * 4 > BOOSTER_TURN {
            &mirrored
        } else {
            &straight
        };
        let left_flame = if bank * 4 < -BOOSTER_TURN {
            &straight
        } else {
            &mirrored
        };
        for (offset, flames) in [
            (right, right_flame),
            (left, left_flame),
            (REAR_BOOSTER, &rear),
        ] {
            let position = actor.previous_position + pose * offset;
            if let (Some(flame), Some(glow)) = (flames.get(phase), glows.get(glow)) {
                self.spawn(*flame, position, Vec3::ZERO, 0.0, actor.heading)?;
                self.spawn(*glow, position, Vec3::ZERO, 0.0, actor.heading)?;
            }
        }
        Ok(())
    }
}
