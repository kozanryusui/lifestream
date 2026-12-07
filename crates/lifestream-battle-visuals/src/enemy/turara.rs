//! Defines TURARA's falling icicles, ground ring, bursts and crystals at each recipient.
//!
//! Enemy effect `0x4e` and Toy Box variant 1 (limit effect `0x47`) play this
//! effect. [`Turara`] tints the arena blue and runs a branch for each result
//! recipient, starting four ticks apart. Every position is relative to the
//! ground point below the recipient's first attachment, captured when the
//! part starts.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Starts five icicles on a native radius of 500 about the recipient. |
//! | 10 | Starts the expanding `WA` ground ring. |
//! | 10..=13 | Starts two `BAKU1` bursts and a `CRY1` and a `CRY2` crystal per tick. |
//! | 30 | Reveals the recipient's result. |
//! | 45 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Arena tint
//!
//! The root plays sound `0x16e` at the acting enemy and modulates the arena by
//! the stage color `(0, 0, 0x40)`. The stage fade rises toward Q12 `0x1000` over
//! ten ticks. A guard then waits until the other primary work of the effect
//! has ended: one tick after the last branch ends, the fade falls back to zero
//! over ten ticks.
//!
//! # Parts
//!
//! - Icicles: icicle `i` starts at native angle `a + i * (720 + random % 200)`,
//!   where `a` is random in `0..0x1000`, with absolute native Y
//!   `-3000 - random % 2000` and a random `TURARA1..3` mesh. The Euler angles
//!   are `(pitch, angle, 0)` with pitch zero. While the native Y is below 100,
//!   the Y velocity, starting at 100, gains 50 before each step, so the icicle
//!   can stop below the ground. After that the pitch turns by 64 per tick. The
//!   color control is 128 through age 16 and `(25 - age) * 16` on ages 17..=24.
//! - Ring: the untextured `WA` mesh at native height zero with Q12 scale
//!   `age * 2000` and fade control `age * 0x111`, mixing toward black, for 15
//!   ticks.
//! - Bursts: a random native angle gives a horizontal velocity of 100. A
//!   burst starts four steps from the recipient at height zero, moves up by
//!   `random % 100` per tick and plays the sixteen `BAKU1` groups at Q12 scale
//!   `0x2000`.
//! - Crystals: the same horizontal motion with an initial native Y velocity
//!   of `-300 - random % 200` that gains 40 before each step. They draw for 20
//!   ticks at Q12 scale `0x1000`, turn in the camera plane by native `256` per
//!   tick and fade from RGB 128 at age 12 to 16 at age 19.
//!
//! # Packed color
//!
//! The ground ring sets a black [packed color](crate#packed-color) before it
//! draws, so the icicle control darkens the icicles.
//!
//! # Differences
//!
//! - The original guard counts every task in the battle's primary effect pool,
//!   so unrelated work in that pool can delay the fade-out. Here the fade-out
//!   follows the effect's own branches. Category: shared-buffer side effects
//!   between casts.

use crate::native::world_vec;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointSelection, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteRotation, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, sync::Arc};

