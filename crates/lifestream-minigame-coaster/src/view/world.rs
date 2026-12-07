//! Builds the world, actor and rail meshes of a tick.
//!
//! The ride draws its triangles anew every tick with the fog of the camera
//! depth. The view does the same: it rebuilds an opaque and an additive mesh
//! from the visible world triangles, the drawn actors and the score popup,
//! and a textured mesh from the visible rail segments.
//!
//! # Faces
//!
//! The ride culls back faces; its rail segments draw two quads with
//! opposite windings, one per side. In Bevy axes the ride's front faces wind
//! clockwise, so the triangles reverse their winding.
//!
//! # Fog
//!
//! Every vertex color takes the factor `1 - (depth - 10410) / (14300 -
//! 10410)`, clamped to `0..=1`, of its camera depth; each channel truncates.
//! Rail vertices take the gray `factor * 255`.
//!
//! # Coordinate space
//!
//! Ride positions use PSX world units with Y pointing down. Bevy world axes
//! negate Y and Z: `(x, -y, -z)`, a turn by 180 degrees about X.

use super::{scene_entity, scene_layer};
use crate::{
    assets::CoasterAssets,
    sim::{
        actors::ActorDraw,
        math::{effect_rotation, rotation},
        track::View,
        CoasterSim, PopupDraw,
    },
};

use lifestream_render::model::ModelMaterial;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use lifestream_formats::minigame::coaster::{CoasterData, CoasterTriangle};

/// Camera depth where the fog starts: `0x28aa`.
const FOG_NEAR: f32 = 10410.0;
/// Camera depth where the fog hides everything: `0x37dc`.
const FOG_FAR: f32 = 14300.0;
/// Rail points between the start and the end of a rail segment.
const RAIL_SEGMENT: usize = 8;
/// Popup position in view axes.
const POPUP_POSITION: Vec3 = Vec3::new(130.0, 0.0, 400.0);
/// Popup scale: `0x200 / 0x1000`.
const POPUP_SCALE: f32 = 0.125;

/// Converts a ride position to Bevy world axes.
pub(crate) fn to_bevy(position: Vec3) -> Vec3 {
    Vec3::new(position.x, -position.y, -position.z)
}

/// Returns the fog factor of a camera depth.
fn fog(depth: f32) -> f32 {
    if depth < FOG_NEAR {
        1.0
    } else if depth <= FOG_FAR {
        1.0 - (depth - FOG_NEAR) / (FOG_FAR - FOG_NEAR)
    } else {
        0.0
    }
}

/// Collects triangles with vertex colors.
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
    /// Adds a vertex at a ride position with a color in 8-bit channels.
    fn vertex(&mut self, view: &View, position: Vec3, color: [u8; 3], uv: [f32; 2]) {
        let factor = fog(view.to_view(position).z);
        let color = color.map(|channel| (f32::from(channel) * factor) as u8);
        self.positions.push(to_bevy(position).to_array());
        self.colors.push([
            f32::from(color[0]) / 255.0,
            f32::from(color[1]) / 255.0,
            f32::from(color[2]) / 255.0,
            1.0,
        ]);
        self.uvs.push(uv);
    }

    /// Adds a ride triangle whose vertices `place` moves to ride positions.
    fn triangle(&mut self, view: &View, triangle: &CoasterTriangle, place: impl Fn(Vec3) -> Vec3) {
        // Reversed winding: the ride's front faces wind clockwise in Bevy axes.
        for index in [0, 2, 1] {
            let vertex = triangle.vertices[index];
            let position = place(IVec3::from(vertex.map(i32::from)).as_vec3());
            self.vertex(view, position, triangle.colors[index], [0.0, 0.0]);
        }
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

/// Holds the world mesh entities.
#[derive(Resource)]
pub(crate) struct WorldView {
    /// Opaque triangles.
    opaque: Handle<Mesh>,
    /// Additive triangles.
    additive: Handle<Mesh>,
    /// Rail quads.
    rails: Handle<Mesh>,
}

/// Spawns the world mesh entities.
pub(crate) fn spawn(
    commands: &mut Commands,
    assets: &CoasterAssets,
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
        additive: add(&assets.additive),
        rails: add(&assets.rail),
    }
}

