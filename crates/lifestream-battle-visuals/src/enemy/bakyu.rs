//! Defines BAKYU's energy charge in front of the acting enemy.
//!
//! [`Bakyu`] runs a branch for each result recipient, starting four ticks
//! apart. Streaks and `TAMA` sparks converge from a wide ring into a pulsing
//! ball 2400 native units in front of the acting enemy, toward the recipient,
//! while the arena darkens.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Starts the `BAKYUU1` ball and its camera focus shake for 36 ticks; the ball's palette row cycles through rows `0, 3, 6, 9, 12`. |
//! | 1..=23 | Starts a streak and two `TAMA` sparks each tick; each converges for ten ticks. |
//! | 20 | Plays common impact `0x31` at four times its size on the recipient and reveals its result. |
//! | 42 | Ends the branch after the last streak drains; the root returns after the last branch ends. |
//!
//! The root plays sound `0x61` and fades the arena toward black with weight
//! `0x0c00 / 0x1000` over eight ticks. The tint fades out over ten ticks after
//! the last branch ends.
//!
//! # Convergence
//!
//! Streaks and sparks use a frame at the acting enemy's attachment selector 8
//! that turns about native Y so that its +Z axis points from that point to the
//! recipient's first attachment. A
//! point starts at the local native position `(cos a, sin a) * 3000` with
//! `z = 5000` for a random angle `a`. Each tick, X and Y lose a truncated
//! quarter and Z decreases by 300. A streak is a vertical band whose native
//! half-height is `30 * (age + 1)` and whose gray falls from 128 at the head
//! to 0 at the eighth segment, of 255. Sparks alternate the two `TAMA` groups
//! at Q12 scale `0x2000`.
//!
//! # Ball
//!
//! The ball draws at Q12 scale `0x7000` with native Euler angles
//! `(0, heading + 0x800, 0)`. Its control brightness is `I * 0x70 / 6`, where
//! `I` rises from 0 to 6 over ticks 0..=6, holds and falls by one per tick
//! after tick 31.
//!
//! Each ball tick moves the camera focus by native Y `-0x20` on even ticks and
//! `+0x20` on odd ticks.
//!
//! # Differences
//!
//! - Concurrent recipients share the game's streak pool, so their segments age
//!   faster and the branches end when the pool is empty. Each branch here ends
//!   at age 42, after its last streak drains. Category: shared-buffer side
//!   effects.

use crate::native::world_vec;
use lifestream_battle::authoring::color;
use lifestream_fixed::Angle;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ActorVisual, AnchorSlot, AnchorSource, ArenaFadeRecipe, ArenaTarget, CameraOffset,
        CameraRecipe, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale,
        TrailProfile, TrailRecipe, TrailSource, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares BAKYU's ball palette phases, spark bank and dispatch entry.
