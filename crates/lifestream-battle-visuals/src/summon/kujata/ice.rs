//! Moves the ice crystal's triangles from the lightning graph into the crystal and out again.
//!
//! The four layers split the same 280 triangles at main age 49, while the
//! lightning graph still lives, and receive its 140 segment endpoints. Each
//! endpoint `E` serves two consecutive triangles. Triangle `i` with centroid
//! `c` and 2000-unit normal `N` assembles toward the offset `A = N + E / 4`.
//! Every triangle turns about its own centroid. Native `(x, y, z)` converts to
//! Bevy mesh-local `(x, -y, -z) * 0.01`, which is linear, so `A` keeps its form.
//!
//! | Main age | Rule | Layers |
//! | --- | --- | --- |
//! | 50..=64 | `p = k * 0x1000 / 15` for `k = age - 50`; the centroid moves from `E` to `c + A` by `shape(p, 0x3c0)`; yaw `p`; fade `p - 0x800` from `p = 0x800`, earlier ticks draw nothing. | [`IceLayer::GraphPattern`] darkens by the fade; [`IceLayer::GraphMesh`] by its complement. |
//! | 65..=79 | `p = a * 0x1000 / 15` for `a = age - 65`; offset `A * (1 - shape(p, -0x2ff))`; yaw `0x800 - p * 0x1000 / 0xc00` while `p < 0xc00`; fade `0x800 - p` while `p < 0x800`. | [`IceLayer::Crystal`] darkens by the fade; [`IceLayer::CrystalPattern`] by its complement while the fade is nonzero. |
//! | 80..=99 | The assembled crystal holds. | [`IceLayer::Crystal`] |
//! | 100..=119 | `q = b * 0x1000 / 20` for `b = age - 100`; offset `N * shape(q, 0x2ff)`; Euler `(q, 2q, 0)`; fade `2q - 0x1000` from `q = 0x800` darkens and shrinks by `fade * 0x800 / 0x1000`. | [`IceLayer::Crystal`] |
//!
//! Pattern layers offset each triangle's texture coordinates by the segment's
//! pattern index: U by `64 * (pattern & 3)` and V by `64` when bit 2 is set,
//! in pixels of the 256 x 256 texture.

use super::{data, shape};
use crate::native::world_float;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::recipe::{
    FragmentFace, FragmentPath, FragmentPose, FragmentSource,
};
use lifestream_battle::authoring::rotation::euler_yxz;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Defines the main age of the split, the last graph update.
pub(super) const SPLIT_AGE: u32 = 49;

/// Defines the number of poses from the split through main age 119.
pub(super) const ICE_TICKS: u16 = 71;

/// Selects the texture and timing of an ice triangle layer.
#[derive(Debug)]
pub(super) enum IceLayer {
    /// Lightning pattern coordinates on `KUJATA00` during the graph transition.
    GraphPattern,
    /// Crystal coordinates on `KUJATA00` during the graph transition.
    GraphMesh,
    /// Crystal coordinates on `ICE_1` through the assembly, hold and shatter.
    Crystal,
    /// Lightning pattern coordinates on `ICE_1` during the first half of the assembly.
    CrystalPattern,
}

/// Supplies the graph-pattern layer.
pub(super) static GRAPH_PATTERN: IceLayer = IceLayer::GraphPattern;
/// Supplies the graph-mesh layer.
pub(super) static GRAPH_MESH: IceLayer = IceLayer::GraphMesh;
/// Supplies the crystal layer.
pub(super) static CRYSTAL: IceLayer = IceLayer::Crystal;
/// Supplies the crystal-pattern layer.
pub(super) static CRYSTAL_PATTERN: IceLayer = IceLayer::CrystalPattern;

/// Converts a native position to Bevy mesh-local axes.
fn bevy(native: [i16; 3]) -> Vec3 {
    world_float(IVec3::from_array(native.map(i32::from)))
}

/// Returns a hidden pose.
fn hidden() -> FragmentPose {
    FragmentPose {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ZERO,
        darkness: 0.0,
        texture_offset: Vec2::ZERO,
    }
}

