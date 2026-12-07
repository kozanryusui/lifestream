//! Plays Super Nova's black `FLASH_1` pulses and the thirty `LINE_1` bursts.
//!
//! Every pulse sits at the world origin in camera axes: the original
//! transforms the origin by the battle view and builds the orientation in
//! camera space. Both meshes use descriptor flags `0x00b1` (additive).
//!
//! | Main counter | Mesh | Draws | Q12 scale on age `a` | Q12 control on age `a` |
//! | ---: | --- | ---: | --- | --- |
//! | 531 | `FLASH_1` | 30 | `sin(34a) * 0x3000 >> 12` on every axis | `sin(34a)` |
//! | 811..=840 | `LINE_1`, one per counter | 45 | X `sin(45a) * A >> 12`, Y and Z `0x7f00` | `sin(22a)` |
//! | 831 | `FLASH_1` | 20 | `sin(51a) * 0x7f00 >> 12` on every axis | 0 |
//!
//! Angles use `0x1000` units per turn. Each `LINE_1` draws three random
//! values at birth: the camera-local Euler X `0x200 - (r & 0x3ff)`, the
//! Euler Z `r & 0xfff` (Euler Y 0, `Rz * Ry * Rx` builder) and the
//! amplitude `A = 0x6000 + r % 0x1f00`, with 15-bit random words `r`.
//!
//! # Color
//!
//! Request flag `0x80` converts a control `c` below `0x1000` to RGB control
//! `255 - (c >> 4)`, and larger controls to 0. Every draw sets the packed
//! tint to black, so a vertex shows `source * control / 255`.
//!
//! # Allowed differences
//!
//! - The random values come from the invocation's random stream (category a:
//!   randomness details).

use super::stage;

use crate::random::rand15;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_zyx;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    recipe::{
        EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample,
    },
};

use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::ops::RangeInclusive;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Identifies the `LINE_1` mesh by its resource number `0x0a`.
const LINE: usize = 0x0a;

/// Identifies the `FLASH_1` mesh by its resource number `0x0b`.
const FLASH: usize = 0x0b;

/// Declares `LINE_1` (descriptor flags `0x00b1`, additive) with descriptor multiplier 50.
///
/// Descriptor flags 0x00b1 select additive blending; parameter 50 is the multiplier.
pub(super) const LINE_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 50.0,
    ..MeshSource::new(
        LINE,
        "ff7/data/battle/weapon/s_nova/line_1.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Declares `FLASH_1` (descriptor flags `0x00b1`, additive) with descriptor multiplier 100.
pub(super) const FLASH_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 100.0,
    ..MeshSource::new(
        FLASH,
        "ff7/data/battle/weapon/s_nova/flash_1.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Defines the main counter of the first `FLASH_1` pulse.
const FIRST_FLASH: u32 = 531;

/// Defines the main counters of the `LINE_1` births.
const LINES: RangeInclusive<u32> = 811..=840;

/// Defines the main counter of the second `FLASH_1` pulse.
const SECOND_FLASH: u32 = 831;

/// Defines the Q12 Y and Z scale of each `LINE_1`.
const LINE_DEPTH_SCALE: i32 = 0x7f00;

/// Returns the pulse operations that start on a main counter.
pub(super) fn operations(counter: u32, random: &mut SmallRng) -> Vec<EffectOperation> {
    let mut operations = Vec::new();
    if counter == FIRST_FLASH {
        operations.push(pulse(
            FLASH,
            Quat::IDENTITY,
            (0..30)
                .map(|age| {
                    let sine = TRIG.sin(Angle(age * 34));
                    (Vec3::splat(sine.mul(0x3000) as f32), sine.0)
                })
                .collect(),
        ));
    }
    if LINES.contains(&counter) {
        let mut roll = || rand15(random);
        let x = 0x200 - (roll() & 0x3ff);
        let z = roll() & 0xfff;
        let amplitude = 0x6000 + roll() % 0x1f00;
        operations.push(pulse(
            LINE,
            euler_zyx(IVec3::new(x, 0, z)),
            (0..45)
                .map(|age| {
                    let width = TRIG.sin(Angle(age * 45)).mul(amplitude);
                    (
                        Vec3::new(
                            width as f32,
                            LINE_DEPTH_SCALE as f32,
                            LINE_DEPTH_SCALE as f32,
                        ),
                        TRIG.sin(Angle(age * 22)).0,
                    )
                })
                .collect(),
        ));
    }
    if counter == SECOND_FLASH {
        operations.push(pulse(
            FLASH,
            Quat::IDENTITY,
            (0..20)
                .map(|age| (Vec3::splat(TRIG.sin(Angle(age * 51)).mul(0x7f00) as f32), 0))
                .collect(),
        ));
    }
    operations
}

/// Builds a camera-axis pulse at the world origin.
///
/// `rotation` is the camera-local orientation; `draws` lists each draw's Q12
/// scale and Q12 control.
fn pulse(mesh: usize, rotation: Quat, draws: Vec<(Vec3, i32)>) -> EffectOperation {
    let samples: Vec<MeshSample> = draws
        .into_iter()
        .map(|(scale, control)| MeshSample {
            transform: Transform {
                translation: Vec3::ZERO,
                rotation,
                scale: scale / 4096.0,
            },
            display_mix: color::keep(color::inverse_level(control)),
            ..MeshSample::IDENTITY
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}
