//! Declares the four camera-facing bubble meshes that Biora and Bioga draw.
//!
//! The executable compiles the bubbles as loose geometry with textured quads.
//! Each bubble wobbles: before every draw, vertex `i` of a bubble at age `a`
//! takes native X `x + (sin(i * 500 + a * 300) * 50 >> 12)` from its
//! immutable source, where `sin` returns `round(sin(angle) * 0x1000)` for
//! angles in units of `0x1000` per turn. The [`data`] pose tables hold these
//! positions for ages 0..=34; shape weight `a` selects age `a`.
//!
//! # Usage in lifestream
//!
//! Bubbles of the same variant share their vertex buffer in the original, so
//! simultaneous bubbles of a variant take the wobble of the last one drawn.
//! Lifestream deforms each bubble on its own age.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, ShapeSource},
    recipe::MeshAssetId,
    table::MeshTable,
};
use lifestream_render::model::ModelDepth;

mod data;

/// Defines the number of wobble ages held for each bubble.
pub(super) const BUBBLE_AGES: usize = 35;

/// Lists the shapes of variant 0 in age order.
static SHAPES_0: [&[[i16; 3]]; BUBBLE_AGES] = shapes(&data::POSES_0);

/// Lists the shapes of variant 1 in age order.
static SHAPES_1: [&[[i16; 3]]; BUBBLE_AGES] = shapes(&data::POSES_1);

/// Lists the shapes of variant 2 in age order.
static SHAPES_2: [&[[i16; 3]]; BUBBLE_AGES] = shapes(&data::POSES_2);

/// Lists the shapes of variant 3 in age order.
static SHAPES_3: [&[[i16; 3]]; BUBBLE_AGES] = shapes(&data::POSES_3);

/// Lists references to each age's positions in age order.
const fn shapes<const VERTICES: usize>(
    poses: &'static [[[i16; 3]; VERTICES]; BUBBLE_AGES],
) -> [&'static [[i16; 3]]; BUBBLE_AGES] {
    let mut shapes: [&'static [[i16; 3]]; BUBBLE_AGES] = [&[]; BUBBLE_AGES];
    let mut age = 0;
    while age < BUBBLE_AGES {
        shapes[age] = &poses[age];
        age += 1;
    }
    shapes
}

/// Declares bubble `variant` in `0..4` as mesh `asset`, textured by the VFS image `texture`.
///
/// The bubbles draw with additive blending. Out-of-range variants select variant 3.
pub(super) const fn bubble(asset: usize, variant: usize, texture: &'static str) -> EffectAsset {
    let (mesh, shapes): (&'static MeshTable, &'static [&'static [[i16; 3]]]) = match variant {
        0 => (&data::BUBBLE_0, &SHAPES_0),
        1 => (&data::BUBBLE_1, &SHAPES_1),
        2 => (&data::BUBBLE_2, &SHAPES_2),
        _ => (&data::BUBBLE_3, &SHAPES_3),
    };
    EffectAsset::Lmd(LmdSource {
        asset: MeshAssetId(asset),
        mesh: LmdGeometry::Table(mesh),
        uv_size: None,
        held_quads: 0,
        texture: Some(texture),
        shape: Some(ShapeSource::Cycle(shapes)),
        scale: 1.0,
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        palette: 0,
    })
}