impl FragmentPath for IceLayer {
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        self.poses_from(faces, &[], random)
    }

    fn poses_from(
        &self,
        faces: &[FragmentFace],
        sources: &[FragmentSource],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(
            faces.len() * 3 == data::ICE_POSITIONS.len(),
            "Kujata ice layer expects the crystal's triangles"
        );
        faces
            .iter()
            .enumerate()
            .map(|(index, face)| {
                let corner = data::ICE_POSITIONS
                    .get(index * 3)
                    .context("Kujata ice vertex is absent")?;
                let moved = data::ICE_OFFSETS
                    .get(index * 3)
                    .context("Kujata ice offset is absent")?;
                // The offset table moves each vertex by its triangle's normal.
                let normal = bevy(*moved) - bevy(*corner);
                // Two consecutive triangles share a segment endpoint; a missing endpoint stays at the centroid.
                let source = sources.get(index / 2);
                let endpoint = source.map_or(face.centroid, |source| source.position);
                let assembled = normal + endpoint / 4.0;
                let pattern = source.map_or(0, |source| source.pattern);
                // Pattern cells are 64 pixels of the 256-pixel texture: a quarter in U and V.
                let offset = Vec2::new((pattern & 3) as f32, ((pattern >> 2) & 1) as f32) * 0.25;
                // Each layer retires after its last drawn age.
                let last = match self {
                    Self::GraphPattern | Self::GraphMesh => 64,
                    Self::CrystalPattern => 72,
                    Self::Crystal => SPLIT_AGE + u32::from(ICE_TICKS) - 1,
                };
                Ok((0..=last - SPLIT_AGE)
                    .map(|tick| {
                        self.pose(
                            SPLIT_AGE + tick,
                            face.centroid,
                            endpoint,
                            assembled,
                            normal,
                            offset,
                        )
                    })
                    .collect())
            })
            .collect()
    }
}

impl IceLayer {
    /// Returns a triangle's pose at a main age.
    ///
    /// Translations are centroid displacements in Bevy mesh-local units.
    fn pose(
        &self,
        age: u32,
        centroid: Vec3,
        endpoint: Vec3,
        assembled: Vec3,
        normal: Vec3,
        offset: Vec2,
    ) -> FragmentPose {
        match (self, age) {
            (Self::GraphPattern | Self::GraphMesh, 50..=64) => {
                let progress = Q12::ratio((age - 50) as i32, 15).0;
                let fade = (progress - 0x800).max(0);
                if fade == 0 {
                    return hidden();
                }
                let moved = shape(Q12(progress).to_f32(), 0x3c0);
                let fade = Q12(fade).to_f32();
                FragmentPose {
                    translation: endpoint.lerp(centroid + assembled, moved) - centroid,
                    rotation: euler_yxz(IVec3::new(0, progress, 0)),
                    scale: Vec3::ONE,
                    darkness: if matches!(self, Self::GraphPattern) {
                        fade
                    } else {
                        1.0 - fade
                    },
                    texture_offset: if matches!(self, Self::GraphPattern) {
                        offset
                    } else {
                        Vec2::ZERO
                    },
                }
            }
            (Self::Crystal | Self::CrystalPattern, 65..=79) => {
                let progress = Q12::ratio((age - 65) as i32, 15).0;
                let fade = (0x800 - progress).max(0);
                if fade == 0 && matches!(self, Self::CrystalPattern) {
                    return hidden();
                }
                let factor = 1.0 - shape(Q12(progress).to_f32(), -0x2ff);
                // The yaw falls from a half turn, 0x800, to zero at p = 0xc00.
                let yaw = if progress < 0xc00 {
                    0x800 - Q12::ratio(progress, 0xc00).0
                } else {
                    0
                };
                let fade = Q12(fade).to_f32();
                FragmentPose {
                    translation: assembled * factor,
                    rotation: euler_yxz(IVec3::new(0, yaw, 0)),
                    scale: Vec3::ONE,
                    darkness: if matches!(self, Self::Crystal) {
                        fade
                    } else {
                        1.0 - fade
                    },
                    texture_offset: if matches!(self, Self::CrystalPattern) {
                        offset
                    } else {
                        Vec2::ZERO
                    },
                }
            }
            (Self::Crystal, 80..=99) => FragmentPose {
                scale: Vec3::ONE,
                ..hidden()
            },
            (Self::Crystal, 100..=119) => {
                let progress = Q12::ratio((age - 100) as i32, 20).0;
                let fade = (2 * progress - 0x1000).max(0);
                let factor = shape(Q12(progress).to_f32(), 0x2ff);
                FragmentPose {
                    translation: normal * factor,
                    rotation: euler_yxz(IVec3::new(progress, 2 * progress, 0)),
                    // Q12 scale `0x1000 - (fade * 0x800 >> 12)`.
                    scale: Vec3::splat(1.0 - fade as f32 / 8192.0),
                    darkness: Q12(fade).to_f32(),
                    texture_offset: Vec2::ZERO,
                }
            }
            _ => hidden(),
        }
    }
}
