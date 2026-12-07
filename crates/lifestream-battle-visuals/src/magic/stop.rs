//! Defines Stop.
//!
//! [`Stop`] runs a branch per result recipient, starting one tick apart. A
//! branch captures a frame at the recipient's first attachment with the
//! recipient's facing. A clock face, two rings and two hand groups sit on the
//! facing axis in front of the recipient and turn about it.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the frame; starts the `STOP_1` clock, which grows over four ages. |
//! | 3 | Starts two `STOP_2` rings, which grow until age 10. |
//! | 15 | Starts two `HARI_1` hand groups. Over ages 15..=22 each hand turns by `0x100` per age, shrinks and adds up to four dimmed extra hands. |
//! | 25 | Reveals the recipient's result. |
//! | 24..=35 | Every part turns by `0x80` per age, shrinks and moves toward the recipient. |
//! | 36 | Ends the branch after the age-35 draws. |
//!
//! Sound `0x57` plays at the recipients on the first tick.
//!
//! # Sizes
//!
//! With native size `s`, `R = min(s + 256, 1900)`, `C = min(R, 1266)`,
//! `B = trunc(C * 4096 / 1000)` and `H = trunc(C * 4096 / 1120)`.
//!
//! | Part | Radius | Q12 scale |
//! | --- | --- | --- |
//! | Clock | `R` | `trunc(B / 4)` per age on ages 0..=3, then `-trunc(B / 10)` per age |
//! | Rings | `R ± trunc(C / 5)` | `trunc(H / 8)` per age on ages 3..=10, then `-trunc(H / 10)` per age |
//! | Hands | `R ± trunc(C * 264 / 1000)` | `2 * B`, `-trunc(B / 8)` per age on ages 15..=22, then `-trunc(B / 10)` per age |
//!
//! The primary hands, rings and clocks do not set a packed color. Their
//! controls keep all source colors, so the black that the extra hands and the
//! battle frame set has no effect on them.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, PointSelection, SoundPlacement, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::Q12;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::ops::RangeInclusive;

