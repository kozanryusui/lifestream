//! Constructs camera-plane meshes from sprite records and atlas rectangles.
//!
//! Catalog owners supply page bindings before conversion. Frame parts preserve
//! consecutive texture runs so transparent quads retain source drawing order.
//! Native downward Y becomes Bevy upward Y; geometry scales by eight view units.
//! Atlas callers supply world-space corners and extents with pixel-space UVs.

use super::{
    super::table::SpriteQuad, SpriteFrameMeshes, SpriteMeshPart, SpriteTextureId,
    TexturePageBinding,
};
use crate::catalog::BATTLE_SCALE;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::collections::BTreeMap;

/// Accumulates quads sharing a consecutive material binding within a frame.
struct GeometryPart {
    /// Catalog-owned texture identity for this run.
    texture: SpriteTextureId,
    /// Quad vertices in Bevy camera-plane battle units, in triangle order.
    positions: Vec<[f32; 3]>,
    /// Per-vertex normalized coordinates within the bound texture.
    uvs: Vec<[f32; 2]>,
}

/// Converts sprite quad groups whose quads bind the supplied texture.
///
/// Texture dimensions use pixels and must be finite and positive. Every record
/// must use the same page key. Empty groups produce empty meshes.
pub(crate) fn prepare_single_texture(
    groups: &[Vec<SpriteQuad>],
    texture_size: Vec2,
) -> Result<Vec<Mesh>> {
    let page = groups.iter().flatten().next().map(|sprite| sprite.page);
    let bindings = page
        .map(|page| {
            BTreeMap::from([(
                page,
                TexturePageBinding {
                    texture: SpriteTextureId(0),
                    dimensions: texture_size,
                },
            )])
        })
        .unwrap_or_default();
    ensure!(
        texture_size.is_finite() && texture_size.x > 0.0 && texture_size.y > 0.0,
        "sprite texture dimensions are invalid"
    );
    prepare_texture_pages(groups, &bindings)?
        .into_iter()
        .map(|mut frame| {
            ensure!(
                frame.parts.len() <= 1,
                "sprite frame exceeds its texture binding"
            );
            match frame.parts.pop() {
                Some(part) => Ok(part.mesh),
                None => build_mesh(Vec::new(), Vec::new()),
            }
        })
        .collect()
}

/// Converts sprite groups after resolving every source page to its texture binding.
///
/// Binding keys are the quads' signed texture-page values. Textures must
/// have finite positive pixel dimensions; bindings using the same texture
/// identity must agree on those dimensions. UV flips and half-pixel endpoints
/// use the general sprite contract.
/// The binding owner selects texture palettes before conversion.
pub(crate) fn prepare_texture_pages(
    groups: &[Vec<SpriteQuad>],
    bindings: &BTreeMap<i16, TexturePageBinding>,
) -> Result<Vec<SpriteFrameMeshes>> {
    ensure!(!groups.is_empty(), "sprite table has no groups");
    let mut dimensions = BTreeMap::new();
    for binding in bindings.values() {
        let size = binding.dimensions;
        ensure!(
            size.is_finite() && size.x > 0.0 && size.y > 0.0,
            "sprite texture dimensions are invalid"
        );
        if let Some(previous) = dimensions.insert(binding.texture.0, size) {
            ensure!(
                previous == size,
                "sprite texture bindings disagree on dimensions"
            );
        }
    }
    let mut frames = Vec::new();
    for (group_index, group) in groups.iter().enumerate() {
        let mut parts: Vec<GeometryPart> = Vec::new();
        for sprite in group {
            let binding = bindings.get(&sprite.page).with_context(|| {
                format!(
                    "sprite group {group_index} has no texture page {}",
                    sprite.page
                )
            })?;
            if parts
                .last()
                .is_none_or(|part| part.texture != binding.texture)
            {
                parts.push(GeometryPart {
                    texture: binding.texture.clone(),
                    positions: Vec::new(),
                    uvs: Vec::new(),
                });
            }
            let part = parts.last_mut().context("sprite texture run is absent")?;
            let size = binding.dimensions;
            // A source geometry unit spans eight native view units; Y changes axis direction.
            let [origin_x, origin_y] = sprite.position;
            let [width, height] = sprite.size;
            let [uv_width, uv_height] = sprite.uv_size;
            let [origin_u, origin_v] = sprite.uv;
            let x = f32::from(origin_x) * 8.0 * BATTLE_SCALE;
            let y = -f32::from(origin_y) * 8.0 * BATTLE_SCALE;
            let right = x + f32::from(width) * 8.0 * BATTLE_SCALE;
            let bottom = y - f32::from(height) * 8.0 * BATTLE_SCALE;
            let mut u = [
                (f32::from(origin_u) + 0.5) / size.x,
                (f32::from(origin_u) + f32::from(uv_width) - 0.5) / size.x,
            ];
            let mut v = [
                (f32::from(origin_v) + 0.5) / size.y,
                (f32::from(origin_v) + f32::from(uv_height) - 0.5) / size.y,
            ];
            ensure!(
                u.iter().chain(&v).all(|coordinate| coordinate.is_finite()),
                "sprite UV conversion is not finite"
            );
            if sprite.flip.horizontal() {
                u.swap(0, 1);
            }
            if sprite.flip.vertical() {
                v.swap(0, 1);
            }
            let [left_u, right_u] = u;
            let [top_v, bottom_v] = v;
            part.positions.extend([
                [x, y, 0.0],
                [x, bottom, 0.0],
                [right, y, 0.0],
                [right, y, 0.0],
                [x, bottom, 0.0],
                [right, bottom, 0.0],
            ]);
            part.uvs.extend([
                [left_u, top_v],
                [left_u, bottom_v],
                [right_u, top_v],
                [right_u, top_v],
                [left_u, bottom_v],
                [right_u, bottom_v],
            ]);
        }
        frames.push(SpriteFrameMeshes {
            parts: parts
                .into_iter()
                .map(|part| {
                    Ok(SpriteMeshPart {
                        texture: part.texture,
                        mesh: build_mesh(part.positions, part.uvs)?,
                    })
                })
                .collect::<Result<_>>()?,
        });
    }
    Ok(frames)
}

