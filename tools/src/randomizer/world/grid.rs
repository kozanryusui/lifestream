//! Samples the surface on a 64-unit grid and stores the footprint of each sample.
//!
//! A grid node is a grid point together with a floor layer: points below a
//! bridge hold a node for the bridge deck and one for the ground. Each node
//! stores the terrain types below the centre and the four probes that the
//! world map movement checks, at the probe radius of 200 units (foot,
//! chocobos, Buggy, Highwind) and of 350 units (Tiny Bronco). A travel mode
//! accepts a node when every probe lies on a terrain type of its set.
//!
//! # Coordinate space
//!
//! Grid point `(gx, gz)` lies at world `(gx * 64, gz * 64)`. A mesh holds
//! 128 by 128 points; point ids run mesh by mesh, row-major inside a mesh.
//! Probes sample at the node height, as the movement probes sample at the
//! height of the moving actor.

use super::surface::{FaceRef, Surface, MESH, MESH_COLUMNS, MESH_ROWS};

use anyhow::{anyhow, Result};
use lifestream_formats::world::terrain::attributes::TriangleSpecial;
use std::ops::Range;
use std::thread;

/// Grid step in world units; `0x2000 / 64 = 128` points per mesh edge.
pub const STEP: i32 = 64;
/// Grid points per mesh edge.
const CELLS: i32 = MESH / STEP;
/// Grid points along the world X axis.
pub const GRID_X: i32 = MESH_COLUMNS * CELLS;
/// Grid points along the world Z axis.
pub const GRID_Z: i32 = MESH_ROWS * CELLS;
/// Faces of a point whose heights differ by less than this are one layer,
/// in world units. Points on a shared edge hit both faces at one height.
const LAYER_GAP: f64 = 16.0;
/// Terrain bit set for a probe that finds no floor; no travel set holds it.
pub const MISSING: u32 = 1 << 31;
/// Probe radius of the foot, chocobo, Buggy and Highwind footprints.
const NEAR: i32 = 200;
/// Probe radius of the Tiny Bronco footprint.
const FAR: i32 = 350;

/// Holds the footprint of a grid node.
#[derive(Clone, Copy)]
pub struct Node {
    /// Floor face below the grid point.
    pub face: FaceRef,
    /// Floor height in world units.
    pub height: f32,
    /// Terrain bits of the centre and the probes at 200 units; [`MISSING`]
    /// for a probe without floor.
    pub near: u32,
    /// Terrain bits of the centre and the probes at 350 units.
    pub far: u32,
    /// Lowest floor height of the centre and the probes at 200 units.
    pub low: i16,
    /// Highest floor height of the centre and the probes at 200 units.
    pub high: i16,
    /// Whether the centre or a probe at 200 units lies on a mesh event 4
    /// triangle, which blocks rider placement.
    pub event4: bool,
}

/// Holds every grid node of the surface.
pub struct Grid {
    /// First node of each point; the nodes of point `p` are
    /// `start[p]..start[p + 1]`.
    start: Vec<u32>,
    /// Nodes in point order.
    pub nodes: Vec<Node>,
}

impl Grid {
    /// Samples every grid point of the surface on all threads.
    pub fn build(surface: &Surface) -> Result<Self> {
        let meshes = surface.meshes.len();
        let workers = thread::available_parallelism().map_or(4, |count| count.get());
        let chunk = meshes.div_ceil(workers);
        let parts = thread::scope(|scope| {
            let handles: Vec<_> = (0..meshes)
                .step_by(chunk.max(1))
                .map(|first| {
                    let last = (first + chunk).min(meshes);
                    scope.spawn(move || {
                        (first..last)
                            .map(|mesh| sample_mesh(surface, mesh))
                            .collect::<Result<Vec<_>>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .map_err(|_| anyhow!("a grid worker failed"))
                        .and_then(|part| part)
                })
                .collect::<Result<Vec<_>>>()
        })?;
        let points = (GRID_X * GRID_Z) as usize;
        let mut start = Vec::with_capacity(points + 1);
        let mut nodes = Vec::with_capacity(points + points / 64);
        for (counts, mesh_nodes) in parts.into_iter().flatten() {
            let mut total = nodes.len();
            for count in counts {
                start.push(u32::try_from(total)?);
                total += usize::from(count);
            }
            nodes.extend(mesh_nodes);
        }
        start.push(u32::try_from(nodes.len())?);
        Ok(Self { start, nodes })
    }

    /// Returns the point id of a wrapped grid coordinate.
    pub fn point(gx: i32, gz: i32) -> usize {
        let gx = gx.rem_euclid(GRID_X);
        let gz = gz.rem_euclid(GRID_Z);
        let mesh = (gz / CELLS) * MESH_COLUMNS + gx / CELLS;
        (mesh * CELLS * CELLS + (gz % CELLS) * CELLS + gx % CELLS) as usize
    }

    /// Returns the grid coordinate of a point id.
    pub fn coordinate(point: usize) -> (i32, i32) {
        let point = point as i32;
        let mesh = point / (CELLS * CELLS);
        let inside = point % (CELLS * CELLS);
        (
            (mesh % MESH_COLUMNS) * CELLS + inside % CELLS,
            (mesh / MESH_COLUMNS) * CELLS + inside / CELLS,
        )
    }

    /// Returns the node ids of a point.
    pub fn layers(&self, point: usize) -> Range<usize> {
        match (self.start.get(point), self.start.get(point + 1)) {
            (Some(first), Some(end)) => *first as usize..*end as usize,
            _ => 0..0,
        }
    }

    /// Returns every node id with the grid coordinate of its point.
    pub fn each(&self) -> impl Iterator<Item = (usize, i32, i32)> + '_ {
        (0..(GRID_X * GRID_Z) as usize).flat_map(move |point| {
            let (gx, gz) = Self::coordinate(point);
            self.layers(point).map(move |node| (node, gx, gz))
        })
    }

    /// Returns the point id of a node.
    pub fn point_of(&self, node: usize) -> usize {
        // The start table rises, so the last point whose start is at most the
        // node id holds the node.
        self.start
            .partition_point(|first| *first as usize <= node)
            .saturating_sub(1)
    }

    /// Returns the node of a point whose floor is closest to a height.
    pub fn layer(&self, point: usize, height: f32) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        for node in self.layers(point) {
            let score = (self.nodes.get(node)?.height - height).abs();
            if best.is_none_or(|(prior, _)| score < prior) {
                best = Some((score, node));
            }
        }
        best.map(|(_, node)| node)
    }

