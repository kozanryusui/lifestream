//! Plays Super Nova's ice cluster of main counter 616.
//!
//! The main callback builds the native Z turn `0x100` and registers three
//! kinds of workers next to the twin comet of [`super::comets`]:
//!
//! | Worker | Mesh | Native point | Pose | Draws |
//! | --- | --- | --- | --- | ---: |
//! | Ring | `S_RING1` (flags `0x40b1`, additive) | turned `(2000, 0, 0)` plus Z 2000: `(1847, 765, 2000)` | Euler `(0, 0x800, 0x100)` (`Rz * Ry * Rx`), Q12 scale `0x4f00` | 95 |
//! | Ice `i` in `0..32` | `ICE_1/2/3` by random `r % 3` | turned `(130i - 580, 2(r % 500) - 500, 2(r % 2500) + 1000)` | zero Euler, Q12 scale `0x1700` | `45 + (24i >> 4)` |
//! | Black child of each ice | `BOMB_1` (flags `0x00b1`, additive) | the ice point, 500 native units toward the camera | camera axes, Q12 scale `s` | until the twin comet ends |
//!
//! A fourth worker submits a request without a mesh for 95 draws and draws
//! nothing.
//!
//! The ice worker registers its child after its last draw; the child draws
//! first on that battle frame at scale 0. After each draw the child's scale
//! moves `s += trunc((0x1000 - s) / 4)` (0, 1024, 1792, ... up to 4093). The
//! child retires once the twin comet of counter 616 has ended, so its last draw
//! is at counter 710, the twin's last draw.
//!
//! The turn uses `cos = 3784` and `sin = 1567` (Q12): native `(x, y)` becomes
//! `(trunc((3784x - 1567y) / 4096), trunc((1567x + 3784y) / 4096))`.
//!
//! # Color
//!
//! The ring and the ice use request control 128 (RGB control 255): source
//! colors draw unchanged. The child sets a black tint, but flag `0x80` turns
//! its control 0 into RGB control 255, so it also draws unchanged.
//!
//! # Allowed differences
//!
//! - The ice meshes read their rotation from the newest black child's
//!   payload, whose Euler words the child never writes: they hold values that
//!   earlier pool occupants leave behind. Before the first child, they read
//!   zero. Lifestream uses zero for every draw (category a: uninitialized
//!   values).
//! - The child retires when the scheduler-state word of the twin's payload
//!   reads 0. Pool reuse and a twin born at scheduler index 0 can change that
//!   word; Lifestream ends every child with the twin (category a: shared-pool
//!   state). Depending on slot order the original child also draws first on
//!   the next frame or last on counter 711 (category c).
//! - Random values come from the invocation's random stream (category a).

use super::{planets::held, stage};
use crate::native::world;
use crate::random::rand15;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_zyx;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    recipe::{
        EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Identifies the `S_RING1` mesh by its resource number 4.
const RING: usize = 4;

/// Identifies the `ICE_1` mesh by its resource number 5; `ICE_2` and `ICE_3` follow.
const ICE: usize = 5;

/// Identifies the `BOMB_1` mesh by its resource number 8.
const BOMB: usize = 8;

/// Defines the main counter of the cluster.
const COUNTER: u32 = 616;

/// Defines the ring's draws, equal to the twin comet's draws.
const RING_DRAWS: usize = 95;

/// Defines the ice count.
const ICE_COUNT: i32 = 32;

/// Defines the main counter of the twin comet's last draw.
const TWIN_LAST: u32 = COUNTER + RING_DRAWS as u32 - 1;

/// Defines the black child's distance toward the camera in native units.
const CHILD_RADIAL: f32 = -500.0;

/// Declares `S_RING1` (descriptor flags `0x40b1`, additive) with descriptor multiplier 25.
pub(super) const RING_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 25.0,
    cull: false,
    ..MeshSource::new(
        RING,
        "ff7/data/battle/s_ring1.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Declares `ICE_1`.
pub(super) const ICE_1_ASSET: EffectAsset =
    EffectAsset::Mesh(ice(ICE, "ff7/data/battle/weapon/s_nova/ice_1.rsd"));

/// Declares `ICE_2`.
pub(super) const ICE_2_ASSET: EffectAsset =
    EffectAsset::Mesh(ice(ICE + 1, "ff7/data/battle/weapon/s_nova/ice_2.rsd"));

/// Declares `ICE_3`.
pub(super) const ICE_3_ASSET: EffectAsset =
    EffectAsset::Mesh(ice(ICE + 2, "ff7/data/battle/weapon/s_nova/ice_3.rsd"));

/// Declares `BOMB_1` (descriptor flags `0x00b1`, additive) with descriptor multiplier 25.
pub(super) const BOMB_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 25.0,
    ..MeshSource::new(
        BOMB,
        "ff7/data/battle/weapon/s_nova/bomb_1.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Declares an ice mesh: descriptor flags `0x00b6` keep each loaded material's blend.
const fn ice(asset: usize, descriptor: &'static str) -> MeshSource {
    MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Source)
    }
}

/// Returns the cluster operations that start on a main counter.
pub(super) fn operations(counter: u32, random: &mut SmallRng) -> Vec<EffectOperation> {
    if counter != COUNTER {
        return Vec::new();
    }
    let mut operations = vec![held(
        RING,
        turn(IVec3::new(2000, 0, 0)) + IVec3::new(0, 0, 2000),
        euler_zyx(IVec3::new(0, 0x800, 0x100)),
        0x4f00,
        RING_DRAWS,
        0,
    )];
    let mut roll = || rand15(random);
    for index in 0..ICE_COUNT {
        let y = 2 * (roll() % 500) - 500;
        let z = 2 * (roll() % 2500) + 1000;
        // The three Euler words that the ice worker never reads still consume random values.
        for _ in 0..3 {
            roll();
        }
        let variant = (roll() % 3) as usize;
        let draws = 45 + ((index * 24) >> 4);
        let point = turn(IVec3::new(130 * index - 580, y, z));
        operations.push(held(
            ICE + variant,
            point,
            Quat::IDENTITY,
            0x1700,
            draws as usize,
            0,
        ));
        operations.push(child(point, COUNTER + draws as u32 - 1));
    }
    operations
}

/// Turns a native point by the native Z angle `0x100` with the Q12 matrix.
fn turn(point: IVec3) -> IVec3 {
    IVec3::new(
        (3784 * point.x - 1567 * point.y) / 4096,
        (1567 * point.x + 3784 * point.y) / 4096,
        point.z,
    )
}

/// Builds the black child at a native point whose first draw is on main counter `first`.
///
/// The clip starts with the cluster; before `first` it holds scale 0, which
/// draws nothing, as does the child's own first draw.
fn child(point: IVec3, first: u32) -> EffectOperation {
    let mut scale = 0;
    let samples: Vec<MeshSample> = (COUNTER..=TWIN_LAST)
        .map(|counter| {
            let sample = MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                radial: CHILD_RADIAL * BATTLE_SCALE,
                ..MeshSample::IDENTITY
            };
            if counter >= first {
                scale += (0x1000 - scale) / 4;
            }
            sample
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(BOMB),
        anchor: EffectAnchor::frame(stage::FRAME, world(point)),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}
