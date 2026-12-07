//! Builds DIA2's finish: the `SAILESS` mesh that spins open in front of the first recipient.
//!
//! On finish age 0 the finish saves the first recipient's attachment 0 `P`,
//! its native yaw `y` and its native extent, and plays sound `0x54` at the
//! recipients' center. With `R = min(extent + 0xe0, 0x76c)`,
//! `S = min(R, 0x4f2)` and the scale step `trunc(trunc(S * 4096 / 250) / 8)`,
//! the mesh draws ages `0..=28` at `P + Ry(y) * (0, 0, -d)` with native Euler
//! `(0, y, z)` and Q12 scale `s`, starting from `d = R`, `z = 0`, `s = 0`.
//!
//! | Mesh age | Draw | After the draw |
//! | --- | --- | --- |
//! | 0..=7 | Opaque descriptor. | `z += 0x200`, `s` grows by the scale step. |
//! | 8..=11 | Opaque descriptor. | Holds. |
//! | 12..=28 | Additive descriptor, control `0x80 - 8 * (age - 12)`. | `d -= trunc(R / 16)`. |
//!
//! The first recipient's result reveals on mesh age 20.

use super::FacingPose;
use crate::native::word;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::behavior::Timeline;
use lifestream_battle::authoring::{
    behavior::EffectContext,
    color,
    recipe::{EffectOperation, MeshAssetId, MeshSample, SoundPlacement, SoundRecipe},
};

use anyhow::Result;

/// Identifies the opaque `SAILESS` descriptor.
pub(super) const SAIL: MeshAssetId = MeshAssetId(2);

/// Identifies the additive `SAILESS` descriptor.
pub(super) const FADING_SAIL: MeshAssetId = MeshAssetId(3);

/// Defines the mesh age that switches to the additive descriptor.
const FADE_AGE: usize = 12;

/// Defines the finish age that reveals the first recipient.
const REVEAL_AGE: u32 = 20;

/// Defines the finish age after the last draw at age 28.
const END_AGE: u32 = 29;

/// Starts the operations of finish age `age` and reports whether the finish has ended.
///
/// `now` is the owner age; the additive clip goes to `pending` with its owner start age.
pub(super) fn tick(
    context: &mut EffectContext,
    age: u32,
    now: u32,
    pending: &mut Timeline,
) -> Result<bool> {
    if age == 0 {
        let pose = FacingPose::first(context)?;
        let reach = (pose.extent + 0xe0).min(0x76c);
        let distance_step = reach / 16;
        let size = reach.min(0x4f2);
        let scale_step = Q12::ratio(size, 250).0 / 8;
        let mut distance = reach;
        let mut angle = 0;
        let mut scale = 0;
        let samples: Vec<MeshSample> = (0..=28)
            .map(|age| {
                let control = if age < FADE_AGE as i32 {
                    0x80
                } else {
                    0x80 - 8 * (age - FADE_AGE as i32)
                };
                let sample = MeshSample {
                    display_mix: color::keep(color::modulation(control)),
                    ..pose.sample(distance, angle, scale)
                };
                if age < 8 {
                    angle += 0x200;
                    scale = word(scale + scale_step);
                } else if age >= FADE_AGE as i32 {
                    distance = word(distance - distance_step);
                }
                sample
            })
            .collect();
        let (opaque, fading) = samples.split_at(FADE_AGE);
        let mut branch = context.branch(Some(0), 0);
        branch.start(EffectOperation::sound(SoundRecipe {
            sound: 0x54,
            placement: SoundPlacement::Recipients,
        }))?;
        branch.start(super::world_clip(SAIL, opaque.to_vec()))?;
        pending.at(
            now + FADE_AGE as u32,
            Some(0),
            super::world_clip(FADING_SAIL, fading.to_vec()),
        );
    }
    if age == REVEAL_AGE {
        context.reveal_recipients()?;
    }
    Ok(age >= END_AGE)
}
