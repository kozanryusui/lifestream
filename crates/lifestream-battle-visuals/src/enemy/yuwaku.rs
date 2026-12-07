//! Defines YUWAKU's floating heart that flies from the acting enemy to each recipient.
//!
//! [`Yuwaku`] runs a branch for each result recipient, starting four ticks
//! apart, and tints the arena purple while the branches play.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=19 | The heart flies from the acting enemy toward the recipient at native height `-1600`; each tick spawns two sparkles that bob up and down. |
//! | 20..=39 | The heart sinks by 40 native units and shrinks by Q12 `200` per tick; each tick spawns two sparkles on its rim that fall. |
//! | 40 | Spawns sixteen hit sprites that burst from the recipient and reveals the recipient's result. |
//! | 60 | Ends the branch; the root returns after the last branch ends. |
//!
//! The root plays sound `0x7d` and fades the arena toward RGB
//! `(0x40, 0x20, 0x60)` over ten ticks; the tint fades out over the last ten
//! ticks of the last branch.
//!
//! # Heart
//!
//! The heart draws the untextured `SOTO` shell at Q12 scale
//! `(scale * 18) >> 3` and one of seven `HARTO` meshes, `HARTO` and
//! `HARTO1..6` cycled by `age % 7`, at Q12 scale `scale`; the scale starts at
//! `0x1000`. Native Euler angles are `(-1024, spin, 0)`. During the flight the
//! position moves by a truncated twentieth of the native X/Z distance per tick,
//! the spin by `128` and a sway phase by one; the drawn X adds
//! `sin(trunc(phase * 4096 / 20)) >> 2` native units. After the flight
//! the spin turns by `512` per tick.
//!
//! # Sparkles and hits
//!
//! - Flight sparkles: a random `KIRA2..5` bank at `±200` native units about
//!   the heart, Q12 scale `0x2000`, two passes through the six groups. A
//!   random phase advances by one per tick and the native Y moves by
//!   `sin(phase * 512) * 50 >> 12`.
//! - Sinking sparkles: a random `KIRA2..5` bank at a random angle `a` with the
//!   native offset `(sin(a), 0, cos(a)) * scale / 12` and `±100` in Y, falling
//!   180 native units per tick through the six groups.
//! - Hits: hit `i` moves by native `(0, 0, 80)` turned by Euler
//!   `(i * 256, random, 0)`, starts four steps beyond the recipient point and
//!   loses a truncated eighth of its speed per tick. They draw at gray 64,
//!   where 128 is the unmodified texture color.
//!
//! A sparkle born after a heart update draws on the same tick, at the updated
//! heart position.