/// Constructs atlas quad frames from world-space geometry and pixel-space UVs.
///
/// The corner is top-left with positive Y upward. Geometry and UV sizes must be
/// finite and positive. Frame origins gain half a texture pixel; UV rectangles
/// must stay inside the texture. Display order contains 1..=4096 frames.
pub(crate) fn prepare_atlas(
    origin: Vec2,
    size: Vec2,
    uv_size: Vec2,
    frames: &[[u16; 2]],
    texture_size: Vec2,
) -> Result<Vec<SpriteFrameMeshes>> {
    ensure!(
        origin.is_finite()
            && size.is_finite()
            && size.cmpgt(Vec2::ZERO).all()
            && uv_size.is_finite()
            && uv_size.cmpgt(Vec2::ZERO).all()
            && texture_size.is_finite()
            && texture_size.cmpgt(Vec2::ZERO).all(),
        "atlas geometry or texture dimensions are invalid"
    );
    ensure!(
        (1..=4096).contains(&frames.len()),
        "atlas requires 1..=4096 frames"
    );
    let right = origin.x + size.x;
    let bottom = origin.y - size.y;
    ensure!(
        right.is_finite() && bottom.is_finite(),
        "atlas geometry is non-finite"
    );
    frames
        .iter()
        .map(|frame| {
            let start = Vec2::new(f32::from(frame[0]), f32::from(frame[1])) + Vec2::splat(0.5);
            let end = start + uv_size;
            ensure!(
                end.cmple(texture_size).all(),
                "atlas UV rectangle exceeds its texture"
            );
            let start = start / texture_size;
            let end = end / texture_size;
            Ok(SpriteFrameMeshes {
                parts: vec![SpriteMeshPart {
                    texture: SpriteTextureId(0),
                    mesh: build_mesh(
                        vec![
                            [origin.x, origin.y, 0.0],
                            [origin.x, bottom, 0.0],
                            [right, origin.y, 0.0],
                            [right, origin.y, 0.0],
                            [origin.x, bottom, 0.0],
                            [right, bottom, 0.0],
                        ],
                        vec![
                            [start.x, start.y],
                            [start.x, end.y],
                            [end.x, start.y],
                            [end.x, start.y],
                            [start.x, end.y],
                            [end.x, end.y],
                        ],
                    )?,
                }],
            })
        })
        .collect()
}

/// Builds indexed sprite triangles from equal-length positions and UV coordinates.
fn build_mesh(positions: Vec<[f32; 3]>, uvs: Vec<[f32; 2]>) -> Result<Mesh> {
    let count = positions.len();
    ensure!(
        count == uvs.len(),
        "sprite vertex attributes differ in length"
    );
    let indices = (0..count)
        .map(u32::try_from)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0; 4]; count])
            .with_inserted_indices(Indices::U32(indices)),
    )
}