pub(crate) static BAKYU: EffectScript = EffectScript {
    name: "bakyu",
    assets: &[
        ball(0),
        ball(1),
        ball(2),
        ball(3),
        ball(4),
        EffectAsset::Sprite(SpriteSource::new(
            SPARK.0,
            "ff7/data/battle/special/bakyu/tama.s",
            SpriteTextures::Single("ff7/data/battle/special/bakyu/tama.tex"),
            SpriteFrames::Range { start: 0, end: 2 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Bakyu = Bakyu {
    headings: Vec::new(),
};

/// Declares a ball mesh bound to palette row `phase * 3` of `bakyu1.tex`.
const fn ball(phase: usize) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        // Native descriptor multiplier 25 precedes world-unit conversion.
        scale: 25.0,
        // The packed palette word (age % 5) * 0xc0 shifts right by six to row (age % 5) * 3.
        palette: phase * 3,
        ..MeshSource::new(
            phase,
            "ff7/data/battle/bakyuu1.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    })
}

/// Plays recipient-spaced balls, streaks, sparks and result reveals.
#[derive(Clone)]
struct Bakyu {
    /// Native Y headings toward the started branches' recipients, keyed by recipient index.
    headings: Vec<(usize, i32)>,
}

/// Identifies the spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(5);

/// Defines the number of ball palette phases; the ball draws palette row `(age % 5) * 3`.
const PHASES: u32 = 5;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the ball's lifetime in ticks.
const BALL_TICKS: u32 = 36;

/// Defines the convergence steps of a streak or spark.
const STEPS: usize = 10;

/// Defines the number of segments that a streak shows.
const SEGMENTS: u16 = 8;

/// Defines the branch age that reveals the result.
const REVEAL_AGE: u32 = 20;

/// Defines the branch age at which a recipient branch ends: the last streak
/// starts at age 23, moves for ten ticks and its segments drain over eight.
const BRANCH_TICKS: u32 = 42;

/// Defines the arena fade-in duration in ticks.
const FADE_IN: u32 = 8;

/// Defines the arena fade-out duration in ticks.
const FADE_OUT: u32 = 10;

/// Defines the arena tint weight: Q12 `0x0c00`.
const DARKNESS: f32 = 0.75;

/// Selects the acting enemy's attacker point without the camera-ray offset.
fn attacker() -> EffectAnchor {
    EffectAnchor::source(PointSelection::Attachment(8)).unshifted()
}

impl EffectBehavior for Bakyu {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let recipients = context.recipients.max(1) as u32;
            // The last branch starts 4 * (recipients - 1) ticks after the first.
            let hold = 4 * (recipients - 1) + BRANCH_TICKS;
            let samples = (0..hold + FADE_OUT)
                .map(|tick| {
                    let rise = tick.min(FADE_IN) as f32 / FADE_IN as f32;
                    let fall = (hold + FADE_OUT - tick).min(FADE_OUT) as f32 / FADE_OUT as f32;
                    DARKNESS * rise.min(fall)
                })
                .collect::<Vec<_>>();
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x61,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(8).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    // Bevy world X/Z convert to native (x, -z) / 0.01; the heading turns native +Z to +X.
                    let difference = target - source;
                    let heading = (difference.x.atan2(-difference.z) / Angle::RADIANS_PER_UNIT)
                        .round() as i32;
                    self.headings.push((recipient, heading));
                }
            }
            let Some(heading) = self
                .headings
                .iter()
                .find(|(owner, _)| *owner == recipient)
                .map(|(_, heading)| *heading)
            else {
                continue;
            };
            let frame = euler_yxz(IVec3::new(0, heading, 0));
            let mut operations = Vec::new();
            if age == 0 {
                let center = frame * world_vec(Vec3::new(0.0, 0.0, 2400.0));
                // Each ball tick moves the camera focus by native Y -0x20 on even ticks and
                // +0x20 on odd ticks; native Y converts to Bevy -y * 0.01.
                let samples = (0..BALL_TICKS)
                    .map(|tick| CameraOffset {
                        focus: Vec3::new(
                            0.0,
                            -((tick % 2) as f32 * 64.0 - 32.0) * BATTLE_SCALE,
                            0.0,
                        ),
                        ..CameraOffset::ZERO
                    })
                    .collect::<Vec<_>>();
                operations.push(EffectOperation::Camera(CameraRecipe {
                    ticks: BALL_TICKS as u16,
                    samples: Cow::Owned(samples),
                }));
                for phase in 0..PHASES {
                    operations.push(EffectOperation::Mesh(MeshRecipe {
                        anchor: attacker(),
                        mesh: MeshAssetId(phase as usize),
                        animation: MeshAnimation::Samples(poses(center, heading, phase)),
                        ..MeshRecipe::DEFAULT
                    }));
                }
            }
            if (1..24).contains(&age) {
                let angle = context.random.random_range(0..4096) as f32;
                let path = converge(&frame, angle);
                // Native half-height 30 converts to 0.3 world units above and below the path.
                for (side, height) in [(0, -0.3), (1, 0.3)] {
                    operations.push(EffectOperation::CapturePath {
                        slot: AnchorSlot(slot(recipient, age, side)),
                        origin: attacker(),
                        offsets: path
                            .iter()
                            .map(|offset| *offset + Vec3::new(0.0, height, 0.0))
                            .collect(),
                    });
                }
                let edge = |side| EffectAnchor {
                    source: AnchorSource::Path(AnchorSlot(slot(recipient, age, side))),
                    ..EffectAnchor::default()
                };
                operations.push(EffectOperation::Trail(TrailRecipe {
                    profile: TrailProfile {
                        // The half-height grows to 30 * 8 at the eighth segment: eight times the head.
                        width: Vec2::new(8.0, 1.0),
                        tail: Vec4::new(0.0, 0.0, 0.0, 1.0),
                        // Native head gray 16 * 8 = 128 of 255.
                        head: Vec3::splat(color::flat(128)).extend(1.0),
                    },
                    ..TrailRecipe::new(
                        STEPS as u16,
                        SEGMENTS,
                        TrailSource::Edges {
                            left: edge(0),
                            right: edge(1),
                        },
                    )
                }));
                for _ in 0..2 {
                    let angle = context.random.random_range(0..4096) as f32;
                    operations.push(spark(converge(&frame, angle)));
                }
            }
            if age == REVEAL_AGE {
                // Native Q12 multiplier 0x4000 draws the row at four times its table size.
                operations.push(EffectOperation::ActorVisual(ActorVisual::recipient_impact(
                    0x31, 0x4000,
                )));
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

/// Returns the path slot of a streak edge: two slots per birth age and 64 per recipient.
fn slot(recipient: usize, age: u32, side: usize) -> usize {
    recipient * 64 + age as usize * 2 + side
}

/// Returns the world offsets of a converging point in Bevy units, before its first step and after each step.
///
/// `frame` turns local Bevy offsets toward the recipient; `angle` is the native start angle.
fn converge(frame: &Quat, angle: f32) -> Arc<[Vec3]> {
    let angle = angle * Angle::RADIANS_PER_UNIT;
    let mut point = Vec3::new(
        (angle.cos() * 3000.0).floor(),
        (angle.sin() * 3000.0).floor(),
        5000.0,
    );
    let mut path = Vec::with_capacity(STEPS + 1);
    path.push(*frame * world_vec(point));
    for _ in 0..STEPS {
        // Each axis adds a truncated quarter of its negation.
        point.x += (-point.x / 4.0).trunc();
        point.y += (-point.y / 4.0).trunc();
        point.z -= 300.0;
        path.push(*frame * world_vec(point));
    }
    path.into()
}

/// Builds a spark that follows `path` from the attacker point.
fn spark(path: Arc<[Vec3]>) -> EffectOperation {
    let start = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: attacker(),
            assets: SpriteChoice::Fixed(SPARK),
            playback: SpritePlayback::Cycle {
                ticks: STEPS as u16,
            },
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: start },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path),
        ..ParticleRecipe::DEFAULT
    })
}

/// Returns the poses of ball palette `phase` at `center`, a Bevy offset from the attacker point.
///
/// The phase shows only on ages whose remainder modulo [`PHASES`] equals `phase`.
fn poses(center: Vec3, heading: i32, phase: u32) -> Arc<[MeshSample]> {
    (0..BALL_TICKS)
        .map(|tick| {
            let intensity = match tick {
                0..=6 => tick,
                7..=31 => 6,
                _ => 37 - tick,
            };
            let brightness = if tick % PHASES == phase {
                intensity * 0x70 / 6
            } else {
                0
            };
            MeshSample {
                transform: Transform {
                    translation: center,
                    rotation: euler_yxz(IVec3::new(0, heading + 0x800, 0)),
                    // Native Q12 scale 0x7000 is 7.0.
                    scale: Vec3::splat(7.0),
                },
                display_mix: color::keep(color::modulation(brightness as i32)),
                ..MeshSample::IDENTITY
            }
        })
        .collect()
}
