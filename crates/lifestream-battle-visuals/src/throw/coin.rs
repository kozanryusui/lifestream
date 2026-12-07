//! Defines the Coin command's scatter of coin models.
//!
//! The Coin command uses the Throw shuriken family's coin model with the
//! multi-recipient scatter of [`Coin`].
//!
//! # Coin timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x2a0`; saves the source and every recipient attachment. |
//! | 0.. | Visits one recipient per tick in shuffled rounds and throws up to two coins at it. |
//! | 25 | Reveals every recipient's result. |
//! | 30 | Returns; coin tails continue. |
//!
//! Each recipient receives `24 / recipients` coins, rounded down. A visit counts a
//! coin before it tests the quota, so a visit can end after one coin. A new round
//! reshuffles the visit order until every recipient reaches its quota.
//!
//! Each coin flies from the source attachment to the recipient attachment plus a
//! random offset in four ticks, holds, and fades from its sixth tick through its
//! tenth. Each native offset axis is `random % (2 * r) - r` for the recipient
//! radius `r = min(extent, 1200)`, so it lies in `-r..r`. A recipient without a
//! positive extent gets no offset; the game divides by zero there.

use crate::native::world_vec;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshKeyframe,
        MeshMotion, MeshRecipe, MeshSample, MotionFacing, MotionPath, MotionPhase, PointSelection,
        SoundRecipe, VisualSlot,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

const THROW_SOUND: u16 = 0x2a0;

/// Declares the coin model as an opaque mesh and as an additive fading mesh.
///
/// Command 0x07 has a single effect, so the ordinary and alternate starts play the same timeline.
pub(crate) static COIN: EffectScript = EffectScript {
    name: "coin",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(0, "ff7/data/battle/zeni.rsd", MeshBlend::Source)
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/zeni.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&COIN_START),
};

/// Supplies Coin's initial state, cloned for each invocation.
static COIN_START: Coin = Coin::NEW;

/// Throws coins at every recipient in shuffled rounds and reveals their results together.
#[derive(Clone)]
struct Coin {
    /// Coins counted per recipient, including the counted coin that failed its quota test.
    counts: Vec<u32>,
    /// Recipient visit order of the current round.
    order: Vec<usize>,
    /// Next position in [`Coin::order`]; equal to its length when a round ends.
    cursor: usize,
    /// Thrown coins with their recipient and birth age, indexed by visual slot.
    coins: Vec<(usize, u32)>,
    /// Native offset radius per recipient, captured on age zero.
    radii: Vec<i32>,
}

impl Coin {
    /// Starts with no counted coins and no round.
    const NEW: Self = Self {
        counts: Vec::new(),
        order: Vec::new(),
        cursor: 0,
        coins: Vec::new(),
        radii: Vec::new(),
    };
}

/// Defines the total coin budget shared by the recipients.
const COINS: u32 = 24;

/// Defines the upper bound of the coin offset radius in native units.
const SPREAD_LIMIT: i32 = 1200;

/// Defines the invocation age that reveals every result.
const REVEAL_AGE: u32 = 25;

/// Defines the invocation age that ends the owner.
const RETURN_AGE: u32 = 30;

/// Defines a coin at Q12 scale `0xccc` with native roll `0x400`, a quarter turn.
///
/// Native Z points opposite to Bevy Z, so the roll is a Bevy turn of `-PI / 2`.
const COIN_POSE: MeshSample = MeshSample {
    transform: Transform {
        rotation: Quat::from_xyzw(0.0, 0.0, -0.707_106_77, 0.707_106_77),
        scale: Vec3::splat(Q12(0xccc).to_f32()),
        ..Transform::IDENTITY
    },
    ..MeshSample::IDENTITY
};

/// Defines a coin's flight: a quarter of the way per tick for four ticks, then a hold.
const FLIGHT: &[MotionPhase] = &[
    MotionPhase {
        ticks: 4,
        travel: 0.25,
        velocity: Vec3::ZERO,
        acceleration: Vec3::ZERO,
    },
    MotionPhase {
        ticks: 2,
        travel: 0.0,
        velocity: Vec3::ZERO,
        acceleration: Vec3::ZERO,
    },
];

