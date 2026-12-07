//! Declares Dolphin Blow's embedded water geometry and builds its clips.
//!
//! The executable holds the water as 586 Gouraud triangles over 295 vertices
//! with thirteen vertex shapes ([`data`]); the triangles keep their colors and
//! corner order in every shape. The water draws shape `min(age, 12)` on ages
//! `0..=20`. Its triangles draw opaque while the fade toward black is zero and
//! semi-transparent after that; Lifestream draws the semi-transparent ages
//! additively, as for the other untextured Tifa triangles.
//!
//! # Motion
//!
//! With the water extent `e` in native units, the geometry starts
//! `trunc(400 * e / 256)` native units above the water frame's origin and
//! moves toward Tifa's model point 1 by a twentieth of the frame offset per
//! frame. Native Y speed starts at `-trunc(480 * e / 256)` (upward) and
//! acceleration at `trunc(60 * e / 256)`. After each draw the speed adds the
//! acceleration, a positive (downward) speed keeps a quarter, and the
//! acceleration adds its truncated fourteenth. From age 8 the native pitch adds
//! a speed that starts at 5 and grows by 5 per frame. The rotation is native
//! `Ry(yaw + 0x800) * Rx(pitch)` for Tifa's yaw; the uniform Q12 scale is
//! `16 * e`. From age 14 the colors mix toward black by `trunc(0x1000 / 6) * (age - 14)`.
//!
//! # Differences from the original
//!
//! - The original starts the height from a payload word that its callback slot
//!   kept from an earlier effect and subtracts `trunc(400 * e / 256)` from it.
//!   Lifestream starts from zero (uninitialized values).

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, ShapeSource},
    recipe::{EffectAnchor, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use bevy::prelude::*;
use std::f32::consts::PI;

mod data;

/// Defines the number of water vertex shapes.
const SHAPE_COUNT: usize = 13;

/// Lists the water vertex shapes in age order.
static SHAPES: [&[[i16; 3]]; SHAPE_COUNT] = shapes();

/// Lists references to the shape-0 positions and the twelve later shapes.
const fn shapes() -> [&'static [[i16; 3]]; SHAPE_COUNT] {
    let mut shapes: [&'static [[i16; 3]]; SHAPE_COUNT] = [&data::WATER_POSITIONS; SHAPE_COUNT];
    let mut index = 1;
    while index < SHAPE_COUNT {
        shapes[index] = &data::SHAPES[index - 1];
        index += 1;
    }
    shapes
}

/// Declares the water geometry as mesh `asset` with the material blend `blend`.
pub(super) const fn asset(asset: usize, blend: EffectBlend) -> EffectAsset {
    EffectAsset::Lmd(LmdSource {
        asset: MeshAssetId(asset),
        mesh: LmdGeometry::Table(&data::WATER),
        uv_size: None,
        held_quads: 0,
        texture: None,
        shape: Some(ShapeSource::Cycle(&SHAPES)),
        scale: 1.0,
        blend,
        depth: ModelDepth::Automatic,
        palette: 0,
    })
}

/// Defines the opaque and the additive water clips at `anchor` for water extent `extent`.
///
/// `anchor` is the water frame: its origin is the start point on the ground,
/// its axes follow Tifa's facing and Tifa's model point 1 lies `distance`
/// world units behind it along local -Z. The opaque clip draws ages 0..=14
/// with mesh `opaque`; the additive clip with mesh `additive` stays black
/// through age 14 and draws ages 15..=20.
pub(super) fn clips(
    extent: i32,
    distance: f32,
    anchor: EffectAnchor,
    opaque: usize,
    additive: usize,
) -> [MeshRecipe; 2] {
    // The speed toward point 1 is a twentieth of the native frame offset, truncated.
    let approach = (distance / BATTLE_SCALE / 20.0).trunc() * BATTLE_SCALE;
    let scale = Q12(16 * extent).to_f32();
    let mut height = -(400 * extent / 256);
    let mut speed = -(480 * extent / 256);
    let mut acceleration = 60 * extent / 256;
    let (mut pitch, mut turn) = (0, 5);
    let mut samples = Vec::with_capacity(21);
    for age in 0..21 {
        let mix = if age < 14 {
            0
        } else {
            (0x1000 / 6) * (age - 14)
        };
        // Native (x, y, z) converts to Bevy (x, -y, -z); native pitch keeps its sign
        // and the native half turn about Y is a Bevy half turn.
        let rotation = Quat::from_rotation_y(PI) * Quat::from_rotation_x(Angle(pitch).radians());
        samples.push(MeshSample {
            transform: Transform::from_translation(Vec3::new(
                0.0,
                -height as f32 * BATTLE_SCALE,
                -approach * age as f32,
            ))
            .with_rotation(rotation)
            .with_scale(Vec3::splat(scale)),
            display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(mix).to_f32()),
            shape: age.min(SHAPE_COUNT as i32 - 1) as f32,
            ..MeshSample::IDENTITY
        });
        height += speed;
        speed += acceleration;
        if speed > 0 {
            speed >>= 2;
        }
        acceleration += acceleration / 14;
        if age > 7 {
            pitch += turn;
            turn += 5;
        }
    }
    let opaque_samples: Vec<MeshSample> = samples.iter().take(15).cloned().collect();
    let additive_samples: Vec<MeshSample> = samples
        .iter()
        .enumerate()
        .map(|(age, sample)| MeshSample {
            display_mix: if age < 15 {
                Vec4::new(0.0, 0.0, 0.0, 1.0)
            } else {
                sample.display_mix
            },
            ..sample.clone()
        })
        .collect();
    [(opaque, opaque_samples), (additive, additive_samples)].map(|(mesh, samples)| MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: anchor.clone(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}
