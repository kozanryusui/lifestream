//! Plays Super Nova's `PLUTO` sphere and its breakup into 512 spinning triangles.
//!
//! The owner registers at main counter 481 and draws 83 times at the world
//! origin with zero rotation and Q12 scale `0x2000`:
//!
//! | Owner age | Main counter | Draw |
//! | ---: | ---: | --- |
//! | 0..=50 | 481..=531 | `PLUTO_1` (resource 1, descriptor flags `0x00b6`, multiplier 25) |
//! | 50 | 531 | After the draw: every triangle starts to move (active age 1), then integrates once |
//! | 51..=82 | 532..=563 | The 512 triangles of the executable geometry with `PLUTO_1.TIM` |
//!
//! The breakup geometry has the shape of the `PLUTO_1` mesh in native model
//! units after the multiplier 25. Its triangles draw opaque (command `0x24`)
//! with RGB 128, which leaves the texture unchanged. No face is culled.
//!
//! # Fragment motion
//!
//! | Rule | Value |
//! | --- | --- |
//! | Velocity at activation | First source corner `/ 2`, truncated per axis |
//! | Integration after each draw from age 50 | `d = i16(d + v)`, then `v = i16(v - trunc(v / 10))`, active age `+1` |
//! | Face at active age `a` | Turned by native Euler `(i16(a << 8), i16(a << 7), 0)` (`Rx * Ry * Rz`) about its truncated centroid `c`, then placed at `c + d` |
//!
//! The owner draws before it integrates, so owner age `51 + k` draws active
//! age `2 + k` after `k + 1` integrations. Faces keep their size and draw
//! through the last owner age. The original also ranks the 512 triangles by
//! distance from native `(0, 0, 10000)`, but every triangle starts at the same
//! age, so the order has no visible effect.
//!
//! # Coordinate space
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * BATTLE_SCALE`; the
//! owner's Q12 scale `0x2000` doubles the mesh and every displacement about the
//! world origin.

mod data;

use super::stage;
use crate::native::{native, word, world};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, MeshSource},
    recipe::{
        EffectAnchor, EffectOperation, FragmentFace, FragmentFade, FragmentPath, FragmentPose,
        FragmentRecipe, FragmentSnapshot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
    },
};
use lifestream_render::model::ModelDepth;

use anyhow::{bail, ensure, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Identifies the `PLUTO_1` mesh by its resource number 1.
const PLUTO: usize = 1;

/// Identifies the breakup geometry by its texture descriptor number `0x27`.
const BREAKUP: usize = 0x27;

/// Defines the main counter of the owner's first draw.
const COUNTER: u32 = 481;

/// Defines the owner's intact draws: ages 0..=50.
const INTACT_DRAWS: usize = 51;

/// Defines the owner's fragment draws: ages 51..=82.
const FRAGMENT_DRAWS: u16 = 32;

/// Defines the owner's Q12 scale.
const SCALE: i32 = 0x2000;

/// Defines the triangle count of the breakup geometry.
const TRIANGLES: usize = 512;

/// Declares `PLUTO_1` (descriptor flags `0x00b6`) with descriptor multiplier 25.
///
/// Descriptor flags 0x00b6 keep each loaded material's blend.
pub(super) const PLUTO_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 25.0,
    ..MeshSource::new(PLUTO, "ff7/data/battle/pluto_1.rsd", MeshBlend::Source)
});

/// Declares the breakup geometry with `PLUTO_1.TIM`.
pub(super) const BREAKUP_ASSET: EffectAsset = EffectAsset::Lmd(LmdSource {
    asset: MeshAssetId(BREAKUP),
    mesh: LmdGeometry::Table(&data::PLUTO),
    uv_size: None,
    held_quads: 0,
    texture: Some("ff7/data/battle/pluto_1.tex"),
    shape: None,
    scale: 1.0,
    blend: EffectBlend::Opaque,
    depth: ModelDepth::Automatic,
    palette: 0,
});

/// Returns the `PLUTO` operations that start on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    if counter == COUNTER {
        let sample = MeshSample {
            transform: Transform::from_scale(Vec3::splat(Q12(SCALE).to_f32())),
            ..MeshSample::IDENTITY
        };
        return vec![EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(PLUTO),
            anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
            animation: MeshAnimation::Samples(vec![sample; INTACT_DRAWS].into()),
            ..MeshRecipe::DEFAULT
        })];
    }
    if counter == COUNTER + INTACT_DRAWS as u32 {
        let mut recipe = FragmentRecipe::new(BREAKUP, FRAGMENT_DRAWS);
        recipe.snapshot = FragmentSnapshot::Geometry {
            anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
            offset: Vec3::ZERO,
            shape: 0.0,
        };
        recipe.scale = Q12(SCALE).to_f32();
        recipe.motion.path = Some(&BREAKUP_PATH);
        recipe.release.mode = FragmentFade::Constant;
        return vec![EffectOperation::Fragments(recipe)];
    }
    Vec::new()
}

/// Poses the breakup triangles from their first corners.
#[derive(Debug)]
struct Breakup;

/// Supplies the breakup path.
static BREAKUP_PATH: Breakup = Breakup;

impl FragmentPath for Breakup {
    fn poses(
        &self,
        faces: &[FragmentFace],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(
            faces.len() == TRIANGLES,
            "Super Nova expects the 512 PLUTO triangles"
        );
        let mut poses = Vec::with_capacity(faces.len());
        for face in faces {
            // Table triangles load with reversed corner order; source corner 0 is the last.
            let [third, second, first] = face.corners.as_slice() else {
                bail!("Super Nova breakup face is no triangle");
            };
            let corners = [native(*first), native(*second), native(*third)];
            // The centroid truncates toward zero on each axis.
            let centroid = (corners[0] + corners[1] + corners[2]) / 3;
            let pivot = world(centroid);
            let mut velocity = corners[0] / 2;
            let mut displacement = IVec3::ZERO;
            let mut face_poses = Vec::with_capacity(usize::from(FRAGMENT_DRAWS));
            for draw in 0..i32::from(FRAGMENT_DRAWS) {
                // Each draw follows one more integration of the signed words.
                displacement = (displacement + velocity).as_i16vec3().as_ivec3();
                velocity = (velocity - velocity / 10).as_i16vec3().as_ivec3();
                let age = 2 + draw;
                let spin = euler_xyz(IVec3::new(word(age << 8), word(age << 7), 0));
                // The original turns each corner about the truncated centroid; the
                // pose turns about the exact centroid, so the pivot shift turns too.
                let local = world(centroid + displacement) + spin * (face.centroid - pivot);
                face_poses.push(FragmentPose {
                    translation: local - face.centroid,
                    rotation: spin,
                    scale: Vec3::ONE,
                    darkness: 0.0,
                    texture_offset: Vec2::ZERO,
                });
            }
            poses.push(face_poses);
        }
        Ok(poses)
    }
}
