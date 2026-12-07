//! Defines Big Brawl's eight strike placements and their smoke.
//!
//! [`BigBrawl`] runs a single timeline. At each of eight hit ages it moves the
//! acting actor's base placement to a random side of the next result
//! occurrence's actor, facing it, and reveals that occurrence. Smoke rises at
//! the acting actor and around the recipients' center. The actor stream owns
//! the strike motions; its formation restore at motion update 83, after the
//! effect ends, returns the acting actor to its formation position.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Samples the acting actor's pose and every occurrence's base position. |
//! | 31, 35, 41, 46, 52, 57, 63, 68 | Hit n: moves the acting actor's base placement to native Y 0 at the occurrence's extent plus 1500 native units from the occurrence's base position, reveals occurrence n and plays sound `0x15a`. |
//! | 31..=70 | Births two `KEMURI` puffs at the acting actor and two around the recipients' center per frame. |
//! | 80 | Ends the effect. |
//!
//! # Differences from the original
//!
//! - The original hit cursor is not reset between casts, so a repeated cast
//!   can skip the hits. Lifestream plays all eight hits on every cast.

use crate::native::{native, velocity_vec, world};
use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, EffectSource, Flow},
    recipe::{
        ActorPlacement, AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe,
        SpriteScale, StageSelection, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::ops::Range;

/// Declares the smoke bank and the dispatch entry.
pub(crate) static BIG_BRAWL: EffectScript = EffectScript {
    name: "big_brawl",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/limit3/ranntou/kemuri.s",
        SpriteTextures::Single("ff7/data/battle/kemuri.tex"),
        SpriteFrames::Range { start: 0, end: 12 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&BIG_BRAWL_START),
};

/// Supplies the state cloned at each Big Brawl invocation.
static BIG_BRAWL_START: BigBrawl = BigBrawl {
    origin: None,
    recipients: Vec::new(),
    placement: None,
};

/// Places the acting actor for each hit and births the smoke.
///
/// Action bindings must supply at least one result occurrence with a checked attachment.
#[derive(Clone)]
struct BigBrawl {
    /// Acting actor's pose at age 0.
    origin: Option<EffectSource>,
    /// Occurrence actors' base placements and extents at age 0, in occurrence order.
    recipients: Vec<(Vec3, f32)>,
    /// Ground position of the latest hit placement in Bevy world units.
    placement: Option<Vec3>,
}

/// Lists the hit ages; hit n reveals occurrence n.
const HITS: [u32; 8] = [31, 35, 41, 46, 52, 57, 63, 68];

/// Defines the smoke birth ages.
const SMOKE_AGES: Range<u32> = 31..71;

/// Defines the age that ends the effect.
const END_AGE: u32 = 80;

/// Identifies the ground point below the acting actor's base position captured at age 0.
const ORIGIN: usize = 0;

/// Defines the hit distance beyond the occurrence's extent in native units.
const HIT_DISTANCE: i32 = 1500;

/// Returns a smoke puff at world offset `offset` from `anchor`.
///
/// The puff moves with native planar speed `speed` in a random direction and
/// rises by `0..=99` native units per frame. Native Q12 scale 0x4000 is 4.0.
fn smoke(
    context: &mut EffectContext,
    anchor: EffectAnchor,
    offset: Vec3,
    speed: f32,
) -> Result<()> {
    let angle = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
    let rise = context.random.random_range(0..100) as f32;
    // Native velocity per frame is (speed sin, -(random % 100), speed cos).
    let velocity = velocity_vec(Vec3::new(speed * angle.sin(), -rise, speed * angle.cos()));
    context
        .branch(None, 0)
        .start(EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                anchor: anchor.unshifted(),
                scale: SpriteScale::uniform(4.0),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: offset },
                velocity: VectorSpread::Fixed { value: velocity },
            },
            ..ParticleRecipe::DEFAULT
        }))
}

impl EffectBehavior for BigBrawl {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.origin = context.source.clone();
            self.recipients = context
                .recipient_points
                .iter()
                .map(|recipient| {
                    recipient
                        .as_ref()
                        .map(|recipient| (recipient.placement, recipient.extent))
                        .context("big brawl requires each occurrence's attachment")
                })
                .collect::<Result<_>>()?;
            context
                .branch(None, 0)
                .start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(ORIGIN),
                    anchor: EffectAnchor::source(PointSelection::Placement).ground(),
                })?;
        }
        if let Some(hit) = HITS.iter().position(|hit| *hit == age) {
            if let Some((target, extent)) = self.recipients.get(hit).cloned() {
                let angle = context.random.random_range(0..0x1000);
                // The native position is the occurrence's X/Z plus the truncated Q12
                // sine and cosine times extent + 1500, at native Y 0. Native (x, z)
                // converts to Bevy (x, -z) at the battle scale.
                let radius = (extent / BATTLE_SCALE).round() as i32 + HIT_DISTANCE;
                let radians = Angle(angle).radians();
                let sin = Q12::from_f32_trunc(radians.sin()).0;
                let cos = Q12::from_f32_trunc(radians.cos()).0;
                let center = native(target);
                let x = center.x + Q12(sin).mul(radius);
                let z = center.z + Q12(cos).mul(radius);
                let position = world(IVec3::new(x, 0, z));
                self.placement = Some(position);
                let mut branch = context.branch(Some(hit), 0);
                // The native yaw is the angle with zero pitch and roll; a native yaw is a
                // Bevy yaw in the opposite direction, which faces the occurrence.
                branch.start(EffectOperation::PlaceActors(ActorPlacement {
                    selection: StageSelection::Source,
                    translation: position,
                    rotation: Quat::from_rotation_y(-radians),
                }))?;
                branch.start(EffectOperation::RevealRecipient)?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x15a,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )))?;
            }
        }
        if SMOKE_AGES.contains(&age) {
            if let (Some(origin), Some(placement)) = (self.origin.clone(), self.placement) {
                let offset = placement - origin.placement * Vec3::new(1.0, 0.0, 1.0);
                for _ in 0..2 {
                    smoke(context, EffectAnchor::saved(ORIGIN), offset, 200.0)?;
                }
            }
            for _ in 0..2 {
                let angle = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
                let radius = context.random.random_range(0..4000) as f32 * BATTLE_SCALE;
                // Native offset (sin, 0, cos) * radius converts to Bevy (sin, 0, -cos) * radius.
                let offset = Vec3::new(angle.sin(), 0.0, -angle.cos()) * radius;
                smoke(context, EffectAnchor::INVOCATION.ground(), offset, 100.0)?;
            }
        }
        Ok(Flow::until(age >= END_AGE))
    }
}