/// Defines the additive coin's fade from full color to black over its five ticks.
///
/// The game's Q12 fade `(age - 6) * 0x400` scales vertex color by `255 - (fade >> 4)`.
const FADE: &[MeshKeyframe] = &[
    MeshKeyframe {
        tick: 0,
        sample: COIN_POSE,
    },
    MeshKeyframe {
        tick: 4,
        sample: MeshSample {
            display_mix: Vec4::new(0.0, 0.0, 0.0, 1.0),
            ..COIN_POSE
        },
    },
];

impl EffectBehavior for Coin {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let recipients = context.recipients;
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::center(THROW_SOUND)))?;
            // Coins start at the source attachment saved at age zero.
            for recipient in 0..recipients {
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::source(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(1),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            self.counts = vec![0; recipients];
            // The radius uses the package extent without placement scale.
            self.radii = context
                .recipient_points
                .iter()
                .map(|point| {
                    point.as_ref().map_or(0, |point| {
                        ((point.extent / BATTLE_SCALE).round() as i32).min(SPREAD_LIMIT)
                    })
                })
                .collect();
        }
        // Recipient counts stay below the effect's recipient bound, which fits in u32.
        let quota = COINS / (recipients.max(1) as u32);
        let finished = self.counts.iter().all(|count| *count >= quota);
        if self.cursor >= self.order.len() && !finished {
            self.order = (0..recipients).collect();
            // Two recipients swap on a random bit; more use a suffix shuffle.
            for index in 0..recipients.saturating_sub(1) {
                let swap = index + context.random.random_range(0..recipients - index);
                self.order.swap(index, swap);
            }
            self.cursor = 0;
        }
        if let Some(recipient) = self.order.get(self.cursor).cloned() {
            for _ in 0..2 {
                let Some(count) = self.counts.get_mut(recipient) else {
                    break;
                };
                *count += 1;
                if *count > quota {
                    break;
                }
                let slot = self.coins.len();
                let radius = self.radii.get(recipient).map_or(0, |radius| *radius);
                let offset = if radius > 0 {
                    let mut axis = || context.random.random_range(-radius..radius) as f32;
                    let native = Vec3::new(axis(), axis(), axis());
                    world_vec(native)
                } else {
                    Vec3::ZERO
                };
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::Mesh(MeshRecipe {
                        anchor: EffectAnchor::saved(0),
                        visual: Some(VisualSlot(slot)),
                        motion: Some(MeshMotion::Travel(MotionPath {
                            target: EffectAnchor::saved(1),
                            offset,
                            facing: MotionFacing::Heading,
                            phases: Cow::Borrowed(FLIGHT),
                        })),
                        mesh: MeshAssetId(0),
                        animation: MeshAnimation::Tween {
                            ticks: 6,
                            from: COIN_POSE,
                            to: COIN_POSE,
                            color_delay: 0,
                        },
                        ..MeshRecipe::DEFAULT
                    }))?;
                self.coins.push((recipient, context.age));
            }
            self.cursor += 1;
        }
        for (slot, (recipient, birth)) in self.coins.iter().enumerate() {
            let age = context.age.checked_sub(*birth);
            let mut branch = context.branch(Some(*recipient), 0);
            match age {
                // The coin has arrived after four flight ticks; its fade starts from that pose.
                Some(4) => branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(2 + slot),
                    anchor: EffectAnchor::visual(slot, Vec3::ZERO),
                })?,
                Some(6) => branch.start(EffectOperation::Mesh(MeshRecipe {
                    anchor: EffectAnchor::saved(2 + slot),
                    mesh: MeshAssetId(1),
                    animation: MeshAnimation::Keyframes {
                        ticks: 5,
                        frames: Cow::Borrowed(FADE),
                    },
                    ..MeshRecipe::DEFAULT
                }))?,
                _ => {}
            }
        }
        if context.age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(context.age >= RETURN_AGE))
    }
}