    /// Returns the node nearest to a world X/Z position, on the floor closest
    /// to a height.
    pub fn nearest(&self, x: i32, z: i32, height: f32) -> Option<usize> {
        let gx = (x + STEP / 2).div_euclid(STEP);
        let gz = (z + STEP / 2).div_euclid(STEP);
        self.layer(Self::point(gx, gz), height)
    }
}

/// Samples the grid points of a canonical mesh.
///
/// Returns the node count of each point in point order and the nodes.
fn sample_mesh(surface: &Surface, mesh_index: usize) -> Result<(Vec<u16>, Vec<Node>)> {
    let mesh = surface
        .meshes
        .get(mesh_index)
        .ok_or_else(|| anyhow!("mesh {mesh_index} is missing"))?;
    let mesh_id = u16::try_from(mesh_index)?;
    let origin_x = (mesh_index as i32 % MESH_COLUMNS) * MESH;
    let origin_z = (mesh_index as i32 / MESH_COLUMNS) * MESH;
    // Collects (point, triangle, height) for every grid point inside a face.
    let mut hits = Vec::new();
    for (triangle, face) in mesh.faces.iter().enumerate() {
        let (low, high) = face.bounds();
        let range = |low: f64, high: f64| {
            let first = ((low / f64::from(STEP)).ceil() as i32).max(0);
            let last = ((high / f64::from(STEP)).floor() as i32).min(CELLS - 1);
            first..=last
        };
        for cell_z in range(low[1], high[1]) {
            for cell_x in range(low[0], high[0]) {
                if let Some(height) =
                    face.height(f64::from(cell_x * STEP), f64::from(cell_z * STEP))
                {
                    hits.push((
                        (cell_z * CELLS + cell_x) as u16,
                        u16::try_from(triangle)?,
                        height,
                    ));
                }
            }
        }
    }
    hits.sort_by_key(|(point, triangle, _)| (*point, *triangle));
    let mut counts = vec![0u16; (CELLS * CELLS) as usize];
    let mut nodes = Vec::with_capacity(hits.len());
    let mut index = 0;
    while index < hits.len() {
        let point = hits.get(index).map_or(0, |hit| hit.0);
        let end = hits[index..]
            .iter()
            .position(|hit| hit.0 != point)
            .map_or(hits.len(), |offset| index + offset);
        // Keeps the first face of each layer, as the floor query keeps the
        // first face on equal heights.
        let mut layers: Vec<(u16, f64)> = Vec::new();
        for (_, triangle, height) in &hits[index..end] {
            if layers
                .iter()
                .all(|(_, layer)| (layer - height).abs() >= LAYER_GAP)
            {
                layers.push((*triangle, *height));
            }
        }
        let x = origin_x + i32::from(point) % CELLS * STEP;
        let z = origin_z + i32::from(point) / CELLS * STEP;
        for (triangle, height) in layers {
            let face = FaceRef {
                mesh: mesh_id,
                triangle,
            };
            nodes.push(footprint(surface, face, x, z, height));
            if let Some(count) = counts.get_mut(usize::from(point)) {
                *count += 1;
            }
        }
        index = end;
    }
    Ok((counts, nodes))
}

/// Samples the probes of a node at a world X/Z position.
pub fn footprint(surface: &Surface, face: FaceRef, x: i32, z: i32, height: f64) -> Node {
    let centre = surface.face(face);
    let centre_bits = centre.map_or(MISSING, |face| 1 << (face.terrain as u32));
    let mut node = Node {
        face,
        height: height as f32,
        near: centre_bits,
        far: centre_bits,
        low: height as i16,
        high: height as i16,
        event4: centre.is_some_and(|face| face.special == TriangleSpecial::MeshEvent4),
    };
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        match surface
            .sample(x + dx * NEAR, z + dz * NEAR, height)
            .and_then(|hit| Some((hit, surface.face(hit.face)?)))
        {
            Some((hit, probe)) => {
                node.near |= 1 << (probe.terrain as u32);
                node.low = node.low.min(hit.height as i16);
                node.high = node.high.max(hit.height as i16);
                node.event4 |= probe.special == TriangleSpecial::MeshEvent4;
            }
            None => node.near |= MISSING,
        }
        node.far |= surface
            .sample(x + dx * FAR, z + dz * FAR, height)
            .and_then(|hit| surface.face(hit.face))
            .map_or(MISSING, |probe| 1 << (probe.terrain as u32));
    }
    node
}
