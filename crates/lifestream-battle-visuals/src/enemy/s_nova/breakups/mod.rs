//! Plays Super Nova's MERCURY and VENUS breakups on main counters 1078..1257.
//!
//! Each breakup draws its intact descriptor mesh on worker ages 0..30, then
//! its 320 triangles from an executable mesh as fragments on ages 31..89.
//!
//! | Main counter | Intact mesh | Fragment mesh and texture | Native point | Native Euler | Ordering anchor |
//! | --- | --- | --- | --- | --- | --- |
//! | 1078 | `MERCURY2.RSD` | [`data::MERCURY`], `MERCURY2.TIM` | `(0, 0, 900)` | `(0, 0xc00, 0)` | `(0, 0, 32000)` turned by native Euler `(0, 0xc00, 0)` |
//! | 1168 | `VENUS_1.RSD` | [`data::VENUS`], `VENUS_1.TIM` | `(0, 0, 1650)` | `(0, 0x800, 0)` | `(0, 0, -32000)` turned by native Euler `(0, 0x800, 0)` |
//!
//! Both use Q12 scale `1024` composed with the battle view.
//!
//! # Fragment rules
//!
//! | Rule | Value |
//! | --- | --- |
//! | Ordering | Each selection takes the unused triangle with the smallest wrapping squared distance from the anchor, measured at `(first corner + scratch + scratch) / 3`; ties keep the lower index |
//! | Velocity | Set on age 30 for every triangle: the first corner divided by 2 with truncation |
//! | Activation | Sorted triangles `20j..20j + 20` get active age 1 on age `30 + j` for `j` in `0..16` |
//! | Integration | After activation on ages 30..89, each active triangle adds its velocity to its displacement, loses `trunc(v / 10)` of the velocity and adds 1 to its active age; all values wrap as signed words |
//! | Face at active age `a` | Turned by native Euler `(a << 8, a << 7, 0)` (`Rx * Ry * Rz`) about its truncated centroid, then moved by its displacement |
//!
//! Draw `t` shows the state after the updates of ages 30..t-1. Inactive
//! triangles draw unchanged. Fragments draw opaque with neutral gray 128.
//! The worker draws the intact mesh in its ordinary colors.
//!
//! # Coordinate space
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * BATTLE_SCALE` at the
//! stage frame's world origin; native rotations convert with `euler_yxz`
//! and `euler_xyz`.
//!
//! # Allowed differences
//!
//! - Ordering reads two scratch vectors that earlier draws leave behind;
//!   Lifestream uses zero vectors (category a: shared-buffer state).

mod data;

use super::stage;
use crate::native::{native, word, world, wrap};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, MeshSource},
    recipe::{
        EffectAnchor, EffectOperation, FragmentFace, FragmentFade, FragmentPath, FragmentPose,
        FragmentRecipe, FragmentSnapshot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
    },
    table::MeshTable,
};
use lifestream_render::model::ModelDepth;

use anyhow::{bail, ensure, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Identifies `MERCURY2.RSD` (resource `0x1c`) in the `0x5000` range of this task.
const MERCURY: usize = 0x501c;

/// Identifies the MERCURY fragment mesh (texture resource `0x29`).
const MERCURY_FRAGMENTS: usize = 0x5029;

/// Identifies `VENUS_1.RSD` (resource `0x1d`).
const VENUS: usize = 0x501d;

/// Identifies the VENUS fragment mesh (texture resource `0x2b`).
const VENUS_FRAGMENTS: usize = 0x502b;

/// Declares `MERCURY2.RSD` (descriptor flags `0x00b6`).
pub(super) const MERCURY_ASSET: EffectAsset = intact(MERCURY, "ff7/data/battle/mercury2.rsd");

/// Declares `VENUS_1.RSD` (descriptor flags `0x00b6`).
pub(super) const VENUS_ASSET: EffectAsset = intact(VENUS, "ff7/data/battle/venus_1.rsd");

/// Declares the MERCURY fragment triangles with `MERCURY2.TIM` (flags `0x7c3c`, opaque).
pub(super) const MERCURY_FRAGMENT_ASSET: EffectAsset = fragments(
    MERCURY_FRAGMENTS,
    &data::MERCURY,
    "ff7/data/battle/mercury2.tex",
);

/// Declares the VENUS fragment triangles with `VENUS_1.TIM` (flags `0x7c3c`, opaque).
pub(super) const VENUS_FRAGMENT_ASSET: EffectAsset =
    fragments(VENUS_FRAGMENTS, &data::VENUS, "ff7/data/battle/venus_1.tex");

/// Defines the intact draws: ages 0..=30.
const INTACT_DRAWS: u16 = 31;

/// Defines the fragment draws: ages 31..=89.
const FRAGMENT_DRAWS: u16 = 59;

/// Defines the worker age that sets the velocities and activates the first group.
const BREAK_AGE: i32 = 30;

/// Defines the triangles that each activating age adds.
const GROUP: usize = 20;

/// Defines the triangle count of each fragment mesh.
const TRIANGLES: usize = 320;

/// Defines the Q12 owner scale `1024` as a factor.
const SCALE: f32 = Q12(1024).to_f32();

/// Holds a breakup registration of the main callback.
#[derive(Debug)]
struct Breakup {
    /// Main counter of the first intact draw.
    counter: u32,
    /// Intact mesh asset.
    intact: usize,
    /// Fragment mesh asset.
    fragments: usize,
    /// Native world point.
    point: IVec3,
    /// Native Y angle of the owner rotation in units of `0x1000` per turn.
    angle: i32,
    /// Native ordering anchor after its turn.
    anchor: IVec3,
}

/// Defines the MERCURY breakup; native `(0, 0, 32000)` turned by Y `0xc00` (three quarter turns) is `(-32000, 0, 0)`.
static MERCURY_BREAKUP: Breakup = Breakup {
    counter: 1078,
    intact: MERCURY,
    fragments: MERCURY_FRAGMENTS,
    point: IVec3::new(0, 0, 900),
    angle: 0xc00,
    anchor: IVec3::new(-32000, 0, 0),
};

/// Defines the VENUS breakup; native `(0, 0, -32000)` turned by Y `0x800` (a half turn) is `(0, 0, 32000)`.
static VENUS_BREAKUP: Breakup = Breakup {
    counter: 1168,
    intact: VENUS,
    fragments: VENUS_FRAGMENTS,
    point: IVec3::new(0, 0, 1650),
    angle: 0x800,
    anchor: IVec3::new(0, 0, 32000),
};

/// Declares an intact descriptor mesh with its loaded materials.
const fn intact(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Source)
    })
}

/// Declares an opaque fragment mesh from an executable table and its texture.
const fn fragments(asset: usize, mesh: &'static MeshTable, texture: &'static str) -> EffectAsset {
    EffectAsset::Lmd(LmdSource {
        asset: MeshAssetId(asset),
        mesh: LmdGeometry::Table(mesh),
        uv_size: None,
        held_quads: 0,
        texture: Some(texture),
        shape: None,
        scale: 1.0,
        blend: EffectBlend::Opaque,
        depth: ModelDepth::Automatic,
        palette: 0,
    })
}

/// Returns the breakup operations that start on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    for breakup in [&MERCURY_BREAKUP, &VENUS_BREAKUP] {
        if counter == breakup.counter {
            let sample = MeshSample {
                transform: Transform {
                    translation: world(breakup.point),
                    rotation: euler_yxz(IVec3::new(0, breakup.angle, 0)),
                    scale: Vec3::splat(SCALE),
                },
                ..MeshSample::IDENTITY
            };
            return vec![EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(breakup.intact),
                anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
                animation: MeshAnimation::Tween {
                    ticks: INTACT_DRAWS,
                    from: sample.clone(),
                    to: sample,
                    color_delay: 0,
                },
                ..MeshRecipe::DEFAULT
            })];
        }
        if counter == breakup.counter + u32::from(INTACT_DRAWS) {
            let mut recipe = FragmentRecipe::new(breakup.fragments, FRAGMENT_DRAWS);
            recipe.snapshot = FragmentSnapshot::Geometry {
                anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
                offset: Vec3::ZERO,
                shape: 0.0,
            };
            recipe.scale = SCALE;
            recipe.motion.path = Some(breakup);
            recipe.release.mode = FragmentFade::Constant;
            return vec![EffectOperation::Fragments(recipe)];
        }
    }
    Vec::new()
}

/// Returns the face indices in sort order from the anchor.
///
/// The scratch vectors are zero, so the measured point is the first corner / 3.
fn ordering(triangles: &[[IVec3; 3]], anchor: IVec3) -> Vec<usize> {
    let distances: Vec<u32> = triangles
        .iter()
        .map(|[first, ..]| {
            let delta = *first / 3 - anchor;
            delta
                .x
                .wrapping_mul(delta.x)
                .wrapping_add(delta.y.wrapping_mul(delta.y))
                .wrapping_add(delta.z.wrapping_mul(delta.z)) as u32
        })
        .collect();
    let mut used = vec![false; triangles.len()];
    let mut order = Vec::with_capacity(triangles.len());
    for _ in 0..triangles.len() {
        let mut best: Option<(usize, u32)> = None;
        for (index, distance) in distances.iter().enumerate() {
            if used.get(index).copied().unwrap_or(true) {
                continue;
            }
            if best.is_none_or(|(_, smallest)| *distance < smallest) {
                best = Some((index, *distance));
            }
        }
        let Some((index, _)) = best else {
            break;
        };
        if let Some(flag) = used.get_mut(index) {
            *flag = true;
        }
        order.push(index);
    }
    order
}

/// Holds a triangle's motion state in native words.
#[derive(Clone)]
struct Motion {
    /// Native displacement.
    displacement: IVec3,
    /// Native velocity per battle frame.
    velocity: IVec3,
    /// Active age; zero while inactive.
    age: i16,
}

impl FragmentPath for Breakup {
    fn poses(
        &self,
        faces: &[FragmentFace],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(
            faces.len() == TRIANGLES,
            "Super Nova breakups expect 320 triangles"
        );
        // LMD triangles load with reversed corner order; source corner 0 is the last.
        let triangles = faces
            .iter()
            .map(|face| -> Result<[IVec3; 3]> {
                let [third, second, first] = face.corners.as_slice() else {
                    bail!("Super Nova breakup face is no triangle");
                };
                Ok([first, second, third].map(|corner| native(*corner)))
            })
            .collect::<Result<Vec<_>>>()?;
        let order = ordering(&triangles, self.anchor);
        let mut motions: Vec<Motion> = triangles
            .iter()
            .map(|[first, ..]| Motion {
                displacement: IVec3::ZERO,
                // Division truncates toward zero.
                velocity: *first / 2,
                age: 0,
            })
            .collect();
        let owner = euler_yxz(IVec3::new(0, self.angle, 0));
        // The snapshot scale applies after the poses, so the point divides by it.
        let point = world(self.point) / SCALE;
        let mut poses = vec![Vec::with_capacity(usize::from(FRAGMENT_DRAWS)); faces.len()];
        for age in BREAK_AGE..BREAK_AGE + i32::from(FRAGMENT_DRAWS) {
            if let Some(group) = usize::try_from(age - BREAK_AGE)
                .ok()
                .filter(|group| group * GROUP < TRIANGLES)
            {
                for index in order.iter().skip(group * GROUP).take(GROUP) {
                    if let Some(motion) = motions.get_mut(*index) {
                        motion.age = 1;
                    }
                }
            }
            for motion in motions.iter_mut().filter(|motion| motion.age > 0) {
                motion.displacement = wrap(motion.displacement + motion.velocity);
                motion.velocity = wrap(motion.velocity - motion.velocity / 10);
                motion.age = motion.age.wrapping_add(1);
            }
            for (((face, corners), motion), face_poses) in faces
                .iter()
                .zip(&triangles)
                .zip(&motions)
                .zip(poses.iter_mut())
            {
                let age = i32::from(motion.age);
                let spin = euler_xyz(IVec3::new(word(age << 8), word(age << 7), 0));
                // The centroid truncates toward zero on each axis.
                let pivot = (corners[0] + corners[1] + corners[2]) / 3;
                let local = world(pivot + motion.displacement);
                let pivot = world(pivot);
                face_poses.push(FragmentPose {
                    translation: point + owner * (local + spin * (face.centroid - pivot))
                        - face.centroid,
                    rotation: owner * spin,
                    scale: Vec3::ONE,
                    darkness: 0.0,
                    texture_offset: Vec2::ZERO,
                });
            }
        }
        Ok(poses)
    }
}
