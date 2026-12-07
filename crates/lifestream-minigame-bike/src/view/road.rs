//! Builds the road meshes from the visible slices.
//!
//! Each visible slice draws a floor quad and two wall quads to the previous
//! visible slice. Quads group into one mesh per texture. The meshes are
//! rebuilt when the ring generates new slices.

use super::to_bevy;
use crate::sim::{Road, Slice, RING};

use bevy::{
    asset::RenderAssetUsages,
    math::IVec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// Height of the wall tops above the road, in world units (PSX Y up is negative).
const WALL_HEIGHT: i32 = -90;
/// Inset of the floor edges from the road edges, in world units.
const FLOOR_INSET: i32 = 30;
/// UVs of the floor and left-wall quads in vertex order.
const UVS: [[f32; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]];
/// UVs of the right-wall quads in vertex order.
const MIRRORED_UVS: [[f32; 2]; 4] = [[1.0, 0.0], [1.0, 1.0], [0.0, 0.0], [0.0, 1.0]];

/// Collects quads for a texture.
#[derive(Default)]
pub(crate) struct QuadBatch {
    /// Positions in Bevy world axes.
    positions: Vec<[f32; 3]>,
    /// Texture coordinates.
    uvs: Vec<[f32; 2]>,
}

impl QuadBatch {
    /// Adds a quad of four vertices drawn as a two-triangle strip.
    fn push(&mut self, vertices: [Vec3; 4], uvs: &[[f32; 2]; 4]) {
        for index in [0, 1, 2, 1, 3, 2] {
            self.positions.push(vertices[index].to_array());
            self.uvs.push(uvs[index]);
        }
    }

    /// Writes the quads into a mesh.
    fn write(self, mesh: &mut Mesh) {
        let count = self.positions.len();
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0, 1.0, 1.0, 1.0]; count]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_indices(Indices::U32((0..count as u32).collect()));
    }
}

/// Returns an empty road mesh.
pub(crate) fn empty_mesh() -> Mesh {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
    QuadBatch::default().write(&mut mesh);
    mesh
}

/// Returns the four edge points of a slice in Bevy world axes.
///
/// Points 0 and 1 are the floor edges; points 2 and 3 are the wall tops.
fn points(slice: &Slice) -> [Vec3; 4] {
    let half = slice.width / 2;
    let local = [
        IVec3::new(-(half - FLOOR_INSET), 0, 0),
        IVec3::new(half - FLOOR_INSET, 0, 0),
        IVec3::new(-half, WALL_HEIGHT, 0),
        IVec3::new(half, WALL_HEIGHT, 0),
    ];
    local.map(|point| to_bevy(slice.position + slice.matrix.apply(point)))
}

/// Rebuilds the floor and wall meshes from the road ring.
///
/// `floors` and `walls` hold the mesh handles by texture index.
pub(crate) fn rebuild(
    road: &Road,
    floors: &[Handle<Mesh>],
    walls: &[Handle<Mesh>],
    meshes: &mut Assets<Mesh>,
) {
    let mut floor_batches: Vec<QuadBatch> = floors.iter().map(|_| QuadBatch::default()).collect();
    let mut wall_batches: Vec<QuadBatch> = walls.iter().map(|_| QuadBatch::default()).collect();
    let mut previous = points(road.slice(road.generated));
    for step in 1..RING as i32 {
        let slice = road.slice(road.generated + step);
        if slice.hidden {
            continue;
        }
        let current = points(slice);
        let [c0, c1, c2, c3] = current;
        let [p0, p1, p2, p3] = previous;
        if let Some(batch) = floor_batches.get_mut(usize::from(slice.style)) {
            batch.push([p1, c1, p0, c0], &UVS);
        }
        if let Some(batch) = wall_batches.get_mut(usize::from(slice.wall)) {
            batch.push([p2, p0, c2, c0], &UVS);
            batch.push([c3, c1, p3, p1], &MIRRORED_UVS);
        }
        previous = current;
    }
    for (batch, handle) in floor_batches.into_iter().zip(floors) {
        if let Some(mut mesh) = meshes.get_mut(handle) {
            batch.write(&mut mesh);
        }
    }
    for (batch, handle) in wall_batches.into_iter().zip(walls) {
        if let Some(mut mesh) = meshes.get_mut(handle) {
            batch.write(&mut mesh);
        }
    }
}
