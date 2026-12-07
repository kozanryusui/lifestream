//! Draws screen quads in pools of 2D mesh entities.
//!
//! The map backdrop and the HUD overlay rebuild their quads every tick. A
//! [`QuadPool`] keeps a mesh entity per quad on a render layer and copies
//! the quad list into them in submission order.
//!
//! # Coordinate space
//!
//! Quads use view pixels with the origin at the top-left corner of the
//! window and Y pointing down; the meshes negate Y for the view cameras,
//! whose Y points up.

use super::scene_entity;
use lifestream_ui::color::UiColorMaterial;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    sprite_render::AlphaMode2d,
};

/// Z distance between quads in submission order.
const Z_STEP: f32 = 0.001;

/// Names how a quad composes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blend {
    /// Draws texels above half alpha.
    Cutout,
    /// Blends by the vertex and texel alpha.
    Alpha,
    /// Adds the color.
    Add,
}

/// Holds a screen quad.
pub(crate) struct Quad {
    /// Texture; `None` draws the vertex color.
    pub texture: Option<Handle<Image>>,
    /// Left, top, right and bottom in view pixels.
    pub rect: [f32; 4],
    /// Texture coordinates: left, top, right and bottom.
    pub uv: [f32; 4],
    /// Vertex color: red, green, blue and alpha.
    pub color: [u8; 4],
    /// Composition.
    pub blend: Blend,
}

/// Marks a pooled screen quad.
#[derive(Component)]
pub(crate) struct ScreenQuad;

/// Holds the quad entities of a render layer.
#[derive(Default)]
pub(crate) struct QuadPool {
    /// Entity, mesh and material per quad.
    entries: Vec<(Entity, Handle<Mesh>, Handle<UiColorMaterial>)>,
}

impl QuadPool {
    /// Copies the quads into the pool entities on `layer`, spawning entities
    /// as needed and hiding the rest.
    pub(crate) fn sync(
        &mut self,
        quads: &[Quad],
        layer: &RenderLayers,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<UiColorMaterial>,
        entities: &mut Query<(&mut Visibility, &mut Transform), With<ScreenQuad>>,
    ) {
        while self.entries.len() < quads.len() {
            let mesh = meshes.add(quad_mesh(None));
            let material = materials.add(UiColorMaterial::default());
            let entity = commands
                .spawn((
                    ScreenQuad,
                    // The mesh changes every tick; its spawn bounds do not cover it.
                    NoFrustumCulling,
                    Mesh2d(mesh.clone()),
                    MeshMaterial2d(material.clone()),
                    Transform::default(),
                    Visibility::Hidden,
                    layer.clone(),
                    scene_entity(),
                ))
                .id();
            self.entries.push((entity, mesh, material));
        }
        for (index, (entity, mesh, material)) in self.entries.iter().enumerate() {
            let Ok((mut visibility, mut transform)) = entities.get_mut(*entity) else {
                continue;
            };
            let Some(quad) = quads.get(index) else {
                *visibility = Visibility::Hidden;
                continue;
            };
            *visibility = Visibility::Inherited;
            transform.translation.z = index as f32 * Z_STEP;
            if let Some(mut mesh) = meshes.get_mut(mesh) {
                *mesh = quad_mesh(Some(quad));
            }
            if let Some(mut material) = materials.get_mut(material) {
                material.texture = quad.texture.clone();
                material.additive = quad.blend == Blend::Add;
                material.alpha_mode = match quad.blend {
                    Blend::Cutout => AlphaMode2d::Mask(0.5),
                    _ => AlphaMode2d::Blend,
                };
            }
        }
    }
}

/// Builds the mesh of a quad in frame coordinates; `None` builds an empty
/// quad.
fn quad_mesh(quad: Option<&Quad>) -> Mesh {
    let (positions, uvs, colors) = match quad {
        Some(quad) => {
            let [left, top, right, bottom] = quad.rect;
            let [u0, v0, u1, v1] = quad.uv;
            let [r, g, b, a] = quad.color;
            let color = Color::srgba_u8(r, g, b, a).to_linear().to_f32_array();
            (
                vec![
                    [left, -top, 0.0],
                    [right, -top, 0.0],
                    [left, -bottom, 0.0],
                    [right, -bottom, 0.0],
                ],
                vec![[u0, v0], [u1, v0], [u0, v1], [u1, v1]],
                vec![color; 4],
            )
        }
        None => (vec![[0.0; 3]; 4], vec![[0.0; 2]; 4], vec![[1.0; 4]; 4]),
    };
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(vec![0, 2, 1, 1, 2, 3]))
}
