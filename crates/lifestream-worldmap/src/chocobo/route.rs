//! Finds a checked route across current world triangles by matching shared edges.
//!
//! The search uses scene terrain and an unbounded visited set instead of the
//! original fixed 40-entry stack. Missing edges and blocked terrain end paths.

use crate::{
    coordinates,
    terrain::{TerrainAccess, WorldTerrain},
};
use bevy::prelude::*;
use lifestream_formats::world::terrain::attributes::TriangleSpecial;
use std::collections::{BTreeMap, VecDeque};
use std::ops::RangeInclusive;

/// World X range `0x36000..=0x3ffff` where route search uses a fixed destination.
pub(super) const FIXED_TARGET_X: RangeInclusive<f32> = 221184.0..=262143.0;
/// World Z range `0x1c000..=0x25fff` where route search uses a fixed destination.
pub(super) const FIXED_TARGET_Z: RangeInclusive<f32> = 114688.0..=155647.0;
/// World X/Z destination `(0x3a681, 0x2195f)` inside the fixed-target region.
pub(super) const FIXED_TARGET: Vec2 = Vec2::new(239233.0, 137567.0);

/// Selects the route destination for the player's world position.
pub(super) fn target(player: Vec3) -> Vec3 {
    if FIXED_TARGET_X.contains(&player.x) && FIXED_TARGET_Z.contains(&player.z) {
        Vec3::new(FIXED_TARGET.x, player.y, FIXED_TARGET.y)
    } else {
        player
    }
}

/// Canonical mesh X/Z and face index for current terrain geometry.
type Node = (i32, i32, usize);
/// Sorted world endpoints of a triangle edge.
type Edge = ((i32, i32, i32), (i32, i32, i32));

/// Returns world centroids from the source face to the target face when connected.
pub(super) fn find(terrain: &WorldTerrain, source: Vec3, target: Vec3) -> Option<Vec<Vec3>> {
    let source_hit = terrain.sample(&source, source.y)?;
    let target_hit = terrain.sample(&target, target.y)?;
    let start = (source_hit.mesh.x, source_hit.mesh.y, source_hit.triangle);
    let goal = (target_hit.mesh.x, target_hit.mesh.y, target_hit.triangle);
    let mut edges: BTreeMap<Edge, Vec<Node>> = BTreeMap::new();
    let mut face_edges: BTreeMap<Node, [Edge; 3]> = BTreeMap::new();
    let mut centers: BTreeMap<Node, Vec3> = BTreeMap::new();
    for mesh_z in 0..coordinates::MESH_ROWS {
        for mesh_x in 0..coordinates::MESH_COLUMNS {
            let (_, mesh) = terrain.mesh(IVec2::new(mesh_x, mesh_z));
            for (index, face) in mesh.faces.iter().enumerate() {
                if !TerrainAccess::Chocobo.allows(&face.attributes.terrain)
                    || face.attributes.special == TriangleSpecial::MeshEvent4
                {
                    continue;
                }
                let mut vertices = Vec::with_capacity(3);
                for vertex in face.vertices {
                    let Some(position) = mesh.positions.get(usize::from(vertex)) else {
                        break;
                    };
                    let world = Vec3::new(
                        (mesh_x * coordinates::MESH_EXTENT) as f32 + position.x,
                        position.y,
                        (mesh_z * coordinates::MESH_EXTENT) as f32 + position.z,
                    );
                    vertices.push(world);
                }
                let [a, b, c] = vertices.as_slice() else {
                    continue;
                };
                let node = (mesh_x, mesh_z, index);
                let links = [edge(a, b), edge(b, c), edge(c, a)];
                for link in &links {
                    edges.entry(*link).or_default().push(node);
                }
                face_edges.insert(node, links);
                centers.insert(
                    node,
                    coordinates::canonical(&Vec3::new(
                        (a.x + b.x + c.x) / 3.0,
                        (a.y + b.y + c.y) / 3.0,
                        (a.z + b.z + c.z) / 3.0,
                    )),
                );
            }
        }
    }
    if !centers.contains_key(&start) || !centers.contains_key(&goal) {
        return None;
    }
    let mut queue = VecDeque::from([start]);
    let mut previous: BTreeMap<Node, Option<Node>> = BTreeMap::from([(start, None)]);
    while let Some(node) = queue.pop_front() {
        if node == goal {
            break;
        }
        let Some(links) = face_edges.get(&node) else {
            continue;
        };
        for link in links {
            let Some(neighbors) = edges.get(link) else {
                continue;
            };
            for neighbor in neighbors {
                if previous.contains_key(neighbor) {
                    continue;
                }
                previous.insert(*neighbor, Some(node));
                queue.push_back(*neighbor);
            }
        }
    }
    if !previous.contains_key(&goal) {
        return None;
    }
    let mut path = Vec::new();
    let mut cursor = goal;
    loop {
        path.push(*centers.get(&cursor)?);
        let prior = previous.get(&cursor)?;
        let Some(prior) = prior else {
            break;
        };
        cursor = *prior;
    }
    path.reverse();
    Some(path)
}

/// Sorts an edge's canonical world endpoints for cross-mesh comparison.
fn edge(a: &Vec3, b: &Vec3) -> Edge {
    let a = coordinates::canonical(a);
    let b = coordinates::canonical(b);
    // Bridge sway may move shared vertices between integer coordinates. Quantize
    // both copies to the same source-resolution grid before matching edges.
    let a = (a.x.round() as i32, a.y.round() as i32, a.z.round() as i32);
    let b = (b.x.round() as i32, b.y.round() as i32, b.z.round() as i32);
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}