/// Declares the hand, clock and ring descriptors with native geometry multiplier 100.
///
/// Descriptor flags `0x40b4` draw the mesh opaque;
/// flags `0x40b1` select additive blending.
pub(crate) static STOP: EffectScript = EffectScript {
    name: "stop",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            cull: false,
            ..MeshSource::new(
                HAND,
                "ff7/data/battle/magic/stop/hari_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            cull: false,
            ..MeshSource::new(
                CLOCK,
                "ff7/data/battle/magic/stop/stop_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            cull: false,
            ..MeshSource::new(
                RING,
                "ff7/data/battle/magic/stop/stop_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Stop),
};

/// Identifies the hand mesh.
const HAND: usize = 0;

/// Identifies the clock mesh.
const CLOCK: usize = 1;

/// Identifies the ring mesh.
const RING: usize = 2;

/// Plays the Stop clock at each recipient and reveals its result at branch age 25.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct Stop;

/// Starts successive recipient branches one tick apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(1);

/// Identifies the recipient frame.
const FRAME: usize = 0;

/// Defines the last draw age of every part.
const LAST: i32 = 35;

/// Defines the age after whose draw every part turns and shrinks.
const SHRINK: i32 = 24;

/// Defines the branch age that reveals the recipient's result.
const REVEAL: u32 = 25;

/// Lists the extra hand start angles in native units of `0x1000` per turn.
const EXTRA_ANGLES: [i32; 4] = [0x700, 0x600, 0x500, 0x400];

/// Lists the extra hand inverse control words.
const EXTRA_CONTROLS: [i32; 4] = [0x800, 0xc00, 0xd00, 0xe00];

/// Holds the native sizes of a recipient's parts.
struct Sizes {
    /// Clock radius `R` in native units.
    radius: i32,
    /// Native radius offset `trunc(C / 5)` of the rings.
    ring: i32,
    /// Native radius offset `trunc(C * 264 / 1000)` of the hands.
    hand: i32,
    /// Q12 clock scale unit `B`.
    clock: i32,
    /// Q12 ring scale unit `H`.
    ring_scale: i32,
}

impl Sizes {
    /// Derives the sizes from the recipient's native size.
    fn new(size: i32) -> Self {
        let radius = (size + 256).min(1900);
        let capped = radius.min(1266);
        Self {
            radius,
            ring: capped * 200 / 1000,
            hand: capped * 264 / 1000,
            clock: Q12::ratio(capped, 1000).0,
            ring_scale: Q12::ratio(capped, 1120).0,
        }
    }
}

/// Builds a part sample on the facing axis at native radius `radius`.
///
/// The native offset `Ry(yaw) * (0, 0, -radius)` is the frame-local Bevy
/// offset `(0, 0, radius)`. Native Euler angles are `(0, 0, spin)` in the frame.
/// The mesh keeps `kept` of its color, in `0..=1`.
fn sample(radius: i32, spin: i32, scale: i32, kept: f32) -> MeshSample {
    MeshSample {
        transform: Transform {
            translation: Vec3::new(0.0, 0.0, radius as f32 * BATTLE_SCALE),
            rotation: euler_yxz(IVec3::new(0, 0, spin)),
            scale: Vec3::splat(Q12(scale).to_f32()),
        },
        display_mix: color::keep(kept),
        ..MeshSample::IDENTITY
    }
}

/// Builds a clip in the recipient frame over the inclusive draw ages.
fn clip(
    mesh: usize,
    ages: RangeInclusive<i32>,
    sample: impl Fn(i32) -> MeshSample,
) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(ages.map(sample).collect::<Vec<_>>().into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the number of updates after age 24 that precede the draw at `age`.
fn late(age: i32) -> i32 {
    (age - SHRINK).max(0)
}

/// Builds the clock clip.
fn clock(sizes: &Sizes) -> EffectOperation {
    let grow = sizes.clock / 4;
    let shrink = sizes.clock / 10;
    clip(CLOCK, 0..=LAST, |age| {
        sample(
            sizes.radius,
            0x80 * late(age),
            grow * age.min(4) - shrink * late(age),
            1.0,
        )
    })
}

/// Builds a ring clip on the side `sign` of the clock.
fn ring(sizes: &Sizes, sign: i32) -> EffectOperation {
    let grow = sizes.ring_scale / 8;
    let shrink = sizes.ring_scale / 10;
    let step = sizes.ring / 10;
    clip(RING, 3..=LAST, |age| {
        sample(
            sizes.radius + sign * sizes.ring - sign * step * late(age),
            0x80 * late(age),
            grow * (age.min(11) - 3) - shrink * late(age),
            1.0,
        )
    })
}

/// Returns the primary hand spin and Q12 scale at `age`.
fn hand_pose(sizes: &Sizes, age: i32) -> (i32, i32) {
    let turned = (age - 15).clamp(0, 8);
    (
        0x800 + 0x100 * turned + 0x80 * late(age),
        2 * sizes.clock - sizes.clock / 8 * turned - sizes.clock / 10 * late(age),
    )
}

/// Returns the native radius of the hand group on the side `sign` at `age`.
fn hand_radius(sizes: &Sizes, sign: i32, age: i32) -> i32 {
    sizes.radius + sign * sizes.hand - sign * (sizes.hand / 10) * late(age)
}

/// Returns the extra hand angle of candidate `index` at `age` when it draws.
///
/// A candidate draws while its angle lies strictly between `0x7ff` and `0x1000`.
fn extra_angle(index: usize, age: i32) -> Option<i32> {
    let angle = EXTRA_ANGLES.get(index)? + (age - 15) * 0x100;
    (0x7ff < angle && angle < 0x1000).then_some(angle)
}

/// Builds the hand group clips on the side `sign`: the primary hand and each extra hand.
///
/// Each drawing candidate adds `trunc(B / 8)` to the scale of the candidates
/// after it in the same age, capped at `2 * B`.
fn hands(sizes: &Sizes, sign: i32) -> Vec<EffectOperation> {
    let mut clips = vec![clip(HAND, 15..=LAST, |age| {
        let (spin, scale) = hand_pose(sizes, age);
        sample(hand_radius(sizes, sign, age), spin, scale, 1.0)
    })];
    for (index, control) in EXTRA_CONTROLS.iter().enumerate() {
        let ages: Vec<i32> = (15..=LAST)
            .filter(|age| extra_angle(index, *age).is_some())
            .collect();
        let (Some(first), Some(last)) = (ages.first(), ages.last()) else {
            continue;
        };
        clips.push(clip(HAND, *first..=*last, |age| {
            let (_, base) = hand_pose(sizes, age);
            let earlier = (0..index)
                .filter(|earlier| extra_angle(*earlier, age).is_some())
                .count() as i32;
            let scale = (base + sizes.clock / 8 * (earlier + 1)).min(2 * sizes.clock);
            let angle = extra_angle(index, age).unwrap_or(0);
            sample(
                hand_radius(sizes, sign, age),
                angle,
                scale,
                color::inverse_level(*control),
            )
        }));
    }
    clips
}

impl EffectBehavior for Stop {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x57,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            // The extent converts back from Bevy units to the native size.
            let sizes = context
                .recipient_points
                .get(recipient)
                .and_then(Option::as_ref)
                .map(|point| Sizes::new((point.extent / BATTLE_SCALE) as i32))
                .context("stop requires each recipient's attachment")?;
            let mut parts = Vec::new();
            match age {
                0 => parts.push(clock(&sizes)),
                3 => parts.extend([ring(&sizes, 1), ring(&sizes, -1)]),
                15 => {
                    parts.extend(hands(&sizes, 1));
                    parts.extend(hands(&sizes, -1));
                }
                _ => {}
            }
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(FRAME),
                    origin: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Facing,
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
            }
            for (birth, part) in parts.into_iter().enumerate() {
                branch.birth(birth as u32).start(part)?;
            }
            if age == REVEAL {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, LAST as u32 + 1)?,
        ))
    }
}
