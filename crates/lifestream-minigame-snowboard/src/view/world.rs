//! Builds the ground and model meshes of a tick.
//!
//! The run draws its triangles anew every tick. The view does the same: it
//! rebuilds an opaque mesh of the ground and the colored models, a mesh per
//! texture slot, a translucent ghost mesh and a shadow mesh from the draw
//! lists of the last tick. All meshes draw both faces.
//!
//! # Depth darkening
//!
//! Lit models darken their vertex colors by the projected depth
//! `z = tan(fov / 2) * far / (far - near) * (view_z - near)`: the factor is
//! `1 - z / 4096`, clamped to `0..=1`, and each channel truncates.
//!
//! # Coordinate space
//!
//! Draw positions use world units relative to the course origin with Y
//! pointing down. Bevy axes negate Y and Z: `(x, -y, -z)`.

use super::{scene_entity, scene_layer};
use crate::{
    assets::SnowboardAssets,
    data,
    sim::{
        camera::{Camera, FAR, FIELD_OF_VIEW, NEAR},
        draw::{GroundPiece, ModelDraw, ModelKind},
        SnowboardSim,
    },
    tables::Segment,
};

use lifestream_render::model::ModelMaterial;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// Alpha of the ghost: `0x5f`.
const GHOST_ALPHA: u8 = 0x5f;
/// Alpha of the shadow: `0x0e`.
const SHADOW_ALPHA: u8 = 0x0e;
/// Projected depth at which lit models turn black.
const DARK_DEPTH: f32 = 4096.0;

/// Converts a draw position to Bevy world axes.
pub(crate) fn to_bevy(position: Vec3) -> Vec3 {
    Vec3::new(position.x, -position.y, -position.z)
}

/// Returns the color bytes of a `0x00BBGGRR` color.
fn rgb(color: u32) -> [u8; 3] {
    [
        (color & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        ((color >> 16) & 0xff) as u8,
    ]
}

/// Collects triangles with vertex colors and texture coordinates.
#[derive(Default)]
struct Batch {
    /// Positions in Bevy world axes.
    positions: Vec<[f32; 3]>,
    /// Vertex colors.
    colors: Vec<[f32; 4]>,
    /// Texture coordinates.
    uvs: Vec<[f32; 2]>,
}

impl Batch {
    /// Adds a vertex at a draw position with a color in 8-bit channels.
    fn vertex(&mut self, position: Vec3, color: [u8; 4], uv: [f32; 2]) {
        self.positions.push(to_bevy(position).to_array());
        self.colors
            .push(color.map(|channel| f32::from(channel) / 255.0));
        self.uvs.push(uv);
    }

    /// Builds the mesh.
    fn build(self) -> Mesh {
        let count = self.positions.len();
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_indices(Indices::U32((0..count as u32).collect()));
        mesh
    }
}

/// Holds the world mesh handles.
#[derive(Resource)]
pub(crate) struct WorldView {
    /// Ground and colored models.
    opaque: Handle<Mesh>,
    /// Ghost.
    translucent: Handle<Mesh>,
    shadow: Handle<Mesh>,
    /// Textured models per texture slot.
    slots: Vec<Handle<Mesh>>,
}

/// Spawns the world mesh entities.
pub(crate) fn spawn(
    commands: &mut Commands,
    assets: &SnowboardAssets,
    meshes: &mut Assets<Mesh>,
) -> WorldView {
    let mut add = |material: &Handle<ModelMaterial>| {
        let mesh = meshes.add(Batch::default().build());
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            // The meshes change every tick; their spawn bounds do not cover them.
            NoFrustumCulling,
            scene_layer(),
            scene_entity(),
        ));
        mesh
    };
    WorldView {
        opaque: add(&assets.opaque),
        translucent: add(&assets.translucent),
        shadow: add(&assets.shadow),
        slots: assets.slots.iter().map(&mut add).collect(),
    }
}

/// Returns the darkening factor of lit models at a view depth.
fn darkening(camera: &Camera, position: Vec3) -> f32 {
    let view_z = camera.to_view(position.to_array()).z;
    let scale = (FIELD_OF_VIEW.to_radians() * 0.5).tan() * FAR / (FAR - NEAR);
    let depth = scale * (view_z - NEAR);
    if depth < 0.0 {
        1.0
    } else if depth <= DARK_DEPTH {
        1.0 - depth / DARK_DEPTH
    } else {
        0.0
    }
}

/// Holds the batches of a tick.
struct Batches {
    /// Ground and colored models.
    opaque: Batch,
    /// Ghost.
    translucent: Batch,
    shadow: Batch,
    /// Textured models per slot.
    slots: Vec<Batch>,
}

