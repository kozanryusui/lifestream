//! Defines Blizzara.
//!
//! [`Blizzara`] runs a branch per result recipient; every branch starts
//! together. A branch saves the recipient's first attachment and draws three
//! turning `BRIZAR` meshes that shrink into it, then three fixed meshes that
//! grow and fade out together.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the point; starts the three shrinking meshes for 15 frames. |
//! | 15, 17, 19 | Starts a replacement mesh that holds `4`, `2` and `0` frames longer. |
//! | 25 | Reveals the recipient's result. |
//! | 34 | Ends the branch after the replacement meshes draw their last frame on age 33. |
//!
//! Sound `0x1d` plays at the recipients on the first tick.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so the
//! meshes mix toward black.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshRecipe, MeshSample,
        PointSelection, SoundPlacement, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_fixed::Q12;

use anyhow::Result;
use bevy::prelude::*;

/// Declares the `BRIZAR` mesh and the dispatch entry.
pub(crate) static BLIZZARA: EffectScript = EffectScript {
    name: "brizar2",
    assets: &[EffectAsset::Mesh(MeshSource {
        // Native descriptor multiplier 0x0019 precedes world-unit conversion.
        scale: 25.0,
        ..MeshSource::new(
            0,
            "ff7/data/battle/brizar.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    })],
    entries: &EffectScriptEntry::start(&Blizzara),
};

/// Plays the shrinking and replacement meshes at each recipient and reveals its result at branch age 25.
#[derive(Clone, Copy)]
struct Blizzara;

/// Starts every recipient branch together.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Identifies the saved recipient point.
const POINT: usize = 0;

/// Defines the shrinking mesh display duration in battle frames: it draws ages 0..=14.
const SHRINK_TICKS: i32 = 15;

/// Defines the branch age that reveals the recipient's result.
const REVEAL: u32 = 25;

/// Defines the branch age at which the last replacement mesh has drawn its last frame.
const DURATION: u32 = 34;

/// Lists the native X, Y and Z angles of the three meshes, in units of `0x1000` per turn.
const ANGLES: [IVec3; 3] = [
    IVec3::ZERO,
    IVec3::new(0x200, 0x200, -0x200),
    IVec3::new(-0x200, -0x200, 0x200),
];

/// Lists the branch ages that start replacement meshes with their extra hold in battle frames.
const REPLACEMENTS: [(u32, i32); 3] = [(15, 4), (17, 2), (19, 0)];

/// Builds a shrinking mesh that starts at native `angles`.
///
/// The Q12 scale is `0xc00 + trunc(age * -0xc00 / 15)`; the control rises as
/// `trunc(age * 128 / 5)` over ages 0..=4. The angles grow by `(0x100, 0x80, 0x40)`
/// per age.
fn shrinking(angles: IVec3) -> EffectOperation {
    let samples = (0..SHRINK_TICKS)
        .map(|age| MeshSample {
            transform: Transform {
                translation: Vec3::ZERO,
                rotation: euler_yxz(angles + IVec3::new(0x100, 0x80, 0x40) * age),
                scale: Vec3::splat(Q12(0xc00 + age * -0xc00 / 15).to_f32()),
            },
            display_mix: color::keep(color::modulation(if age < 5 {
                (age << 7) / 5
            } else {
                0x80
            })),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(POINT),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a replacement mesh at fixed native `angles` that holds `hold` extra frames.
///
/// The Q12 scale grows as `trunc(age * 0x800 / 5)` to `0x800`. The control holds
/// `0x80` through age `9 + hold`, then falls as `0x80 + trunc(-0x80 * f / 5)` for
/// `f = age - (10 + hold)` in `0..=4`. The mesh does not draw at `f = 5`.
fn replacement(angles: IVec3, hold: i32) -> EffectOperation {
    let fade = 10 + hold;
    let samples = (0..fade + 5)
        .map(|age| {
            let control = if age < fade {
                0x80
            } else {
                0x80 + (-0x80 * (age - fade)) / 5
            };
            MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation: euler_yxz(angles),
                    scale: Vec3::splat(Q12(age.min(5) * 0x800 / 5).to_f32()),
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(POINT),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for Blizzara {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x1d,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                for angles in ANGLES {
                    branch.start(shrinking(angles))?;
                }
            }
            for ((start, hold), angles) in REPLACEMENTS.into_iter().zip(ANGLES) {
                if age == start {
                    branch.start(replacement(angles, hold))?;
                }
            }
            if age == REVEAL {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(context.recipients_done(&SPACING, DURATION)?))
    }
}
