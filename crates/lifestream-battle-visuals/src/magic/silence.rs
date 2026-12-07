//! Defines Silence.
//!
//! [`Silence`] runs a branch per result recipient, starting one tick apart. A
//! branch captures a frame at the recipient's first attachment with the
//! recipient's facing and starts the `SAILESS` mesh in front of it. The mesh
//! grows and spins, then moves toward the recipient and fades.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the frame; starts the mesh with the opaque descriptor. |
//! | 0..=7 | The mesh grows by its scale step and turns by `0x200` about its local Z axis each age. |
//! | 12..=28 | The mesh switches to the additive descriptor, moves toward the recipient and fades to black. |
//! | 20 | Reveals the recipient's result. |
//! | 29 | Ends the branch after the age-28 draw. |
//!
//! Sound `0x54` plays at the recipients on the first tick.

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
use std::ops::Range;

/// Declares the opaque and additive `SAILESS` descriptors with native geometry multiplier 25.
pub(crate) static SILENCE: EffectScript = EffectScript {
    name: "sailess",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            // Descriptor flags 0x00b4 draw the mesh opaque.
            ..MeshSource::new(
                0,
                "ff7/data/battle/magic/sailess/sailess.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/magic/sailess/sailess.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Silence),
};

/// Plays the Silence mesh at each recipient and reveals its result at branch age 20.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct Silence;

/// Starts successive recipient branches one tick apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(1);

/// Identifies the recipient frame.
const FRAME: usize = 0;

/// Defines the branch age at which the mesh switches to the additive descriptor.
const LATE: i32 = 12;

/// Defines the mesh display duration in battle frames: the mesh draws ages 0..=28.
const TICKS: i32 = 29;

/// Defines the branch age that reveals the recipient's result.
const REVEAL: u32 = 20;

/// Builds the opaque and additive mesh clips for native size `size`.
///
/// The radius is `r = min(size + 0xe0, 0x76c)` and shrinks by `r / 16` per age
/// from age 12. The Q12 scale step is `((min(r, 0x4f2) << 12) / 0xfa) / 8`.
/// The native offset `Ry(yaw) * (0, 0, -r)` is the frame-local Bevy offset
/// `(0, 0, r)` along the recipient's facing. Mesh control `128 - 8 * (age - 12)`
/// dims vertex RGB linearly, which becomes a black mix weight of `1 - 2 * control / 255`.
fn clips(size: i32) -> [EffectOperation; 2] {
    let radius = (size + 0xe0).min(0x76c);
    let shrink = radius / 16;
    let growth = Q12::ratio(radius.min(0x4f2), 0xfa).0 / 8;
    let sample = |age: i32| {
        let grown = age.min(8);
        let control = if age < LATE {
            128
        } else {
            128 - 8 * (age - LATE)
        };
        MeshSample {
            transform: Transform {
                translation: Vec3::new(
                    0.0,
                    0.0,
                    (radius - shrink * (age - LATE).max(0)) as f32 * BATTLE_SCALE,
                ),
                rotation: euler_yxz(IVec3::new(0, 0, 0x200 * grown)),
                scale: Vec3::splat(Q12(growth * grown).to_f32()),
            },
            display_mix: color::keep(color::modulation(control)),
            ..MeshSample::IDENTITY
        }
    };
    let clip = |mesh: usize, ages: Range<i32>| {
        EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(mesh),
            anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
            animation: MeshAnimation::Samples(ages.map(sample).collect::<Vec<_>>().into()),
            ..MeshRecipe::DEFAULT
        })
    };
    [clip(0, 0..LATE), clip(1, LATE..TICKS)]
}

impl EffectBehavior for Silence {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x54,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            // The extent converts back from Bevy units to the native size.
            let size = context
                .recipient_points
                .get(recipient)
                .and_then(Option::as_ref)
                .map(|point| (point.extent / BATTLE_SCALE) as i32)
                .context("silence requires each recipient's attachment")?;
            let [early, late] = clips(size);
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
                branch.start(early)?;
            }
            if age == LATE as u32 {
                branch.start(late)?;
            }
            if age == REVEAL {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, TICKS as u32)?,
        ))
    }
}
