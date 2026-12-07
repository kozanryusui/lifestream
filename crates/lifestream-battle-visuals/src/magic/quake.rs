//! Defines Quake, whose rock mesh rises and sinks below each recipient.
//!
//! [`Quake`] runs a branch per result recipient; branches start one frame
//! apart. Each branch draws the `QUEIK` mesh on the ground below the
//! recipient's first attachment. The size step is
//! `s = min(extent + 0xe0, 0x76c) / 8` native units, and the mesh has Q12
//! scale `size * 0x1000 / 600`.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x47` at the recipients' center on the first branch; starts the mesh for 23 frames. |
//! | 0..=7 | The size is `age * s`. |
//! | 8..=13 | The size holds at `8 * s`. |
//! | 14 | Reveals the result. |
//! | 14..=22 | The size is `(22 - age) * s`. |
//! | 23 | Ends the branch. |
//!
//! The mesh does not set a packed color. Its control `128` keeps all source
//! colors, so the packed color has no effect on it.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        PointSelection, SoundPlacement, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;

/// Declares the rock mesh and the dispatch entry.
///
/// The descriptor draws the mesh opaque; the
/// descriptor multiplier is 25.
pub(crate) static QUAKE: EffectScript = EffectScript {
    name: "queik",
    assets: &[EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        depth: ModelDepth::Automatic,
        ..MeshSource::new(
            0,
            "ff7/data/battle/magic/queik/queik.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        )
    })],
    entries: &EffectScriptEntry::start(&Quake),
};

/// Plays the rock mesh below each recipient and reveals each result at branch age 14.
#[derive(Clone, Copy)]
struct Quake;

/// Starts each recipient branch one frame after the previous one.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(1);

/// Defines the branch age that reveals the result.
const REVEAL_AGE: u32 = 14;

/// Defines the mesh display duration in battle frames.
const MESH_TICKS: i32 = 23;

/// Builds the `QUEIK` mesh `mesh` for the native size step `step` on the ground below the branch recipient.
///
/// The clip lasts 23 frames; callers reveal the recipient on clip age 14.
pub(crate) fn rock(step: i32, mesh: MeshAssetId) -> EffectOperation {
    let samples = (0..MESH_TICKS)
        .map(|age| {
            let size = match age {
                0..8 => age * step,
                8..14 => 8 * step,
                _ => (22 - age) * step,
            };
            // A zero size keeps one Q12 unit to stay invertible.
            MeshSample::scaled(Q12(Q12::ratio(size, 600).0.max(1)).to_f32())
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh,
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for Quake {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x47,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let extent = context
                    .recipient_points
                    .get(recipient)
                    .cloned()
                    .flatten()
                    .context("quake requires each recipient's attachment")?
                    .extent;
                // The extent converts back from Bevy units to native units.
                let step = ((extent / BATTLE_SCALE) as i32 + 0xe0).min(0x76c) / 8;
                context
                    .branch(Some(recipient), 0)
                    .start(rock(step, MeshAssetId(0)))?;
            }
            if age == REVEAL_AGE {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, MESH_TICKS as u32)?,
        ))
    }
}
