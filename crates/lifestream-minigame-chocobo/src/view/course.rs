//! Builds and shows the course polygons and billboards.
//!
//! Each visibility group becomes an opaque and a semi-transparent mesh with
//! vertex colors. Every frame the groups of the camera window show and the
//! others hide. A shown mesh leaves out each triangle with a vertex at or
//! behind the camera plane, as the original does instead of clipping it
//! (`0077b9d4`, `0077bca4`: clip `w` must exceed 0), so a wall that passes the
//! eye does not cover the track. Billboards face the camera: they keep the projected width of
//! the base point and reach the projected height of their top point.

use super::{scene_entity, scene_layer};
use crate::{
    assets::ChocoboAssets,
    data::LONG_MIRRORED_SPRITES,
    sim::{ChocoboSim, Phase},
};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use lifestream_formats::minigame::chocobo::{
    ChocoboCourse, ChocoboCourseId, CoursePrimitive, ShadedQuad, ShadedTriangle,
};

/// Texture coordinate inset of the billboard textures: `0x3cf5c28f` is
/// `0.03`, `0x3f70a3d7` is `0.94`.
const SPRITE_UV: (f32, f32) = (0.03, 0.94);

/// Sprite of the short course that keeps the texture upright; every other
/// short course sprite flips its texture vertically.
const SHORT_UPRIGHT_SPRITE: usize = 0x48;

/// Holds a group polygon mesh and its source positions.
struct GroupMesh {
    /// Polygon entity.
    entity: Entity,
    /// Mesh asset whose indices list the drawn triangles.
    handle: Handle<Mesh>,
    /// Vertex positions in Bevy world axes, three per triangle.
    positions: Vec<Vec3>,
    /// Indices written last, to skip unchanged uploads.
    drawn: Vec<u32>,
}

/// Holds the entities of a visibility group.
pub(crate) struct GroupView {
    /// Opaque and semi-transparent polygon meshes.
    meshes: Vec<GroupMesh>,
    /// Billboards of the group with their sprite index.
    sprites: Vec<(usize, Entity)>,
}

/// Holds the course entities.
#[derive(Resource)]
pub(crate) struct CourseView {
    /// Groups in course order.
    groups: Vec<GroupView>,
    /// First group per waypoint.
    group_starts: Vec<usize>,
    /// Sky triangle entities.
    sky: Vec<Entity>,
    /// Billboard base points and sizes by sprite index.
    sprites: Vec<(Vec3, f32, f32)>,
}

/// Collects shaded triangles into a mesh.
#[derive(Default)]
struct ShadedBatch {
    /// Positions in Bevy world axes.
    positions: Vec<[f32; 3]>,
    /// Vertex colors.
    colors: Vec<[f32; 4]>,
}

impl ShadedBatch {
    /// Adds a triangle.
    fn triangle(&mut self, positions: [[i16; 3]; 3], colors: [[u8; 3]; 3]) {
        for (position, color) in positions.iter().zip(colors.iter()) {
            self.positions.push(to_bevy(*position).to_array());
            self.colors.push([
                f32::from(color[0]) / 255.0,
                f32::from(color[1]) / 255.0,
                f32::from(color[2]) / 255.0,
                1.0,
            ]);
        }
    }

    /// Adds a course triangle.
    fn shaded_triangle(&mut self, triangle: &ShadedTriangle) {
        self.triangle(triangle.positions, triangle.colors);
    }

    /// Adds a course quad as the PSX triangles 0-1-2 and 1-3-2.
    fn shaded_quad(&mut self, quad: &ShadedQuad) {
        let [p0, p1, p2, p3] = quad.positions;
        let [c0, c1, c2, c3] = quad.colors;
        self.triangle([p0, p1, p2], [c0, c1, c2]);
        self.triangle([p1, p3, p2], [c1, c3, c2]);
    }

    /// Builds the mesh, or `None` without triangles.
    fn build(self) -> Option<Mesh> {
        if self.positions.is_empty() {
            return None;
        }
        let count = self.positions.len();
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; count]);
        mesh.insert_indices(Indices::U32((0..count as u32).collect()));
        Some(mesh)
    }
}

/// Converts a course point to Bevy world axes; both are Y-up.
pub(crate) fn to_bevy(position: [i16; 3]) -> Vec3 {
    Vec3::new(
        f32::from(position[0]),
        f32::from(position[1]),
        f32::from(position[2]),
    )
}

