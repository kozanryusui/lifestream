//! Plays Super Nova's stage-angle gate and the `STAGE57.DAT` section 8 fracture.
//!
//! The gate reads the arena's style-4 track angles. The fracture draws the 176
//! textured triangles of section 8 under stage track 3 for 60 battle frames
//! (main counters 21..80) and moves 80 of them off along native Z.
//!
//! # Fracture rules
//!
//! | Rule | Value |
//! | --- | --- |
//! | Track 3 angle at draw `k` | Arena angle at birth plus `4 * k` (native Z, Q12 turns) |
//! | Track 3 local displacement | Native `(0, -2500, 0)`, turned with the track |
//! | Activation | Sorted triangles `2b` and `2b + 1` at draw `b` for `b` in `0..40`, after the draw |
//! | Displacement at draw `b + n` | Native Z `-30 * (b + 1) * n`, active age `1 + n` |
//! | Face at active age `a` | Turned by native Euler `(a << 8, a << 7, 0)` (`Rx * Ry * Rz`) and scaled by `(0x1000 - 200a) / 0x1000` about its truncated centroid |
//! | Visibility | Active age below 20: an activated face draws through `b + 18` |
//!
//! Inactive faces draw unchanged through all 60 draws. Ordering sorts every
//! triangle by its squared distance from native `(0, 0, -32000)` (anchor word
//! `0x8300`), measured at `(first corner + scratch + scratch) / 3`. Sections 6
//! and 8 share their vertices and corner references, so section 8's corners
//! give section 6's order.
//!
//! # Coordinate space
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * BATTLE_SCALE`; a native
//! Z angle `t` becomes a Bevy Z rotation of `-t * TAU / 0x1000`. The fracture
//! frame is the world origin with world axes. The original draws this section
//! without the arena's native +10 Y shift.

use crate::native::{native, word, world};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::recipe::{
    EffectAnchor, EffectOperation, FragmentFace, FragmentFade, FragmentPath, FragmentPose,
    FragmentRecipe, FragmentSnapshot, FragmentSource, FragmentSources, FrameHeading, FrameRecipe,
    FrameSlot,
};
use lifestream_battle::authoring::rotation::euler_xyz;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::sync::Arc;

/// Defines the main counter of the fracture's first draw.
pub(super) const FIRST_COUNTER: u32 = 21;

/// Defines the fracture's draw count in battle frames.
const DRAWS: u16 = 60;

/// Defines the owner draws that activate triangles: two per draw over draws `0..40`.
const ACTIVATING_DRAWS: usize = 40;

/// Defines the active age at which a face stops drawing.
const HIDDEN_AGE: i32 = 20;

/// Defines the arena track that carries the section, stage style 4's track 3.
const TRACK: usize = 3;

/// Defines track 3's native Z angle step per draw in Q12 turns.
const TRACK_STEP: i16 = 4;

/// Defines track 3's native local Y displacement.
const TRACK_OFFSET_Y: i32 = -2500;

/// Defines the ordering anchor in native units: word `0x8300` is Z -32000.
const ANCHOR: IVec3 = IVec3::new(0, 0, -32000);

/// Defines the frame slot that holds the world origin.
pub(super) const FRAME: usize = 0;

/// Defines the triangle count of section 8.
const TRIANGLES: usize = 176;

/// Reports whether any pair of style-4 track angles 1..3 differs by more than `0x100` on the shorter arc.
///
/// The original's gate compares the low 12 bits of each pair; a difference
/// above `0x800` turns into `0x1000` minus that difference. Stages without
/// three rotating tracks never open the gate in the original; Lifestream
/// faults the invocation instead.
pub(super) fn diverged(angles: &[Option<i16>]) -> Result<bool> {
    let angle = |track: usize| -> Result<i32> {
        let angle = angles
            .get(track)
            .copied()
            .flatten()
            .context("Super Nova requires the rotating style-4 stage tracks")?;
        Ok(i32::from(angle) & 0xfff)
    };
    let [first, second, third] = [angle(1)?, angle(2)?, angle(3)?];
    Ok([(first, second), (first, third), (second, third)]
        .into_iter()
        .any(|(a, b)| {
            let difference = (a - b).abs();
            let shorter = if difference > 0x800 {
                0x1000 - difference
            } else {
                difference
            };
            shorter > 0x100
        }))
}

/// Builds the world-origin frame and the section 8 fracture of mesh asset `mesh`.
///
/// `angles` supplies track 3's angle at the first draw.
pub(super) fn fracture(mesh: usize, angles: &[Option<i16>]) -> Result<[EffectOperation; 2]> {
    let angle = angles
        .get(TRACK)
        .copied()
        .flatten()
        .context("Super Nova requires stage track 3")?;
    let mut recipe = FragmentRecipe::new(mesh, DRAWS);
    recipe.snapshot = FragmentSnapshot::Geometry {
        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
        offset: Vec3::ZERO,
        shape: 0.0,
    };
    recipe.motion.path = Some(&STAGE_FRACTURE);
    recipe.release.mode = FragmentFade::Constant;
    recipe.sources = Some(FragmentSources::Values(Arc::from([Vec3::new(
        f32::from(angle),
        0.0,
        0.0,
    )])));
    Ok([
        EffectOperation::CaptureFrame(FrameRecipe {
            slot: FrameSlot(FRAME),
            origin: EffectAnchor::INVOCATION,
            axes: Vec3::ZERO,
            heading: FrameHeading::Direction(Vec3::Z),
            offset: Vec3::ZERO,
            reach: None,
            floor: false,
        }),
        EffectOperation::Fragments(recipe),
    ])
}

/// Returns the face indices in the original's sort order.
///
/// Each selection takes the unused triangle with the smallest wrapping squared
/// distance; ties keep the lower index.
fn ordering(triangles: &[[IVec3; 3]]) -> Vec<usize> {
    let distances: Vec<u32> = triangles
        .iter()
        .map(|[first, ..]| {
            // The scratch vectors are zero, so the measured point is the first corner / 3.
            let delta = *first / 3 - ANCHOR;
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

/// Poses the section 8 faces from track 3's angle and the sorted activation.
#[derive(Debug)]
struct StageFracture;

/// Supplies the section 8 fracture path.
static STAGE_FRACTURE: StageFracture = StageFracture;

impl FragmentPath for StageFracture {
    fn poses(
        &self,
        _faces: &[FragmentFace],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        bail!("the Super Nova stage fracture requires the track angle source")
    }

    fn poses_from(
        &self,
        faces: &[FragmentFace],
        sources: &[FragmentSource],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(
            faces.len() == TRIANGLES,
            "Super Nova expects the 176 section 8 triangles"
        );
        let start = sources
            .first()
            .context("Super Nova fracture track angle is absent")?
            .position
            .x as i16;
        // LMD triangles load with reversed corner order; source corner 0 is the last.
        let triangles = faces
            .iter()
            .map(|face| -> Result<[IVec3; 3]> {
                let [third, second, first] = face.corners.as_slice() else {
                    bail!("Super Nova fracture face is no triangle");
                };
                Ok([first, second, third].map(|corner| native(*corner)))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut activation = vec![None; faces.len()];
        for (position, index) in ordering(&triangles)
            .into_iter()
            .take(2 * ACTIVATING_DRAWS)
            .enumerate()
        {
            if let Some(draw) = activation.get_mut(index) {
                *draw = Some((position / 2) as i32);
            }
        }
        let offset = world(IVec3::new(0, TRACK_OFFSET_Y, 0));
        let mut poses = Vec::with_capacity(faces.len());
        for ((face, corners), activation) in faces.iter().zip(&triangles).zip(&activation) {
            // The centroid truncates toward zero on each axis.
            let pivot = world((corners[0] + corners[1] + corners[2]) / 3);
            let mut face_poses = Vec::with_capacity(usize::from(DRAWS));
            for draw in 0..i32::from(DRAWS) {
                let (age, z) = match activation {
                    Some(birth) if draw > *birth => {
                        let integrations = draw - birth;
                        // Raw Z velocity -30 * (birth + 1) adds once per integration as a signed word.
                        (1 + integrations, word(-30 * (birth + 1) * integrations))
                    }
                    _ => (0, 0),
                };
                if age >= HIDDEN_AGE {
                    break;
                }
                let angle = start.wrapping_add(TRACK_STEP.wrapping_mul(draw as i16));
                let track = Quat::from_rotation_z(-f32::from(angle) * Angle::RADIANS_PER_UNIT);
                let spin = euler_xyz(IVec3::new(word(age << 8), word(age << 7), 0));
                let scale = Q12(0x1000 - 200 * age).to_f32();
                // The original turns and scales each corner about the truncated centroid;
                // the pose turns about the exact centroid, so the pivot shift moves too.
                let local = pivot
                    + world(IVec3::new(0, 0, z))
                    + offset
                    + spin * ((face.centroid - pivot) * scale);
                face_poses.push(FragmentPose {
                    translation: track * local - face.centroid,
                    rotation: track * spin,
                    scale: Vec3::splat(scale),
                    darkness: 0.0,
                    texture_offset: Vec2::ZERO,
                });
            }
            poses.push(face_poses);
        }
        Ok(poses)
    }
}