/// Adds a ground piece: its 72 triangles or its checked quads.
fn add_ground(piece: &GroundPiece, segments: &[Segment], batches: &mut Batches) {
    let positions = piece.positions.map(Vec3::from);
    if let Some(colors) = piece.checker {
        // Six quads per grid row; the last vertex of a row starts no quad.
        for start in 0..42usize {
            if start % 7 == 6 {
                continue;
            }
            let color = rgb(colors[start & 1]);
            let color = [color[0], color[1], color[2], 0xff];
            for index in [start, start + 7, start + 1, start + 7, start + 1, start + 8] {
                batches.opaque.vertex(positions[index], color, [0.0; 2]);
            }
        }
        return;
    }
    let Some(segment) = segments.get(piece.segment) else {
        return;
    };
    for triangle in &segment.triangles {
        for index in [triangle[0], triangle[2], triangle[1]] {
            let index = usize::from(index);
            let [r, g, b] = rgb(piece.colors[index]);
            batches
                .opaque
                .vertex(positions[index], [r, g, b, 0xff], [0.0; 2]);
        }
    }
}

/// Adds the triangles of a model draw.
fn add_model(draw: &ModelDraw, assets: &SnowboardAssets, camera: &Camera, batches: &mut Batches) {
    let Some(model) = assets.models.get(usize::from(draw.object)) else {
        return;
    };
    let place = |vertex: Vec3| draw.rotation * vertex + draw.translation;
    match draw.kind {
        ModelKind::Textured => {
            for triangle in &model.textured {
                let mut slot = triangle.slot;
                let mut color = [0xff; 4];
                if data::TEXTURE_SLOTS
                    .get(slot)
                    .is_some_and(|table| table.blend == 0)
                {
                    slot += ((draw.param >> 4) & 0xf) as usize;
                    let tint = data::BALLOON_COLORS
                        .get((draw.param & 0xf) as usize)
                        .copied()
                        .unwrap_or(u32::MAX);
                    color = [
                        ((tint >> 16) & 0xff) as u8,
                        ((tint >> 8) & 0xff) as u8,
                        (tint & 0xff) as u8,
                        (tint >> 24) as u8,
                    ];
                }
                let Some(batch) = batches.slots.get_mut(slot) else {
                    continue;
                };
                for (vertex, uv) in triangle.vertices.iter().zip(triangle.uvs.iter()) {
                    batch.vertex(place(*vertex), color, *uv);
                }
            }
        }
        ModelKind::Flat | ModelKind::Lit | ModelKind::Ghost(_) => {
            for triangle in &model.colored {
                for (vertex, color) in triangle.vertices.iter().zip(triangle.colors.iter()) {
                    let position = place(*vertex);
                    let (batch, color) = match draw.kind {
                        ModelKind::Lit => {
                            let factor = darkening(camera, position);
                            let [r, g, b] =
                                color.map(|channel| (f32::from(channel) * factor) as u8);
                            (&mut batches.opaque, [r, g, b, 0xff])
                        }
                        ModelKind::Ghost(false) => (
                            &mut batches.translucent,
                            [color[0], color[1], color[2], GHOST_ALPHA],
                        ),
                        ModelKind::Ghost(true) => (
                            &mut batches.shadow,
                            [color[0], color[1], color[2], SHADOW_ALPHA],
                        ),
                        _ => (&mut batches.opaque, [color[0], color[1], color[2], 0xff]),
                    };
                    batch.vertex(position, color, [0.0; 2]);
                }
            }
        }
    }
}

/// Rebuilds the meshes from the draw lists of the last tick.
pub(crate) fn sync(
    view: &WorldView,
    sim: &SnowboardSim,
    assets: &SnowboardAssets,
    meshes: &mut Assets<Mesh>,
) {
    let mut batches = Batches {
        opaque: Batch::default(),
        translucent: Batch::default(),
        shadow: Batch::default(),
        slots: view.slots.iter().map(|_| Batch::default()).collect(),
    };
    let frame = &sim.frame_draw;
    if frame.scene {
        for piece in &frame.ground {
            add_ground(piece, sim.run.segments, &mut batches);
        }
        for draw in &frame.models {
            add_model(draw, assets, &sim.camera, &mut batches);
        }
    }
    let Batches {
        opaque,
        translucent,
        shadow,
        slots,
    } = batches;
    let pairs = [
        (&view.opaque, opaque),
        (&view.translucent, translucent),
        (&view.shadow, shadow),
    ]
    .into_iter()
    .chain(view.slots.iter().zip(slots));
    for (handle, batch) in pairs {
        if let Some(mut mesh) = meshes.get_mut(handle) {
            *mesh = batch.build();
        }
    }
}