/// Returns a billboard quad with corners at `x` in `-0.5..=0.5` and `y` in
/// `0..=1`, sampling the texture inset.
fn sprite_mesh(flip: bool) -> Mesh {
    let (low, high) = SPRITE_UV;
    let (base_v, top_v) = if flip { (high, low) } else { (low, high) };
    let positions = vec![
        [-0.5, 0.0, 0.0],
        [-0.5, 1.0, 0.0],
        [0.5, 0.0, 0.0],
        [0.5, 1.0, 0.0],
    ];
    let uvs = vec![[low, base_v], [low, top_v], [high, base_v], [high, top_v]];
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4]);
    // The vertex color `0xa0ffffff` is white; additive sprites ignore its
    // alpha and add the full texture color.
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0, 1.0, 1.0, 1.0]; 4]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(vec![0, 1, 2, 1, 3, 2]));
    mesh
}

/// Spawns the course entities.
pub(crate) fn spawn(
    commands: &mut Commands,
    assets: &ChocoboAssets,
    course_id: &ChocoboCourseId,
    meshes: &mut Assets<Mesh>,
) -> CourseView {
    let course: &ChocoboCourse = &assets.course;
    let upright = meshes.add(sprite_mesh(false));
    let flipped = meshes.add(sprite_mesh(true));
    let texture_index: &[u8] = match course_id {
        ChocoboCourseId::Long => &crate::data::LONG_SPRITE_TEXTURE_INDEX,
        ChocoboCourseId::Short => &crate::data::SHORT_SPRITE_TEXTURE_INDEX,
    };
    let flips = |sprite: usize| match course_id {
        ChocoboCourseId::Long => LONG_MIRRORED_SPRITES.contains(&((sprite + 1) as u16)),
        ChocoboCourseId::Short => sprite != SHORT_UPRIGHT_SPRITE,
    };
    let mut groups = Vec::with_capacity(course.groups.len());
    for group in &course.groups {
        let mut opaque = ShadedBatch::default();
        let mut translucent = ShadedBatch::default();
        let mut sprites = Vec::new();
        for primitive in group {
            match primitive {
                CoursePrimitive::Triangle(index) => {
                    if let Some(triangle) = course.triangles.get(usize::from(*index)) {
                        let batch = if triangle.opaque {
                            &mut opaque
                        } else {
                            &mut translucent
                        };
                        batch.shaded_triangle(triangle);
                    }
                }
                CoursePrimitive::Quad(index) => {
                    if let Some(quad) = course.quads.get(usize::from(*index)) {
                        let batch = if quad.opaque {
                            &mut opaque
                        } else {
                            &mut translucent
                        };
                        batch.shaded_quad(quad);
                    }
                }
                CoursePrimitive::Sprite(index) => {
                    let sprite = usize::from(*index);
                    let texture = texture_index.get(sprite).copied().unwrap_or(0);
                    let Some(material) = assets.sprite_materials.get(usize::from(texture)) else {
                        continue;
                    };
                    let mesh = if flips(sprite) {
                        flipped.clone()
                    } else {
                        upright.clone()
                    };
                    let entity = commands
                        .spawn((
                            Mesh3d(mesh),
                            MeshMaterial3d(material.clone()),
                            Transform::default(),
                            Visibility::Hidden,
                            NoFrustumCulling,
                            scene_layer(),
                            scene_entity(),
                        ))
                        .id();
                    sprites.push((sprite, entity));
                }
            }
        }
        let mut entities = Vec::new();
        for (batch, material) in [(opaque, &assets.opaque), (translucent, &assets.translucent)] {
            let positions: Vec<Vec3> = batch.positions.iter().copied().map(Vec3::from).collect();
            if let Some(mesh) = batch.build() {
                let drawn = (0..positions.len() as u32).collect();
                let handle = meshes.add(mesh);
                let entity = commands
                    .spawn((
                        Mesh3d(handle.clone()),
                        MeshMaterial3d(material.clone()),
                        Visibility::Hidden,
                        scene_layer(),
                        scene_entity(),
                    ))
                    .id();
                entities.push(GroupMesh {
                    entity,
                    handle,
                    positions,
                    drawn,
                });
            }
        }
        groups.push(GroupView {
            meshes: entities,
            sprites,
        });
    }
    // The sky stream draws with blending disabled, whatever the primitive
    // codes of its triangles say.
    let mut sky = Vec::new();
    let mut sky_batch = ShadedBatch::default();
    for triangle in &course.sky {
        sky_batch.shaded_triangle(triangle);
    }
    if let Some(mesh) = sky_batch.build() {
        sky.push(
            commands
                .spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(assets.opaque.clone()),
                    Visibility::Hidden,
                    scene_layer(),
                    scene_entity(),
                ))
                .id(),
        );
    }
    let sprites = course
        .sprites
        .iter()
        .map(|sprite| {
            (
                to_bevy(sprite.position),
                f32::from(sprite.width),
                f32::from(sprite.height),
            )
        })
        .collect();
    CourseView {
        groups,
        group_starts: course.group_starts.clone(),
        sky,
        sprites,
    }
}

