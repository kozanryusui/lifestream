//! Plays Super Nova's morphing Sun and its `CORONA_1` shell on main counters 991..1010.
//!
//! Main counter 990 sets the Sun pose to one third between poses 0 and 1.
//! Main counter 991 plays sound `0x17f` on channel 1 and starts a worker that
//! draws `SUN_1` and `CORONA_1` for 20 battle frames at the world origin.
//!
//! # Morph
//!
//! After each draw the worker advances its age `n` to `1..=19` and writes
//! every shape index `i` of the Sun as
//! `pose[q][i] + trunc((pose[q + 1][i] - pose[q][i]) * r / 3)` with
//! `q = n / 3` and `r = n % 3`. Draws show the positions after the update of
//! the same battle frame, so draw `a` shows `n = min(a + 1, 19)`. Pose 7 is
//! a target of the last step only. The 640 split vertices of `SUN_1` map to
//! the 624 pose records through the mesh's shape-index table.
//!
//! | Mesh | Native Euler | Q12 scale | Color |
//! | --- | --- | --- | --- |
//! | `SUN_1` (descriptor 25) | `(0, 0xfc00, 0)` | `0x4000` | Control `127 + (sin(age * 46) * 128 >> 12)`: RGB control 254 at age 0, 255 after it |
//! | `CORONA_1` (descriptor 25, additive) | `(0, 0x800, 0)` | `0x3c00` | RGB control 255 |
//!
//! RGB control `k` keeps `k / 255` of the source color and mixes the rest
//! toward the packed tint, which is black on this frame.
//!
//! # Coordinate space
//!
//! The meshes sit at the world origin of the stage frame. Native rotations
//! convert to Bevy with `euler_yxz`; native positions `(x, y, z)` convert
//! to Bevy `(x, -y, -z) * BATTLE_SCALE`.

mod data;

use super::stage;
use crate::native::world;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshMorph, MeshSource},
    recipe::{
        EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        SoundRecipe, SoundVoice,
    },
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;

const SUN_SOUND: u16 = 0x17f;

/// Identifies `SUN_1` (resource `0x12`) in the `0x5000` range of this task.
const SUN: usize = 0x5012;

/// Identifies `CORONA_1` (resource `0x13`) in the `0x5000` range of this task.
const CORONA: usize = 0x5013;

/// Defines the main counter of the first Sun draw.
const FIRST_COUNTER: u32 = 991;

/// Defines the draw count of the Sun worker.
const DRAWS: i32 = 20;

/// Defines the last morph age `n`.
const LAST_STEP: usize = 19;

/// Declares `SUN_1` (descriptor flags `0x00b6`) with the computed pose steps.
pub(super) const SUN_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 25.0,
    texture_directory: Some("ff7/data/battle"),
    morph: Some(MeshMorph::Computed(steps)),
    ..MeshSource::new(
        SUN,
        "ff7/data/battle/weapon/s_nova/sun_1.rsd",
        MeshBlend::Source,
    )
});

/// Declares `CORONA_1` (descriptor flags `0x00b1`, additive).
pub(super) const CORONA_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 25.0,
    ..MeshSource::new(
        CORONA,
        "ff7/data/battle/corona_1.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Returns the Sun operations that start on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    if counter != FIRST_COUNTER {
        return Vec::new();
    }
    let sun = (0..DRAWS)
        .map(|age| {
            let control = 127 + Trig::F32Trunc.sin(Angle(age * 46)).mul(128);
            MeshSample {
                transform: transform(0xfc00_u16 as i16, 0x4000),
                display_mix: color::keep(color::modulation(control)),
                // Shape k holds age n = k + 1.
                shape: (age as usize).min(LAST_STEP - 1) as f32,
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    let corona = (0..DRAWS)
        .map(|_| MeshSample {
            transform: transform(0x800, 0x3c00),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    vec![
        // Mode 0x28 plays on channel 1.
        EffectOperation::Sound {
            voice: SoundVoice::Channel(SoundChannel::Channel1),
            recipe: SoundRecipe::center(SUN_SOUND),
        },
        mesh(SUN, sun),
        mesh(CORONA, corona),
    ]
}

/// Returns the origin transform with native Y angle `angle` and Q12 scale `scale`.
fn transform(angle: i16, scale: i32) -> Transform {
    Transform {
        rotation: euler_yxz(IVec3::new(0, i32::from(angle), 0)),
        scale: Vec3::splat(Q12(scale).to_f32()),
        ..Transform::IDENTITY
    }
}

/// Builds a mesh at the stage frame's world origin from its draw samples.
fn mesh(asset: usize, samples: Vec<MeshSample>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(asset),
        anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Computes the Sun positions of morph ages 1..=19, one shape per age.
///
/// Positions are native values after the descriptor multiplier, so they
/// convert to Bevy `(x, -y, -z) * BATTLE_SCALE` like the source positions.
fn steps(positions: &[Vec3]) -> Result<Vec<Vec<Vec3>>> {
    ensure!(
        positions.len() <= data::POSES[0].len(),
        "Super Nova Sun has more shape indices than its poses"
    );
    (1..=LAST_STEP)
        .map(|step| {
            let (from, to) = (
                data::POSES.get(step / 3).context("Sun pose is absent")?,
                data::POSES
                    .get(step / 3 + 1)
                    .context("Sun pose is absent")?,
            );
            let remainder = (step % 3) as i32;
            Ok(from
                .iter()
                .zip(to)
                .take(positions.len())
                .map(|(from, to)| {
                    // Integer division truncates toward zero, also for negative differences.
                    let from = IVec3::from_array(from.map(i32::from));
                    let to = IVec3::from_array(to.map(i32::from));
                    let step = from + (to - from) * remainder / 3;
                    world(step)
                })
                .collect())
        })
        .collect()
}
