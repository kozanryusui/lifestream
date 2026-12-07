//! Draws Super Nova's fixed `EARTH_2` mesh on main counters 1258..1376.
//!
//! Main counter 1258 starts a worker that draws `EARTH_2` for 119 battle
//! frames at native point `(0, 0, 3500)` with native Euler `(0, 0xc00, 0)`
//! and Q12 scale `2048`, composed with the battle view. Control 128 converts
//! to RGB control 255, so the mesh keeps its source colors.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * BATTLE_SCALE` at the
//! stage frame's world origin.

use super::stage;

use lifestream_battle::authoring::asset::MeshBlend;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    recipe::{EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample},
    BATTLE_SCALE,
};

use bevy::prelude::*;

/// Identifies `EARTH_2` (resource `0x1e`) in the `0x5000` range of this task.
const EARTH: usize = 0x501e;

/// Declares `EARTH_2` (descriptor flags `0x00b6`).
pub(super) const EARTH_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 25.0,
    texture_directory: Some("ff7/data/battle"),
    ..MeshSource::new(
        EARTH,
        "ff7/data/battle/weapon/s_nova/earth_2.rsd",
        MeshBlend::Source,
    )
});

/// Defines the main counter of the first draw.
const FIRST_COUNTER: u32 = 1258;

/// Defines the draw count.
const DRAWS: u16 = 119;

/// Returns the Earth operation that starts on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    if counter != FIRST_COUNTER {
        return Vec::new();
    }
    let sample = MeshSample {
        transform: Transform {
            // Native (0, 0, 3500) converts to Bevy (0, 0, -35).
            translation: Vec3::new(0.0, 0.0, -3500.0 * BATTLE_SCALE),
            rotation: euler_yxz(IVec3::new(0, 0xc00, 0)),
            // Q12 scale 2048 is 0.5.
            scale: Vec3::splat(0.5),
        },
        ..MeshSample::IDENTITY
    };
    vec![EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(EARTH),
        anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
        animation: MeshAnimation::Tween {
            ticks: DRAWS,
            from: sample.clone(),
            to: sample,
            color_delay: 0,
        },
        ..MeshRecipe::DEFAULT
    })]
}