/// Shows the groups of the camera window, the sky and the facing billboards.
pub(crate) fn sync(
    view: &mut CourseView,
    sim: &ChocoboSim,
    camera: &Transform,
    visibilities: &mut Query<&mut Visibility>,
    transforms: &mut Query<&mut Transform, Without<super::ChocoboCamera>>,
    meshes: &mut Assets<Mesh>,
) {
    let count = view.group_starts.len() as i32;
    let mut visible = vec![false; view.groups.len()];
    // Only race frames draw the course.
    if count > 0 && sim.phase == Phase::Race {
        let (start, end) = sim.camera.window;
        let start = (start + count) % count;
        let end = (end + count) % count;
        let ranges = if end < start {
            [(0, end), (start, count)]
        } else {
            [(start, end), (0, 0)]
        };
        for (first, last) in ranges {
            if last <= first {
                continue;
            }
            let Some(group) = view.group_starts.get(first as usize).copied() else {
                continue;
            };
            for offset in 0..(last - first) as usize {
                if let Some(slot) = visible.get_mut(group + offset) {
                    *slot = true;
                }
            }
        }
    }
    let forward = camera.forward().as_vec3();
    let right = camera.right().as_vec3();
    let up = camera.up().as_vec3();
    let eye = camera.translation;
    for (group, shown) in view.groups.iter_mut().zip(&visible) {
        let flag = if *shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for mesh in &mut group.meshes {
            if let Ok(mut visibility) = visibilities.get_mut(mesh.entity) {
                *visibility = flag;
            }
            if !*shown {
                continue;
            }
            // The view depth stands for clip w; a triangle draws only with all
            // three vertices in front of the camera plane.
            let drawn: Vec<u32> = mesh
                .positions
                .chunks_exact(3)
                .enumerate()
                .filter(|(_, triangle)| {
                    triangle
                        .iter()
                        .all(|vertex| (*vertex - eye).dot(forward) > 0.0)
                })
                .flat_map(|(index, _)| {
                    let first = index as u32 * 3;
                    [first, first + 1, first + 2]
                })
                .collect();
            if drawn != mesh.drawn {
                if let Some(mut asset) = meshes.get_mut(&mesh.handle) {
                    asset.insert_indices(Indices::U32(drawn.clone()));
                }
                mesh.drawn = drawn;
            }
        }
        for (sprite, entity) in &group.sprites {
            let Some((base, width, height)) = view.sprites.get(*sprite).copied() else {
                continue;
            };
            // Billboards draw at every distance in front of the camera; the
            // extent below needs a positive base depth.
            let depth = (base - eye).dot(forward);
            let show = *shown && depth > 0.0;
            if let Ok(mut visibility) = visibilities.get_mut(*entity) {
                *visibility = if show {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
            if !show {
                continue;
            }
            // The top point lies `height * 4` below the base on the course
            // Y axis; its projection onto the base depth sets the extent.
            let top = base - Vec3::new(0.0, height * 4.0, 0.0);
            let top_depth = (top - eye).dot(forward);
            let extent = if top_depth > 0.0 {
                let projected = eye + (top - eye) * (depth / top_depth);
                (projected - base).dot(up)
            } else {
                0.0
            };
            if let Ok(mut transform) = transforms.get_mut(*entity) {
                transform.translation = base;
                transform.rotation = Quat::from_mat3(&Mat3::from_cols(right, up, -forward));
                transform.scale = Vec3::new(width, extent, 1.0);
            }
        }
    }
    let sky = if sim.sky {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for entity in &view.sky {
        if let Ok(mut visibility) = visibilities.get_mut(*entity) {
            *visibility = sky;
        }
    }
}
