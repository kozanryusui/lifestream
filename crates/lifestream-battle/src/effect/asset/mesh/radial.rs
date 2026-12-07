//! Generates flat radial grids that carry captured images, ring grays and ring height poses.
//!
//! Effect assets declare the rings, the segment count, the image mapping and a
//! ring height rule. Loading builds the grid in native integer coordinates,
//! converts it to Bevy mesh-local units and prepares a shape pose per pose
//! index, so mesh samples select a pose by their shape weight. Fractional
//! weights blend neighboring poses. Mesh births bind the image, often a
//! capture, and own the color mix.
//!
//! # Coordinate space
//!
//! Segment `s` has the Q12 angle `a = s * 0x1000 / segments` with rounded Q12
//! sines. A vertex of a ring with native radius `r` lies at native
//! `(r sin a >> 12, height, center_z - (r cos a >> 12))`, which converts to
//! Bevy mesh-local `(x, -y, -z) * 0.01`. Its image coordinate is
//! `uv_center + (floor(R sin a / 0x1000), floor(R cos a / 0x1000))` pixels with
//! the ring's image radius `R`, normalized by the image size: U follows native
//! +X and V follows native -Z.

use super::{MeshAssets, MeshGroup};
use crate::effect::asset::blend::EffectBlend;
use lifestream_fixed::{Angle, Trig, Q12};

use crate::{
    catalog::BATTLE_SCALE,
    effect::{
        geometry::{ShapeDeformation, ShapeGeometry},
        recipe::MeshAssetId,
    },
};
use lifestream_render::model::{geometry::Geometry, ModelDepth};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Returns the native Y of a ring at a pose index, in native units with negative Y upward.
pub(crate) type RingHeight = fn(pose: u16, ring: usize) -> i32;

/// Declares a vertex ring of a [`RadialSource`].
#[derive(Clone, Copy, Debug)]
pub struct RadialRing {
    /// Script-owned native radius; rings start at zero or more and increase outward.
    pub radius: i32,
    /// Script-owned image radius in pixels.
    pub uv_radius: f32,
    /// Script-owned vertex gray in `0..=1`; one draws the image unchanged.
    pub shade: f32,
}

/// Declares a flat radial grid of textured quads with per-ring grays and height poses.
#[derive(Debug)]
pub struct RadialSource {
    /// Script-local mesh identity unique among geometry declarations.
    pub asset: MeshAssetId,
    /// Script-owned builder of the vertex rings from the innermost ring outward, 2..=65 rings.
    pub rings: fn() -> Vec<RadialRing>,
    /// Script-owned angular segment count, in `3..=256`.
    pub segments: u16,
    /// Script-owned native Z of the grid center in mesh-local native axes.
    pub center_z: i32,
    /// Script-owned image coordinate of the grid center in pixels on both axes.
    pub uv_center: f32,
    /// Script-owned positive image width and height in pixels that normalize the coordinates.
    pub uv_size: f32,
    /// Script-owned pose count, in `1..=4096`; shape weight `n` draws pose `n`.
    pub poses: u16,
    /// Script-owned native ring height rule evaluated for every pose and ring index.
    pub height: RingHeight,
    /// Script-owned blend of the original element.
    pub blend: EffectBlend,
    /// Script-owned depth testing and writing policy.
    pub depth: ModelDepth,
}