/// Rebuilds the meshes from the draw state of the last tick.
pub(crate) fn sync(view: &WorldView, sim: &CoasterSim, meshes: &mut Assets<Mesh>) {
    let data = &sim.data;
    let camera = &sim.view;
    let mut opaque = Batch::default();
    let mut additive = Batch::default();
    let mut rails = Batch::default();
    if sim.drawing {
        for id in &sim.drawn_world {
            if let Some(triangle) = data.triangles.get(usize::from(*id)) {
                let batch = if triangle.additive {
                    &mut additive
                } else {
                    &mut opaque
                };
                batch.triangle(camera, triangle, |vertex| vertex);
            }
        }
        for actor in &sim.actors.drawn {
            actor_triangles(data, camera, actor, &mut opaque, &mut additive);
        }
        if let Some(popup) = &sim.popup_draw {
            popup_triangles(data, camera, popup, &mut opaque, &mut additive);
        }
        for point in &sim.drawn_rails {
            rail_quads(data, camera, usize::from(*point), &mut rails);
        }
    }
    for (handle, batch) in [
        (&view.opaque, opaque),
        (&view.additive, additive),
        (&view.rails, rails),
    ] {
        if let Some(mut mesh) = meshes.get_mut(handle) {
            *mesh = batch.build();
        }
    }
}

/// Returns the triangles of a model.
fn model_triangles(data: &CoasterData, model: i32) -> &[CoasterTriangle] {
    usize::try_from(model)
        .ok()
        .and_then(|model| data.models.get(model))
        .and_then(|model| {
            data.triangles
                .get(model.first_triangle..model.first_triangle + model.triangle_count)
        })
        .unwrap_or(&[])
}

/// Adds the triangles of a drawn actor.
fn actor_triangles(
    data: &CoasterData,
    camera: &View,
    actor: &ActorDraw,
    opaque: &mut Batch,
    additive: &mut Batch,
) {
    let turn = rotation(actor.rotation.map(i32::from));
    let origin = actor.position.as_vec3();
    for triangle in model_triangles(data, actor.model) {
        let batch = if triangle.additive {
            &mut *additive
        } else {
            &mut *opaque
        };
        batch.triangle(camera, triangle, |vertex| origin + turn * vertex);
    }
}

/// Adds the triangles of the score popup, which stands at a fixed place in
/// front of the camera.
fn popup_triangles(
    data: &CoasterData,
    camera: &View,
    popup: &PopupDraw,
    opaque: &mut Batch,
    additive: &mut Batch,
) {
    let turn = effect_rotation(popup.rotation.map(i32::from));
    let to_world = camera.rotation.transpose();
    let eye = camera.position.as_vec3();
    for triangle in model_triangles(data, popup.model) {
        let batch = if triangle.additive {
            &mut *additive
        } else {
            &mut *opaque
        };
        batch.triangle(camera, triangle, |vertex| {
            eye + to_world * (turn * (vertex * POPUP_SCALE) + POPUP_POSITION)
        });
    }
}

/// Adds the two quads of a rail segment, one per side.
///
/// The segment joins rail 0 points `n` and `n + 8` with rail 1 points
/// `n + 1` and `n + 9`. The quads have opposite windings and mirrored
/// texture coordinates along the track.
fn rail_quads(data: &CoasterData, camera: &View, point: usize, batch: &mut Batch) {
    let rail = |rail: usize, index: usize| {
        data.rails[rail]
            .get(index)
            .map(|point| IVec3::from(point.map(i32::from)).as_vec3())
    };
    let (Some(a0), Some(b0), Some(a1), Some(b1)) = (
        rail(0, point),
        rail(1, point + 1),
        rail(0, point + RAIL_SEGMENT),
        rail(1, point + RAIL_SEGMENT + 1),
    ) else {
        return;
    };
    // Quad vertex order 0, 1, 2, 3 draws the triangles 0-1-2 and 1-3-2,
    // reversed like the triangles.
    let quads = [
        [
            (a0, [1.0, 0.0]),
            (a1, [0.0, 0.0]),
            (b0, [1.0, 1.0]),
            (b1, [0.0, 1.0]),
        ],
        [
            (a0, [0.0, 0.0]),
            (b0, [0.0, 1.0]),
            (a1, [1.0, 0.0]),
            (b1, [1.0, 1.0]),
        ],
    ];
    for quad in quads {
        for index in [0, 2, 1, 1, 2, 3] {
            let (position, uv) = quad[index];
            // White under the fog gives the gray `factor * 255`.
            batch.vertex(camera, position, [0xff; 3], uv);
        }
    }
}
