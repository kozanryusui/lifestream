//! Floods the foot terrain over shared triangle edges and compares it with the footprint flood.
//!
//! Two triangles connect when they share an edge with the same world X, Y
//! and Z at both ends, so stacked bridge layers stay apart. An edge without
//! a partner connects to the partnerless edges of another mesh that share an
//! end vertex with it: at the Corel bridge, meshes (13, 15) and (14, 15) meet
//! with vertices that do not line up.
//!
//! The report prints the edge statistics and every pair of entrances that
//! the edge flood joins and the footprint flood keeps apart: the gaps that
//! are open to triangles but narrower than the foot footprint.

use super::flood::{self, Mode};
use super::grid::Grid;
use super::input::{Trigger, WorldInput};
use super::surface::{FaceRef, Surface, MESH, MESH_COLUMNS, MESH_ROWS};
use super::trigger;

use anyhow::Result;
use lifestream_formats::world::terrain::permission::ON_FOOT;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// World vertex: wrapped X, height and wrapped Z in world units.
type Vertex = (i32, i32, i32);

/// Prints the triangle flood report.
pub fn report(input: &WorldInput, surface: &Surface, grid: &Grid) -> Result<()> {
    let allowed = flood::mask(ON_FOOT);
    let mut ids: HashMap<FaceRef, usize> = HashMap::new();
    let mut faces = Vec::new();
    for (mesh_index, mesh) in surface.meshes.iter().enumerate() {
        for triangle in 0..mesh.faces.len() {
            let face = FaceRef {
                mesh: mesh_index as u16,
                triangle: triangle as u16,
            };
            ids.insert(face, faces.len());
            faces.push(face);
        }
    }
    let mut edges: HashMap<(Vertex, Vertex), Vec<usize>> = HashMap::new();
    for (id, face) in faces.iter().enumerate() {
        let Some(data) = surface.face(*face) else {
            continue;
        };
        let (mesh_x, mesh_z) = face.mesh_xz();
        let world = |corner: [f64; 3]| -> Vertex {
            (
                (mesh_x * MESH + corner[0] as i32).rem_euclid(MESH_COLUMNS * MESH),
                corner[1] as i32,
                (mesh_z * MESH + corner[2] as i32).rem_euclid(MESH_ROWS * MESH),
            )
        };
        let [a, b, c] = data.corners.map(world);
        for (start, end) in [(a, b), (b, c), (c, a)] {
            edges
                .entry((start.min(end), start.max(end)))
                .or_default()
                .push(id);
        }
    }
    let walkable = |id: usize| {
        faces
            .get(id)
            .and_then(|face| surface.face(*face))
            .is_some_and(|face| allowed & 1 << (face.terrain as u32) != 0)
    };
    let mut parent: Vec<usize> = (0..faces.len()).collect();
    let mut multiplicity: BTreeMap<usize, usize> = BTreeMap::new();
    let mut single: Vec<(Vertex, Vertex, usize)> = Vec::new();
    for ((start, end), list) in &edges {
        *multiplicity.entry(list.len()).or_default() += 1;
        if let [only] = list.as_slice() {
            single.push((*start, *end, *only));
        }
        for pair in list.windows(2) {
            if let [a, b] = pair {
                if walkable(*a) && walkable(*b) {
                    union(&mut parent, *a, *b);
                }
            }
        }
    }
    // An edge without a partner meets the misaligned edges of the next mesh
    // at a shared end vertex.
    let mut junctions = BTreeSet::new();
    for (index, (a_start, a_end, a)) in single.iter().enumerate() {
        for (b_start, b_end, b) in single.iter().skip(index + 1) {
            let (Some(face_a), Some(face_b)) = (faces.get(*a), faces.get(*b)) else {
                continue;
            };
            let shared =
                a_start == b_start || a_start == b_end || a_end == b_start || a_end == b_end;
            if shared && face_a.mesh != face_b.mesh {
                junctions.insert((*face_a.min(face_b), *face_a.max(face_b)));
                if walkable(*a) && walkable(*b) {
                    union(&mut parent, *a, *b);
                }
            }
        }
    }
    println!(
        "triangles: {}, edge keys by triangle count: {multiplicity:?}",
        faces.len()
    );
    println!("edges without a partner: {}", single.len());
    for (start, end, id) in &single {
        if let Some(face) = faces.get(*id) {
            let terrain = surface.face(*face).map(|data| data.terrain);
            println!(
                "  mesh {:?} triangle {} {terrain:?}: {start:?} - {end:?}",
                face.mesh_xz(),
                face.triangle
            );
        }
    }
    for (a, b) in &junctions {
        println!(
            "  joined: mesh {:?} triangle {} - mesh {:?} triangle {}",
            a.mesh_xz(),
            a.triangle,
            b.mesh_xz(),
            b.triangle
        );
    }
    let components: HashSet<usize> = (0..faces.len())
        .filter(|id| walkable(*id))
        .map(|id| find(&mut parent, id))
        .collect();
    println!("foot triangle components: {}", components.len());

    // Entrances that one flood joins and the other keeps apart.
    let foot = flood::label(grid, surface, Mode::Foot, &HashSet::new());
    println!("foot footprint components: {}", foot.count);
    let samples = trigger::points(input, surface)?;
    let mut by_entrance: Vec<(u8, &str, BTreeSet<usize>, BTreeSet<u32>)> = Vec::new();
    for (entrance, samples) in input.entrances.iter().zip(&samples) {
        let Trigger::Mesh { mesh, event } = entrance.trigger else {
            continue;
        };
        let mesh_id = (mesh[1] * MESH_COLUMNS + mesh[0]) as u16;
        let mut triangle_set = BTreeSet::new();
        if let Some(list) = surface.meshes.get(usize::from(mesh_id)) {
            for (triangle, face) in list.faces.iter().enumerate() {
                let reference = FaceRef {
                    mesh: mesh_id,
                    triangle: triangle as u16,
                };
                if face.special.event_index() == Some(event) {
                    if let Some(id) = ids.get(&reference).copied().filter(|id| walkable(*id)) {
                        triangle_set.insert(find(&mut parent, id));
                    }
                }
            }
        }
        let grid_set = trigger::components(grid, &foot, Mode::Foot, samples);
        by_entrance.push((entrance.destination, &entrance.name, triangle_set, grid_set));
    }
    println!("entrance pairs that the edge and footprint floods connect differently:");
    for (index, (a, a_name, a_tri, a_grid)) in by_entrance.iter().enumerate() {
        if a_tri.is_empty() != a_grid.is_empty() {
            println!(
                "  {a} {a_name}: trigger on foot by edges {}, by footprints {}",
                !a_tri.is_empty(),
                !a_grid.is_empty()
            );
        }
        for (b, b_name, b_tri, b_grid) in by_entrance.iter().skip(index + 1) {
            if a_tri.is_empty() || b_tri.is_empty() || a_grid.is_empty() || b_grid.is_empty() {
                continue;
            }
            let by_edges = !a_tri.is_disjoint(b_tri);
            let by_footprints = !a_grid.is_disjoint(b_grid);
            if by_edges != by_footprints {
                println!(
                    "  {a} {a_name} - {b} {b_name}: edges {by_edges}, footprints {by_footprints}"
                );
            }
        }
    }
    Ok(())
}

/// Returns the root of a triangle.
fn find(parent: &mut [usize], mut node: usize) -> usize {
    // Parent entries are triangle ids, so they index the table.
    while parent[node] != node {
        let grand = parent[parent[node]];
        parent[node] = grand;
        node = grand;
    }
    node
}

/// Joins the components of two triangles.
fn union(parent: &mut [usize], a: usize, b: usize) {
    let a = find(parent, a);
    let b = find(parent, b);
    parent[a.max(b)] = a.min(b);
}
