//! Defines ITO's spinning threads that wrap each recipient.
//!
//! Silk and Bind play [`ITO`](crate::enemy::ito::ITO). [`Ito`] runs a branch for each result
//! recipient, starting four ticks apart. Twenty threads leave a point in front of the acting enemy,
//! fly to the recipient and spiral around it.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Starts the `ITO1` source flash and twenty threads in front of the acting enemy. |
//! | 1..=39 | Each thread draws its last ten line segments as flat one-pixel lines. |
//! | 17..=30 | Spawns a `HIT1` or `HIT2` sprite near the recipient each tick. |
//! | 36 | Reveals the recipient's result. |
//! | 50 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Thread motion
//!
//! The threads start at the acting enemy's attachment selector 8, moved 400
//! native units toward the recipient's first attachment on the X/Z plane.
//! Thread `k` in `0..20` moves toward the recipient during ticks
//! `0..10` with a native velocity of a truncated tenth of the remaining X/Z
//! distance; its Y velocity aims at `trunc(H / 20) * k`, where `H` is the
//! native Y of the recipient's attachment selector 10 minus 200. During these ticks the radius is
//! `sin(t * 200) * seed >> 12` with the seed
//! `600 + (sin(k * 102) * 600 >> 12) + (sin(k * 800) * 200 >> 12)`.
//! From tick 10 the angle turns by `±384` native units per tick and the
//! center rises by five native units; after tick 20 the radius grows by a
//! truncated 64th per tick. The thread point is the center plus
//! `(cos, 0, sin) * radius` in native axes.
//!
//! Even threads start at a random angle in `-256..256` and odd threads in
//! `1792..2304`; they turn in opposite directions. The direction sign is
//! negative once a recipient's first attachment lies at a lower native Z than
//! the acting enemy's attachment selector 8.
//!
//! # Differences
//!
//! - The game reads the height point and the hit points of the recipient
//!   model through the selector bytes of the battle's current result actor,
//!   which is a stale actor when the action has several result rows. The
//!   definition uses the recipient's own selectors. Category: shared-buffer
//!   side effects.
//! - The game keeps the direction sign across invocations; each invocation
//!   here starts with a positive sign. Category: shared-buffer side effects
//!   between casts.
//! - Concurrent recipients share the game's 200-segment pool, and every
//!   recipient branch draws and ages all of its segments, so their segments
//!   draw more than once and age faster. Each recipient here draws its own
//!   threads. This is a shared-buffer side effect between branches.

use crate::native::{cos_scaled_floor, native_vec, sin_scaled_floor, world_vec};
use lifestream_battle::authoring::color;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, LinePath, LineRecipe, LineSegment, LineVertex,
        ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares ITO's hit and source flash banks and its dispatch entry.
pub(crate) static ITO: EffectScript = EffectScript {
    name: "ito",
    assets: &[
        hit(HIT1, "ff7/data/battle/special/ito/hit1.s"),
        hit(HIT2, "ff7/data/battle/special/ito/hit2.s"),
        EffectAsset::Sprite(SpriteSource::new(
            FLASH.0,
            "ff7/data/battle/ito1.s",
            SpriteTextures::Single("ff7/data/battle/ito1.tex"),
            SpriteFrames::Range { start: 0, end: 2 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Ito { direction: 1.0 }),
};

/// Declares a hit bank of the `hit1.tex` page.
const fn hit(asset: SpriteAssetId, table: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: HIT_PALETTE,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single("ff7/data/battle/special/ito/hit1.tex"),
            SpriteFrames::Range { start: 0, end: 7 },
            EffectBlend::Additive,
        )
    })
}

/// Plays recipient-spaced threads, hits and result reveals.
#[derive(Clone, Copy)]
struct Ito {
    /// Thread turn sign, `1.0` or `-1.0`; it becomes negative for the rest of the invocation.
    direction: f32,
}

/// Identifies the first hit bank.
const HIT1: SpriteAssetId = SpriteAssetId(0);

/// Identifies the second hit bank.
const HIT2: SpriteAssetId = SpriteAssetId(1);

/// Identifies the source flash bank.
const FLASH: SpriteAssetId = SpriteAssetId(2);

/// Selects the hit palette row: packed palette rows 481 minus the palette origin 481 of `hit1.tex`.
const HIT_PALETTE: u8 = 0;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Selects the acting enemy's attachment selector that the threads start from.
const SOURCE_SELECTOR: usize = 8;

/// Selects the recipient's attachment selector that sets the threads' height target.
const HEIGHT_SELECTOR: usize = 10;

/// Defines the number of threads of a branch.
const THREADS: i32 = 20;

/// Defines a thread's lifetime in ticks; its branch stops drawing segments at this age.
const THREAD_TICKS: u16 = 40;

/// Defines the number of line segments that a thread shows.
const SEGMENTS: u16 = 10;

/// Defines the source flash's display duration in ticks.
const FLASH_TICKS: u16 = 10;

/// Defines the branch age that reveals the recipient's result.
const REVEAL_AGE: u32 = 36;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 50;