/// Constructs the grid, its image coordinates, vertex grays and ring height poses.
pub(crate) fn load(source: &RadialSource) -> Result<MeshAssets> {
    let rings = (source.rings)();
    ensure!(
        (2..=65).contains(&rings.len())
            && (3..=256).contains(&source.segments)
            && (1..=4096).contains(&source.poses),
        "effect radial grid dimensions are invalid"
    );
    ensure!(
        rings.iter().all(|ring| ring.radius >= 0
            && ring.radius <= 0x10_0000
            && ring.uv_radius.is_finite()
            && (0.0..=1.0).contains(&ring.shade))
            && rings.windows(2).all(|pair| pair[0].radius < pair[1].radius),
        "effect radial grid rings are invalid"
    );
    ensure!(
        source.uv_center.is_finite() && source.uv_size.is_finite() && source.uv_size > 0.0,
        "effect radial grid image mapping is invalid"
    );
    let segments = usize::from(source.segments);
    let mut native = Vec::with_capacity(rings.len() * segments);
    let mut source_uv = Vec::with_capacity(rings.len() * segments);
    let mut shades = Vec::with_capacity(rings.len() * segments);
    for ring in &rings {
        // Normalized grays convert to vertex color bytes; the check keeps them in 0..=255.
        let gray = (ring.shade * 255.0).round() as u8;
        for segment in 0..segments {
            let angle = Q12::ratio(segment as i32, segments as i32).0;
            let (sin, cos) = Trig::F32RoundShifted.sin_cos(Angle(angle));
            // Arithmetic shifts round toward negative infinity; the radius bound keeps the products in i32.
            native.push(IVec2::new(
                sin.mul(ring.radius),
                source.center_z + (cos.mul(-ring.radius)),
            ));
            let offset = Vec2::new(
                ((ring.uv_radius * sin.0 as f32) / 4096.0).floor(),
                ((ring.uv_radius * cos.0 as f32) / 4096.0).floor(),
            );
            source_uv.push(((Vec2::splat(source.uv_center) + offset) / source.uv_size).to_array());
            shades.push([gray, gray, gray, 255]);
        }
    }
    // Native (x, y, z) converts to Bevy mesh-local (x, -y, -z) at the battle scale.
    let place = |point: &IVec2, height: i32| {
        Vec3::new(point.x as f32, -height as f32, -point.y as f32) * BATTLE_SCALE
    };
    let positions: Vec<Vec3> = native.iter().map(|point| place(point, 0)).collect();
    let mut poses = Vec::with_capacity(usize::from(source.poses));
    for pose in 0..source.poses {
        let shape: Vec<Vec3> = native
            .iter()
            .enumerate()
            .map(|(index, point)| place(point, (source.height)(pose, index / segments)))
            .collect();
        ensure!(
            shape.iter().all(|position| position.is_finite()),
            "effect radial grid pose is non-finite"
        );
        poses.push(Arc::from(shape));
    }
    let mut mapping = Vec::with_capacity((rings.len() - 1) * segments * 6);
    for ring in 0..rings.len() - 1 {
        for segment in 0..segments {
            let next = (segment + 1) % segments;
            let a = ring * segments + segment;
            let b = ring * segments + next;
            let c = (ring + 1) * segments + segment;
            let d = (ring + 1) * segments + next;
            // Strip order (a, b, c) and (b, d, c), wound for positive-Y normals in Bevy axes.
            mapping.extend([a, c, b, b, c, d]);
        }
    }
    let mut geometry = Geometry {
        positions: Vec::with_capacity(mapping.len()),
        normals: vec![Vec3::Y; mapping.len()],
        colors: Vec::with_capacity(mapping.len()),
        uvs: Some(Vec::with_capacity(mapping.len())),
    };
    for index in &mapping {
        geometry.positions.push(
            *positions
                .get(*index)
                .context("effect radial grid vertex is absent")?,
        );
        geometry.colors.push(
            *shades
                .get(*index)
                .context("effect radial grid gray is absent")?,
        );
        let uv = *source_uv
            .get(*index)
            .context("effect radial grid UV is absent")?;
        if let Some(uvs) = &mut geometry.uvs {
            uvs.push(uv);
        }
    }
    let material = source.blend.material(None, &source.depth);
    Ok(MeshAssets {
        parts: vec![MeshGroup {
            mesh: geometry.mesh()?,
            material,
            texture: None,
            shape: Some(Arc::new(ShapeGeometry {
                positions: positions.into(),
                deformation: ShapeDeformation::Cycle(poses.into()),
                mapping: mapping.into(),
                shade: None,
            })),
        }],
        textures: Vec::new(),
    })
}