use crate::native::{cos_scaled_floor, sin_scaled_floor, velocity, world_vec};
use crate::random::rand15;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    color,
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares YUWAKU's meshes, sprite banks and dispatch entry.
pub(crate) static YUWAKU: EffectScript = EffectScript {
    name: "yuwaku",
    assets: &[
        mesh(0, "ff7/data/battle/special/yuwaku/soto.rsd"),
        mesh(1, "ff7/data/battle/harto.rsd"),
        mesh(2, "ff7/data/battle/harto1.rsd"),
        mesh(3, "ff7/data/battle/harto2.rsd"),
        mesh(4, "ff7/data/battle/harto3.rsd"),
        mesh(5, "ff7/data/battle/harto4.rsd"),
        mesh(6, "ff7/data/battle/harto5.rsd"),
        mesh(7, "ff7/data/battle/harto6.rsd"),
        sparkle(0, "ff7/data/battle/special/yuwaku/kira2.s"),
        sparkle(1, "ff7/data/battle/kira3.s"),
        sparkle(2, "ff7/data/battle/kira4.s"),
        sparkle(3, "ff7/data/battle/kira5.s"),
        EffectAsset::Sprite(SpriteSource {
            palette: HIT_PALETTE,
            ..SpriteSource::new(
                HIT.0,
                "ff7/data/battle/special/yuwaku/hit1.s",
                SpriteTextures::Single("ff7/data/battle/yuwaku02.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Yuwaku = Yuwaku {
    flights: Vec::new(),
};

/// Declares a heart mesh with the native descriptor multiplier 25.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares sparkle bank `index` of `yuwaku03.tex`; its packed palette rows
/// `483 + index` minus the palette origin 480 give row `3 + index`.
const fn sparkle(index: usize, table: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: 3 + index as u8,
        ..SpriteSource::new(
            index,
            table,
            SpriteTextures::Single("ff7/data/battle/yuwaku03.tex"),
            SpriteFrames::Range { start: 0, end: 6 },
            EffectBlend::Additive,
        )
    })
}

/// Plays recipient-spaced hearts, sparkles, hits and result reveals.
#[derive(Clone)]
struct Yuwaku {
    /// Heart states of the started branches before each tick, keyed by recipient index.
    flights: Vec<(usize, Vec<Heart>)>,
}

/// Holds a heart state in native units relative to the ground point below the acting enemy.
#[derive(Clone)]
struct Heart {
    /// Native base position without the sway offset.
    base: Vec3,
    /// Sway phase in ticks.
    phase: i32,
    /// Native Y spin angle.
    spin: i32,
    /// Q12 scale.
    scale: i32,
}

/// Identifies the hit bank; the four sparkle banks use identities `0..4`.
const HIT: SpriteAssetId = SpriteAssetId(4);

/// Selects the hit palette row: packed palette rows 481 minus the palette origin 480.
const HIT_PALETTE: u8 = 1;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the heart's flight duration in ticks.
const FLIGHT_TICKS: u32 = 20;

/// Defines the heart's lifetime in ticks.
const HEART_TICKS: u32 = 40;

/// Defines the number of `HARTO` meshes cycled by age.
const HEARTS: u32 = 7;

/// Defines the flight sparkle lifetime: two passes through six groups.
const BOB_TICKS: usize = 12;

/// Defines the number of hit sprites.
const HITS: i32 = 16;

/// Defines the hit sprite lifetime: the sixteen `HIT1` groups.
const HIT_TICKS: usize = 16;

/// Defines the branch age that starts the hits and reveals the result.
const HIT_AGE: u32 = 40;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 60;

/// Defines the arena tint fade duration in ticks.
const FADE_TICKS: u32 = 10;

/// Selects the ground point below the acting enemy's first attachment.
fn ground() -> EffectAnchor {
    EffectAnchor::source(PointSelection::Attachment(0))
        .ground()
        .unshifted()
}

impl EffectBehavior for Yuwaku {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let recipients = context.recipients.max(1) as u32;
            // The last branch starts 4 * (recipients - 1) ticks after the first.
            let ticks = 4 * (recipients - 1) + BRANCH_TICKS;
            let samples = (0..ticks)
                .map(|tick| {
                    let rise = tick.min(FADE_TICKS) as f32 / FADE_TICKS as f32;
                    let fall = (ticks - tick).min(FADE_TICKS) as f32 / FADE_TICKS as f32;
                    rise.min(fall)
                })
                .collect::<Vec<_>>();
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x7d,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: color::flat_rgb(IVec3::new(0x40, 0x20, 0x60)),
                },
                target: ArenaTarget::Mix,
            })?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context.source.as_ref().map(|source| source.position);
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    // Bevy world X/Z convert to native (x, -z) / 0.01.
                    let difference = (target - source) / BATTLE_SCALE;
                    let step = Vec3::new(
                        (difference.x / 20.0).trunc(),
                        0.0,
                        (-difference.z / 20.0).trunc(),
                    );
                    self.flights.push((recipient, hearts(step)));
                }
            }
            let Some(hearts) = self
                .flights
                .iter()
                .find(|(owner, _)| *owner == recipient)
                .map(|(_, hearts)| hearts.clone())
            else {
                continue;
            };
            let mut operations = Vec::new();
            if age == 0 {
                for index in 0..=HEARTS {
                    operations.push(EffectOperation::Mesh(MeshRecipe {
                        anchor: ground(),
                        mesh: MeshAssetId(index as usize),
                        animation: MeshAnimation::Samples(poses(&hearts, index)),
                        ..MeshRecipe::DEFAULT
                    }));
                }
            }
            // Births use the state after this tick's heart update.
            if let Some(heart) = hearts.get(age as usize + 1) {
                for _ in 0..2 {
                    let bank = context.random.random_range(0..4_usize);
                    operations.push(if age < FLIGHT_TICKS {
                        bob(heart, bank, rand15(&mut context.random))
                    } else {
                        fall(heart, bank, context.random.random_range(0..4096) as f32)
                    });
                }
            }
            if age == HIT_AGE {
                for index in 0..HITS {
                    let yaw = rand15(&mut context.random) as f32 * Angle::RADIANS_PER_UNIT;
                    operations.push(hit(index, yaw));
                }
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

/// Returns the heart states before each of its ticks and after the last, for a native X/Z `step`.
fn hearts(step: Vec3) -> Vec<Heart> {
    let mut heart = Heart {
        base: Vec3::new(0.0, -1600.0, 0.0),
        phase: 0,
        spin: 0,
        scale: 0x1000,
    };
    let mut states = Vec::with_capacity(HEART_TICKS as usize + 1);
    states.push(heart.clone());
    for tick in 0..HEART_TICKS {
        if tick < FLIGHT_TICKS {
            heart.base += step;
            heart.phase += 1;
            heart.spin += 128;
        } else {
            heart.base.y += 40.0;
            heart.scale -= 200;
            heart.spin += 512;
        }
        states.push(heart.clone());
    }
    states
}

/// Returns the poses of heart mesh `index` in Bevy world units relative to the ground point.
///
/// Index zero is the `SOTO` shell; index `n` in `1..=7` shows only on ages with `age % 7 == n - 1`.
fn poses(hearts: &[Heart], index: u32) -> Arc<[MeshSample]> {
    hearts
        .iter()
        .take(HEART_TICKS as usize)
        .enumerate()
        .map(|(age, heart)| {
            let sway = sin_scaled_floor(Q12::ratio(heart.phase, 20).0 as f32, 4096.0) / 4.0;
            let scale = if index == 0 {
                (heart.scale * 18) >> 3
            } else {
                heart.scale
            };
            let shown = index == 0 || age as u32 % HEARTS == index - 1;
            MeshSample {
                transform: Transform {
                    translation: world_vec(heart.base + Vec3::new(sway.floor(), 0.0, 0.0)),
                    rotation: euler_yxz(IVec3::new(-1024, heart.spin, 0)),
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                display_mix: if shown { Vec4::ZERO } else { Vec4::W },
                ..MeshSample::IDENTITY
            }
        })
        .collect()
}

/// Builds a flight sparkle of sparkle `bank` near `heart` with the random sway `phase`.
fn bob(heart: &Heart, bank: usize, mut phase: i32) -> EffectOperation {
    let mut y = 0.0;
    let mut path = Vec::with_capacity(BOB_TICKS);
    for _ in 0..BOB_TICKS {
        path.push(world_vec(Vec3::new(0.0, y, 0.0)));
        phase += 1;
        y += sin_scaled_floor((phase * 512) as f32, 50.0);
    }
    let center = world_vec(heart.base);
    // Native offsets [-200, 199] per axis become world units at 0.01, with Y and Z negated.
    sparkle_burst(
        bank,
        SpritePlayback::Cycle {
            ticks: BOB_TICKS as u16,
        },
        VectorSpread::BoxRange {
            min: center + Vec3::new(-2.0, -1.99, -1.99),
            max: center + Vec3::new(1.99, 2.0, 2.0),
        },
        VectorSpread::Fixed { value: Vec3::ZERO },
        ParticleIntegrator::Path(path.into()),
    )
}

/// Builds a sinking sparkle of sparkle `bank` on the rim of `heart` at native angle `angle`.
fn fall(heart: &Heart, bank: usize, angle: f32) -> EffectOperation {
    let radius = heart.scale as f32 / 12.0;
    let offset = Vec3::new(
        sin_scaled_floor(angle, radius),
        0.0,
        cos_scaled_floor(angle, radius),
    );
    let center = world_vec(heart.base + offset);
    sparkle_burst(
        bank,
        SpritePlayback::Bank,
        // Native Y offsets [-100, 99] become world units at 0.01, negated.
        VectorSpread::BoxRange {
            min: center + Vec3::new(0.0, -0.99, 0.0),
            max: center + Vec3::new(0.0, 1.0, 0.0),
        },
        // Native Y +180 per tick falls.
        VectorSpread::Fixed {
            value: velocity(IVec3::new(0, 180, 0)),
        },
        ParticleIntegrator::Analytic,
    )
}

/// Builds a sparkle of sparkle `bank` at Q12 scale `0x2000` from the ground point below the acting enemy.
fn sparkle_burst(
    bank: usize,
    playback: SpritePlayback,
    position: VectorSpread,
    velocity: VectorSpread,
    integrator: ParticleIntegrator,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: ground(),
            assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
            palettes: SpriteChoice::Fixed(3 + bank as u8),
            playback,
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent { position, velocity },
        integrator,
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds hit `index` with the random native yaw `yaw` in radians.
fn hit(index: i32, yaw: f32) -> EffectOperation {
    let pitch = Angle(index * 256).radians();
    // Native Ry(yaw) * Rx(pitch) turns (0, 0, 80); each component rounds to an integer.
    let velocity = Vec3::new(
        80.0 * pitch.cos() * yaw.sin(),
        -80.0 * pitch.sin(),
        80.0 * pitch.cos() * yaw.cos(),
    )
    .round();
    let mut velocity_step = velocity;
    let mut position = Vec3::ZERO;
    let mut path = Vec::with_capacity(HIT_TICKS);
    for _ in 0..HIT_TICKS {
        path.push(world_vec(position));
        position += velocity_step;
        velocity_step -= (velocity_step / 8.0).trunc();
    }
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            assets: SpriteChoice::Fixed(HIT),
            palettes: SpriteChoice::Fixed(HIT_PALETTE),
            color: SpriteColor::gray(color::modulation(64)),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world_vec(velocity * 4.0),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}