impl EffectBehavior for Ito {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x6a,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(SOURCE_SELECTOR).cloned().flatten());
                let recipient_point = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref());
                let target = recipient_point.map(|point| point.position);
                let height = recipient_point
                    .and_then(|point| point.attachments.get(HEIGHT_SELECTOR).cloned().flatten());
                if let Some(((source, target), height)) = source.zip(target).zip(height) {
                    if native_vec(target).z < native_vec(source).z {
                        self.direction = -1.0;
                    }
                    // The native offset (0, 0, 400) turns about Y toward the recipient's X/Z.
                    let toward = ((target - source) * Vec3::new(1.0, 0.0, 1.0))
                        .try_normalize()
                        .unwrap_or(Vec3::ZERO);
                    let shift = toward * 400.0 * BATTLE_SCALE;
                    let start = native_vec(source + shift);
                    let height = native_vec(height).y;
                    let target = native_vec(target);
                    operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            anchor: EffectAnchor::source(PointSelection::Attachment(
                                SOURCE_SELECTOR,
                            ))
                            .unshifted(),
                            assets: SpriteChoice::Fixed(FLASH),
                            playback: SpritePlayback::Cycle { ticks: FLASH_TICKS },
                            color: SpriteColor::gray(color::modulation(96)),
                            // Native Q12 scale 12288 is 3.0.
                            scale: SpriteScale::uniform(3.0),
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::Fixed { value: shift },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }));
                    let mut segments = Vec::new();
                    for k in 0..THREADS {
                        let even = k % 2 == 0;
                        let draw = context.random.random_range(0..512) as f32;
                        let (angle, step) = if even {
                            (draw - 256.0, self.direction * 384.0)
                        } else {
                            (draw + 1792.0, self.direction * -384.0)
                        };
                        let points: Vec<_> = thread(k, start, target, height, angle, step)
                            .into_iter()
                            .map(|point| world_vec(point) - source)
                            .collect();
                        segments.extend(
                            points.windows(2).zip(0..).filter_map(|(ends, tick)| {
                                thread_segment(&ends[0], &ends[1], tick)
                            }),
                        );
                    }
                    operations.push(EffectOperation::Lines(LineRecipe::new(
                        EffectAnchor::source(PointSelection::Attachment(SOURCE_SELECTOR))
                            .unshifted(),
                        segments.into(),
                    )));
                }
            }
            if (17..31).contains(&age) {
                operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
                        assets: SpriteChoice::Random(&[HIT1, HIT2]),
                        palettes: SpriteChoice::Fixed(HIT_PALETTE),
                        // Native Q12 scale 0x2000 is 2.0.
                        scale: SpriteScale::uniform(2.0),
                        ..SpriteRecipe::DEFAULT
                    },
                    distribution: ParticleDistribution::Independent {
                        // Native offsets [-500, 499] per axis become world units at 0.01, with Y and Z negated.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-5.0, -4.99, -4.99),
                            max: Vec3::new(4.99, 5.0, 5.0),
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }));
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

/// Returns the line segment that a thread records on its tick `tick`.
///
/// The segment joins the thread point before and after the tick, in Bevy world
/// offsets from the acting enemy's attachment. It draws from the next branch
/// age for [`SEGMENTS`] ages, while the branch age is below [`THREAD_TICKS`].
/// Its flat raw gray is half the branch intensity: `128` through age 32 and
/// `(40 - age) * 16` after, so gray 64 falls to 8 over ages 33..=39.
fn thread_segment(from: &Vec3, to: &Vec3, tick: u16) -> Option<LineSegment> {
    let first = tick + 1;
    let frames: Arc<[[LineVertex; 2]]> = (first..(first + SEGMENTS).min(THREAD_TICKS))
        .map(|age| {
            let intensity = if age <= 32 { 128 } else { (40 - age) * 16 };
            let gray = Vec3::splat(color::flat(i32::from(intensity >> 1)));
            [
                LineVertex {
                    position: *from,
                    color: gray,
                },
                LineVertex {
                    position: *to,
                    color: gray,
                },
            ]
        })
        .collect();
    (!frames.is_empty()).then_some(LineSegment {
        delay: first,
        path: LinePath::Samples(frames),
    })
}

/// Returns the native points of thread `k` before its first tick and after each tick.
///
/// `start` and `target` are native positions, `height` is the native Y of the
/// recipient's height point; `angle` and `step` are native angle units.
fn thread(k: i32, start: Vec3, target: Vec3, height: f32, mut angle: f32, step: f32) -> Vec<Vec3> {
    let k = k as f32;
    let height = height - 200.0;
    let velocity = Vec3::new(
        ((target.x - start.x) / 10.0).trunc(),
        (((height / 20.0).trunc() * k - start.y) / 10.0).trunc(),
        ((target.z - start.z) / 10.0).trunc(),
    );
    let seed = 600.0 + sin_scaled_floor(k * 102.0, 600.0) + sin_scaled_floor(k * 800.0, 200.0);
    let mut center = start;
    let mut radius = 0.0_f32;
    let point = |center: Vec3, angle: f32, radius: f32| {
        center
            + Vec3::new(
                cos_scaled_floor(angle, radius),
                0.0,
                sin_scaled_floor(angle, radius),
            )
    };
    let mut points = Vec::with_capacity(usize::from(THREAD_TICKS) + 1);
    points.push(point(center, angle, radius));
    for tick in 0..THREAD_TICKS {
        let tick = f32::from(tick);
        if tick < 10.0 {
            center += velocity;
            radius = sin_scaled_floor(tick * 200.0, seed);
        } else {
            angle += step;
            center.y -= 5.0;
            if tick > 20.0 {
                radius += (radius / 64.0).trunc();
            }
        }
        points.push(point(center, angle, radius));
    }
    points
}
