//! Defines the two WEAPON1 effects that Ruby Weapon plays: its tentacles rise or sink.
//!
//! Enemy effects `0x96` ([`WEAPON1`](crate::enemy::weapon::weapon1::rise::WEAPON1)) and `0x97`
//! ([`WEAPON1_SINK`](crate::enemy::weapon::weapon1::sink::WEAPON1_SINK)) both work on the
//! original's actor slots 5 and 6 (mask `0x60`), the enemy formation slots 1 and 2, whatever the
//! action binds. Absent slots take no part.
//!
//! # Shared children
//!
//! | Child | Behavior |
//! | --- | --- |
//! | Smoke | `SMOKE_1` group `age` for ages `0..16`, camera-facing at a native ground point, uniform Q12 scale, moved 1000 native units toward the camera along the camera ray, full gray. |
//! | Tentacle | The `ENEMY012.DAT` joint meshes posed on a tentacle's live skeleton, with every vertex clamped to native Y `<= 0` (the ground), untextured, opaque and with their source colors. |
//! | Shake | Moves the scene along native Y by `-a` on even and `+a` on odd counters: `a` holds the amplitude, then falls as `amplitude * (0x1000 - i * 0x1000 / fall) >> 12` at fall counter `i`. |
//!
//! A ring emitter births smoke at radius `500 + r % 500` around its native
//! center at angle `r & 0xfff`, with scale `0x1800 + (r & 0xfff)`. A tentacle
//! births smoke at radius `300 + r % 500` around its placement, with scale
//! `0x1800 + (r & 0x7ff)`. Ground points have native Y 0.
//!
//! The scene moves through the battle view, so the camera moves the other
//! way: native scene Y `+a` is Bevy camera Y `+a * 0.01`.
//!
//! # Differences
//!
//! - The original keeps the emission budgets in globals that the two
//!   tentacles and the two ring emitters of a cast share. Their increments are
//!   whole births, so each tentacle and emitter births a fixed count per
//!   update; Lifestream counts per child (shared state between branches).
//! - Children update in callback slot order; Lifestream starts every child on
//!   its birth tick (slot order).
//! - On the update after its last update a tentacle child draws the joint
//!   meshes for actor index `-1`, which reads outside the actor records;
//!   Lifestream omits that draw (memory corruption).
//! - Random values come from the effect's visual stream in a different draw
//!   order (randomness details).

mod data;
mod rise;
mod sink;

pub(crate) use rise::WEAPON1;
pub(crate) use sink::WEAPON1_SINK;

use super::super::frames::{world_frame, SpriteDraw, WORLD};
use crate::native::{native, word};
use crate::random::{rand15, rand_mod};

use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, JointSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::EffectRecipient,
    recipe::{
        CameraLift, CameraRecipe, EffectOperation, JointAssetId, Shard, ShardPath, ShardPose,
        ShardRecipe, SpriteAssetId,
    },
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Identifies the `SMOKE_1` sprite bank.
const SMOKE: SpriteAssetId = SpriteAssetId(0);

/// Identifies the `ENEMY012.DAT` joint meshes.
const TENTACLE: JointAssetId = JointAssetId(0);

/// Lists the sprite groups of `SMOKE_1`; a smoke retires after the last group.
const SMOKE_GROUPS: usize = 16;

/// Lists the original actor indices of mask `0x60`.
const TENTACLES: [u16; 2] = [5, 6];

/// Native X/Z centers of the two ring emitters: `(0x9c4, 0xf254)` and `(0xf63c, 0xf254)` as signed words.
const RING_CENTERS: [IVec2; 2] = [IVec2::new(2500, -3500), IVec2::new(-2500, -3500)];

/// Declares the `SMOKE_1` bank of the effect folder.
const SMOKE_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    SMOKE.0,
    "ff7/data/battle/weapon/weapon1/smoke_1.s",
    SpriteTextures::Single("ff7/data/battle/weapon/weapon1/smoke_1.tex"),
    SpriteFrames::Range {
        start: 0,
        end: SMOKE_GROUPS,
    },
    EffectBlend::Additive,
));

