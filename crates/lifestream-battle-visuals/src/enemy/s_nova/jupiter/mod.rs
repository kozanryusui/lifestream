//! Plays Super Nova's growing `JUPITER1` sphere and its vertex morph.
//!
//! The worker registers at main counter 711 and draws 139 times (ages
//! 0..=138, counters 711..=849) at the world origin, turned by native Euler
//! `(0, 0x800, 0)`. Its uniform Q12 scale on age `a` is
//! `trunc(min(a, 70) * 16384 / 70) + max(a - 70, 0) * 128`: 0 at age 0,
//! `0x4000` at age 70 and 25088 at age 138.
//!
//! # Vertex morph
//!
//! The vertices move between two executable poses `A` and `B`, indexed by
//! the model's shape index. Counter 470 sets the weight `w` to 0, so the mesh
//! starts at pose `A`. After the draws of ages 70..=77 the weight grows by
//! `trunc((256 - w) / 2)`: 128, 192, 224, 240, 248, 252, 254 and 255. Each
//! vertex is `A + ((B - A) * w >> 8)` with an arithmetic shift. The renderer
//! draws the frame after the update, so age 70 already shows weight 128.
//!
//! # Color
//!
//! Descriptor flags `0x00b6` keep each loaded material's blend. The request
//! controls 128..=252 all give RGB control 255, so source colors draw
//! unchanged.
//!
//! # Coordinate space
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * BATTLE_SCALE`; the
//! poses already include the descriptor multiplier 25.

mod data;

use super::stage;
use crate::native::world;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::MeshBlend;
use lifestream_battle::authoring::rotation::euler_zyx;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshMorph, MeshSource},
    recipe::{EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample},
};

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Identifies the `JUPITER1` mesh by its resource number 9.
const JUPITER: usize = 9;

/// Defines the main counter of the first draw.
const COUNTER: u32 = 711;

/// Defines the draws.
const DRAWS: i32 = 139;

/// Defines the age whose draw shows the first weight change.
const MORPH_AGE: i32 = 70;

/// Lists the Q8 weights in shape order: the start weight, then the value after each update.
const WEIGHTS: [i32; 9] = [0, 128, 192, 224, 240, 248, 252, 254, 255];

/// Declares `JUPITER1` with descriptor multiplier 25 and its computed morph shapes.
pub(super) const ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 25.0,
    morph: Some(MeshMorph::Computed(shapes)),
    ..MeshSource::new(JUPITER, "ff7/data/battle/jupiter1.rsd", MeshBlend::Source)
});

/// Returns the `JUPITER1` operation that starts on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    if counter != COUNTER {
        return Vec::new();
    }
    let rotation = euler_zyx(IVec3::new(0, 0x800, 0));
    let samples: Vec<MeshSample> = (0..DRAWS)
        .map(|age| {
            let scale = age.min(MORPH_AGE) * 16384 / MORPH_AGE + (age - MORPH_AGE).max(0) * 128;
            MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation,
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                // Shape k holds weight WEIGHTS[k]; age 70 shows the first update.
                shape: (age - MORPH_AGE + 1).clamp(0, WEIGHTS.len() as i32 - 1) as f32,
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    vec![EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(JUPITER),
        anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })]
}

/// Computes a shape for each weight of [`WEIGHTS`] from the poses `A` and `B`.
///
/// `source` holds the archive positions, one per shape index; the poses
/// replace them.
fn shapes(source: &[Vec3]) -> Result<Vec<Vec<Vec3>>> {
    let [start, end] = &data::POSES;
    ensure!(
        source.len() <= start.len(),
        "JUPITER1 has more shape indices than its morph poses"
    );
    Ok(WEIGHTS
        .iter()
        .map(|weight| {
            start
                .iter()
                .zip(end)
                .take(source.len())
                .map(|(a, b)| {
                    let [a, b] = [a, b]
                        .map(|[x, y, z]| IVec3::new(i32::from(*x), i32::from(*y), i32::from(*z)));
                    world(a + (((b - a) * weight) >> 8))
                })
                .collect()
        })
        .collect())
}