/// Declares TURARA's meshes, sprite banks and dispatch entry.
pub(crate) static TURARA: EffectScript = EffectScript {
    name: "turara",
    assets: &[
        mesh(0, "ff7/data/battle/turara1.rsd"),
        mesh(1, "ff7/data/battle/turara2.rsd"),
        mesh(2, "ff7/data/battle/turara3.rsd"),
        mesh(RING.0, "ff7/data/battle/special/turara/wa.rsd"),
        EffectAsset::Sprite(SpriteSource {
            palette: BURST_PALETTE,
            ..SpriteSource::new(
                BURST.0,
                "ff7/data/battle/special/turara/baku1.s",
                SpriteTextures::Single("ff7/data/battle/tsurar03.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Additive,
            )
        }),
        crystal(CRYSTALS[0].0, "ff7/data/battle/cry1.s"),
        crystal(CRYSTALS[1].0, "ff7/data/battle/cry2.s"),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Supplies the stateless behavior cloned at each start.
static TEMPLATE: Turara = Turara;

/// Declares a mesh with the native descriptor multiplier 25.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a single-group crystal bank of `tsurar01.tex`.
const fn crystal(asset: usize, table: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: CRYSTAL_PALETTE,
        ..SpriteSource::new(
            asset,
            table,
            SpriteTextures::Single("ff7/data/battle/tsurar01.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )
    })
}

/// Plays the arena tint and recipient-spaced icicles, rings, bursts, crystals and result reveals.
#[derive(Clone, Copy)]
struct Turara;

/// Identifies the `WA` ground ring; the three icicle meshes use identities `0..3`.
const RING: MeshAssetId = MeshAssetId(3);

/// Identifies the `BAKU1` burst bank.
const BURST: SpriteAssetId = SpriteAssetId(0);

/// Identifies the `CRY1` and `CRY2` crystal banks.
const CRYSTALS: [SpriteAssetId; 2] = [SpriteAssetId(1), SpriteAssetId(2)];

/// Selects the burst palette row: packed palette row 482 minus the palette origin 480.
const BURST_PALETTE: u8 = 2;

/// Selects the crystal palette row: packed palette row 481 minus the palette origin 480.
const CRYSTAL_PALETTE: u8 = 1;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 45;

/// Defines the branch age that starts the ring and the first bursts and crystals.
const RING_AGE: u32 = 10;

/// Defines the branch age that reveals the recipient's result.
const REVEAL_AGE: u32 = 30;

/// Defines the number of icicles in a branch.
const ICICLES: usize = 5;

/// Defines the icicle lifetime in ticks.
const ICICLE_TICKS: i32 = 25;

/// Defines the ring lifetime in ticks.
const RING_TICKS: i32 = 15;

/// Defines the burst lifetime: the sixteen `BAKU1` groups.
const BURST_TICKS: usize = 16;

/// Defines the crystal lifetime in ticks.
const CRYSTAL_TICKS: u16 = 20;

/// Defines the duration of each stage fade ramp in ticks.
const FADE_TICKS: u32 = 10;

/// Selects the ground point below the recipient's first attachment.
fn ground() -> EffectAnchor {
    EffectAnchor::recipient(PointSelection::Attachment(0))
        .ground()
        .unshifted()
}

/// Returns `(cos, sin)` of a native angle times `radius`, as `(trig_q12 * radius) >> 12`.
fn circle(angle: i32, radius: i32) -> (i32, i32) {
    let radians = Angle(angle).radians();
    let cos = Q12::from_f32_round(radians.cos()).0;
    let sin = Q12::from_f32_round(radians.sin()).0;
    (Q12(cos).mul(radius), Q12(sin).mul(radius))
}

/// Builds the five icicles of a branch from the invocation's visual randomness.
fn icicles(random: &mut SmallRng) -> Vec<EffectOperation> {
    let mut angle = random.random_range(0..0x1000);
    let mut operations = Vec::with_capacity(ICICLES);
    for _ in 0..ICICLES {
        let (x, z) = circle(angle, 500);
        let height = -3000 - random.random_range(0..2000);
        let variant = random.random_range(0..3_usize);
        operations.push(icicle(
            variant,
            Vec3::new(x as f32, 0.0, z as f32),
            height,
            angle,
        ));
        angle += 720 + random.random_range(0..200);
    }
    operations
}

/// Builds icicle mesh `variant` at native X/Z `offset`, absolute native `height` and native yaw `yaw`.
fn icicle(variant: usize, offset: Vec3, mut height: i32, yaw: i32) -> EffectOperation {
    let mut velocity = 100;
    let mut pitch = 0;
    let mut samples = Vec::with_capacity(ICICLE_TICKS as usize);
    for age in 0..ICICLE_TICKS {
        let control = if age < 17 {
            128
        } else {
            (ICICLE_TICKS - age) * 16
        };
        samples.push(MeshSample {
            transform: Transform {
                translation: world_vec(offset + Vec3::new(0.0, height as f32, 0.0)),
                rotation: euler_yxz(IVec3::new(pitch, yaw, 0)),
                ..Transform::IDENTITY
            },
            display_mix: color::keep(color::modulation(control)),
            ..MeshSample::IDENTITY
        });
        // The velocity grows before the step; contact does not clamp the height.
        if height < 100 {
            velocity += 50;
            height += velocity;
        } else {
            pitch += 64;
        }
    }
    EffectOperation::Mesh(MeshRecipe {
        anchor: ground(),
        mesh: MeshAssetId(variant),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the expanding ground ring.
fn ring() -> EffectOperation {
    let samples = (0..RING_TICKS)
        .map(|age| {
            // Fade control f = age * 0x111 keeps 255 - (f >> 4) of the colors.
            MeshSample {
                transform: Transform::from_scale(Vec3::splat(Q12(age * 2000).to_f32())),
                display_mix: color::keep(color::inverse_level(age * 0x111)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        anchor: ground(),
        mesh: RING,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a burst from the invocation's visual randomness.
fn burst(random: &mut SmallRng) -> EffectOperation {
    let (x, z) = circle(random.random_range(0..0x1000), 100);
    let velocity = Vec3::new(
        x as f32,
        -(random.random_range(0..100_i32) as f32),
        z as f32,
    );
    let path = (0..BURST_TICKS)
        .map(|step| world_vec(velocity * step as f32))
        .collect::<Vec<_>>();
    particle(
        SpriteRecipe {
            anchor: ground(),
            assets: SpriteChoice::Fixed(BURST),
            palettes: SpriteChoice::Fixed(BURST_PALETTE),
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            ..SpriteRecipe::DEFAULT
        },
        velocity,
        path.into(),
    )
}

/// Builds crystal `index` from the invocation's visual randomness.
fn crystal_sprite(index: usize, random: &mut SmallRng) -> EffectOperation {
    let (x, z) = circle(random.random_range(0..0x1000), 100);
    let mut velocity = Vec3::new(
        x as f32,
        (-300 - random.random_range(0..200)) as f32,
        z as f32,
    );
    let start = velocity;
    let mut position = Vec3::ZERO;
    let mut path = Vec::with_capacity(usize::from(CRYSTAL_TICKS));
    for _ in 0..CRYSTAL_TICKS {
        path.push(world_vec(position));
        // The fall speed grows before the step.
        velocity.y += 40.0;
        position += velocity;
    }
    particle(
        SpriteRecipe {
            anchor: ground(),
            assets: SpriteChoice::Fixed(CRYSTALS[index]),
            palettes: SpriteChoice::Fixed(CRYSTAL_PALETTE),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: CRYSTAL_TICKS,
            },
            // RGB (20 - age) * 16 of 128 falls linearly from 128 at age 12 to 16 at age 19.
            color: SpriteColor::Fade {
                from: Vec4::ONE,
                to: Vec3::splat(color::modulation(16)).extend(1.0),
                start: 12,
                end: 19,
            },
            // Native camera Z turns by 256 of 0x1000 per 15 Hz tick; native Z
            // points away from the viewer, so the Bevy roll is negative.
            rotation: SpriteRotation {
                phase: SpriteAngle::Fixed { angle: 0.0 },
                speed: -256.0 * Angle::RADIANS_PER_UNIT * 15.0,
            },
            ..SpriteRecipe::DEFAULT
        },
        start,
        path.into(),
    )
}

/// Builds a particle of `sprite` four native `velocity` steps from the ground point, moving along `path`.
fn particle(sprite: SpriteRecipe, velocity: Vec3, path: Arc<[Vec3]>) -> EffectOperation {
    let horizontal = Vec3::new(velocity.x, 0.0, velocity.z) * 4.0;
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world_vec(horizontal),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path),
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Turara {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let recipients = context.recipients.max(1) as i64;
            // The last branch ends 4 * (recipients - 1) + 45 ticks after birth;
            // the guard sees that on the next tick.
            let guard = 4 * (recipients - 1) + i64::from(BRANCH_TICKS);
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x16e,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(
                            0x1000,
                            FADE_TICKS,
                            guard as u32,
                            FADE_TICKS,
                            RampTop::Reached,
                        )
                        .weights(guard as u32 + FADE_TICKS + 1),
                    ),
                    color: color::flat_rgb(IVec3::new(0, 0, 0x40)),
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            if age == 0 {
                operations.extend(icicles(&mut context.random));
            }
            if age == RING_AGE {
                operations.push(ring());
            }
            if (RING_AGE..RING_AGE + 4).contains(&age) {
                for _ in 0..2 {
                    operations.push(burst(&mut context.random));
                }
                for index in 0..CRYSTALS.len() {
                    operations.push(crystal_sprite(index, &mut context.random));
                }
            }
            if age == REVEAL_AGE {
                operations.push(EffectOperation::RevealRecipient);
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