/// Declares the `ENEMY012.DAT` joint meshes of the battle root.
const TENTACLE_ASSET: EffectAsset = EffectAsset::Joints(JointSource {
    asset: TENTACLE,
    container: "ff7/data/battle/enemy012.dat",
});

/// Holds a smoke sprite child at a native world point.
#[derive(Clone, Debug)]
struct Smoke {
    /// Native world point.
    point: IVec3,
    /// Q12 uniform scale.
    scale: i32,
    /// Draw count so far, which is also the next sprite group.
    age: usize,
}

/// Births a smoke at a random radius `min + r % 500` around a native X/Z center.
///
/// `mask` limits the random scale part above `0x1800`.
fn ring_smoke(random: &mut SmallRng, center: IVec2, min: i32, mask: i32) -> Smoke {
    let angle = rand15(random) & 0xfff;
    let radius = rand_mod(random, 500) + min;
    let x = center.x + (Trig::F64RoundMasked.sin(Angle(angle)).mul(radius));
    let z = center.y + (Trig::F64RoundMasked.cos(Angle(angle)).mul(radius));
    let scale = (rand15(random) & mask) + 0x1800;
    Smoke {
        point: IVec3::new(word(x), 0, word(z)),
        scale,
        age: 0,
    }
}

/// Draws every smoke once, advances it and drops the smoke after its last group.
fn draw_smoke(smoke: &mut Vec<Smoke>) -> Vec<EffectOperation> {
    let operations = smoke
        .iter()
        .map(|record| {
            SpriteDraw::facing(
                SMOKE,
                0,
                record.age,
                record.point,
                Q12(record.scale).to_f32(),
                1.0,
            )
            // The original moves the view-space point 1000 native units toward the eye.
            .operation_toward(-1000)
        })
        .collect();
    for record in smoke.iter_mut() {
        record.age += 1;
    }
    smoke.retain(|record| record.age < SMOKE_GROUPS);
    operations
}

/// Builds a scene shake that holds `amplitude` for `hold` counters and falls over `fall` counters.
fn shake(amplitude: i32, hold: u16, fall: u16) -> CameraRecipe {
    CameraRecipe::lift(
        (0..hold + fall).map(|counter| {
            let value = if counter < hold {
                amplitude
            } else {
                let step = i32::from(counter - hold);
                Q12(amplitude).mul(0x1000 - Q12::ratio(step, i32::from(fall)).0)
            };
            let value = if counter % 2 == 0 { -value } else { value };
            value as f32 * BATTLE_SCALE
        }),
        CameraLift::View,
    )
}

/// Returns the formation actors of mask `0x60` that the scene holds.
fn tentacles(formation: &[EffectRecipient]) -> Vec<&EffectRecipient> {
    formation
        .iter()
        .filter(|actor| TENTACLES.contains(&actor.identity))
        .collect()
}

/// Returns a tentacle's native placement X/Z.
fn ground(actor: &EffectRecipient) -> IVec2 {
    let point = native(actor.placement);
    IVec2::new(point.x, point.z)
}

/// Converts a native height to the Bevy base height of an actor.
fn height(native: i32) -> f32 {
    -(native as f32) * BATTLE_SCALE
}

/// Clamps every posed tentacle vertex to the ground: native Y `<= 0`.
#[derive(Debug)]
struct Ground;

/// Clamps the ground vertices of the tentacle meshes.
static GROUND: Ground = Ground;

impl ShardPath for Ground {
    fn start(&self, _shards: &mut [Shard], _random: &mut SmallRng) -> Result<()> {
        Ok(())
    }

    fn update(&self, shards: &mut [Shard], _age: u16) -> Result<IVec3> {
        for shard in shards {
            for corner in &mut shard.corners {
                // Native Y points down; a vertex below the ground moves onto it.
                if shard.centroid.y + corner.y > 0 {
                    corner.y = -shard.centroid.y;
                }
            }
        }
        Ok(IVec3::ZERO)
    }
}

/// Builds the tentacle meshes of an actor for `ticks` draws.
fn tentacle(actor: u16, ticks: u16) -> EffectOperation {
    EffectOperation::Shards(ShardRecipe {
        geometry: TENTACLE,
        texture: None,
        actor,
        ticks,
        pose: ShardPose::Live,
        mix: Vec3::ZERO,
        path: &GROUND,
    })
}
