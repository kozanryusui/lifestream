//! Defines enemy effect `0x97`: Ruby Weapon's tentacles sink into the ground.
//!
//! [`SinkOwner`] is the original's owner callback. It simulates the smoke and
//! drives the tentacles of actor slots 5 and 6 itself; the joint meshes,
//! actor writes and shake run as engine operations.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Shakes the scene with amplitude 20 for 30 counters, falling over 10. Starts the two ring emitters and the tentacle children. Plays sound `0x278`. |
//! | 0..=39 | Each ring emitter births a smoke per age around its center. |
//! | 46 | The owner retires; the last smoke draws through age 54. |
//!
//! # Tentacle children
//!
//! | Child age | Operations |
//! | --- | --- |
//! | 0 | Hides the tentacle's own meshes until an actor stream instruction shows them again. Starts its 30 joint mesh draws. |
//! | 1..=29 | Lowers the tentacle by native Y `0xa6` and births a smoke at its placement. |
//!
//! The 29 steps sink the tentacle by `29 * 0xa6 = 4814` native units. The
//! original does not restore the height or the hidden meshes; the next rise
//! (enemy effect `0x96`) shows and raises the tentacles again. Lifestream
//! keeps both as persistent actor state for the same reason.

use super::{
    draw_smoke, ground, height, native, ring_smoke, shake, tentacle, tentacles, world_frame, Smoke,
    RING_CENTERS, SMOKE_ASSET, TENTACLE_ASSET,
};

use lifestream_battle::authoring::{
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{ActorHeight, ActorSuppression, EffectOperation, SoundRecipe, StageSelection},
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;

const SINK_SOUND: u16 = 0x278;

/// Declares the smoke bank, the joint meshes and the dispatch entry.
pub(crate) static WEAPON1_SINK: EffectScript = EffectScript {
    name: "weapon1_sink",
    assets: &[SMOKE_ASSET, TENTACLE_ASSET],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Supplies the initial owner state.
static TEMPLATE: SinkOwner = SinkOwner {
    tentacles: Vec::new(),
    smoke: Vec::new(),
};

/// Native height step per tentacle update.
const SINK_STEP: i32 = 0xa6;

/// Last tentacle child age that moves the tentacle and births smoke.
const SINK_LAST: u32 = 29;

/// Tentacle joint mesh draws: child ages 0..=29.
const TENTACLE_DRAWS: u16 = 30;

/// Ring emitter updates: ages 0..=39.
const EMITTER_UPDATES: u32 = 40;

/// Owner age that ends the owner.
const RETIRE_AGE: u32 = 46;

/// Holds a sinking tentacle child.
#[derive(Clone, Copy, Debug)]
struct Sinking {
    /// Original actor index.
    actor: u16,
    /// Native base height, tracked from the actor's placement at child age 0.
    height: i32,
    /// Native placement X/Z at child age 0.
    ground: IVec2,
}

/// Runs the sink owner, its emitters, tentacle children and smoke.
#[derive(Clone, Debug)]
struct SinkOwner {
    /// Tentacle children started at age 0.
    tentacles: Vec<Sinking>,
    /// Smoke children in creation order.
    smoke: Vec<Smoke>,
}

impl EffectBehavior for SinkOwner {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            operations.push(world_frame());
            operations.push(EffectOperation::Camera(shake(20, 30, 10)));
            operations.push(EffectOperation::sound(SoundRecipe::center(SINK_SOUND)));
            self.tentacles = tentacles(context.formation)
                .into_iter()
                .map(|actor| Sinking {
                    actor: actor.identity,
                    height: native(actor.placement).y,
                    ground: ground(actor),
                })
                .collect();
        }
        if age < EMITTER_UPDATES {
            for center in RING_CENTERS {
                self.smoke
                    .push(ring_smoke(&mut context.random, center, 500, 0xfff));
            }
        }
        for child in &mut self.tentacles {
            let selection = StageSelection::Index(child.actor);
            match age {
                0 => {
                    operations.push(EffectOperation::SuppressActors(ActorSuppression {
                        selection,
                        suppressed: true,
                    }));
                    operations.push(tentacle(child.actor, TENTACLE_DRAWS));
                }
                1..=SINK_LAST => {
                    // Native Y points down, so a larger Y lowers the tentacle.
                    child.height += SINK_STEP;
                    operations.push(EffectOperation::LiftActors(ActorHeight {
                        selection,
                        height: height(child.height),
                    }));
                    self.smoke
                        .push(ring_smoke(&mut context.random, child.ground, 300, 0x7ff));
                }
                _ => {}
            }
        }
        operations.extend(draw_smoke(&mut self.smoke));
        if age == RETIRE_AGE {
            for index in 0..context.recipients {
                context
                    .branch(Some(index), 0)
                    .start(EffectOperation::ReleaseRecipient)?;
            }
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        Ok(Flow::until(age >= RETIRE_AGE && self.smoke.is_empty()))
    }
}
