//! Loads the surface terrain of a story stage or the underwater map and samples
//! it like the world map.
//!
//! [`Surface`] holds the 36 by 28 canonical meshes: the surface with the
//! replacement blocks of the stage applied, or the underwater blocks repeated
//! over the world ([`Surface::load_underwater`]). [`Surface::sample`] selects the floor face
//! below a point like the world map terrain query: the front-facing face that
//! contains the point and whose height is closest to the given height, the
//! first face in source order on equal scores.
//!
//! # Coordinate space
//!
//! All positions are native world units: the X/Z mesh index times `0x2000`
//! plus the mesh-local position. Y is the native height, which the meshes
//! store relative to a mesh origin at height 0. X and Z wrap at the world
//! edges.

use crate::data::DataPath;

use anyhow::{Context, Result};
use lifestream_formats::world::terrain::attributes::{TerrainType, TriangleSpecial};
use lifestream_formats::world::terrain::mesh::TerrainMesh;
use lifestream_formats::world::terrain::stage::{TerrainStage, STAGE_REPLACEMENTS};
use lifestream_formats::WorldTerrainMap;
use lifestream_vfs::VFSPath;

/// Mesh edge length in world units.
pub const MESH: i32 = 0x2000;
/// Number of meshes along the world X axis.
pub const MESH_COLUMNS: i32 = 36;
/// Number of meshes along the world Z axis.
pub const MESH_ROWS: i32 = 28;
/// Number of meshes along a block edge.
const BLOCK_EDGE: i32 = 4;
/// Number of blocks along the world X axis.
const BLOCK_COLUMNS: i32 = MESH_COLUMNS / BLOCK_EDGE;
/// Underwater source block columns and rows.
const UNDERWATER_BLOCKS: [i32; 2] = [3, 4];
/// Canonical block X and Z where the underwater source blocks begin.
const UNDERWATER_ORIGIN: [i32; 2] = [3, 2];
/// Bins along a mesh edge for the face lookup; a bin spans 512 world units.
const BINS: i32 = 16;
/// Bin edge length in world units.
const BIN: i32 = MESH / BINS;

/// Holds a triangle of a canonical mesh with its corners in mesh-local units.
pub struct Face {
    /// Corners as native X, Y and Z in mesh-local world units.
    pub corners: [[f64; 3]; 3],
    /// Terrain classification of the triangle.
    pub terrain: TerrainType,
    /// Triangle classification for mesh events and encounters.
    pub special: TriangleSpecial,
    /// Whether wild chocobos can appear on the triangle.
    pub chocobo: bool,
    /// Encounter area 0 to 31 of the triangle.
    pub encounter_area: u8,
}

/// Holds the faces of a canonical mesh and a bin grid for point lookups.
pub struct Mesh {
    /// Faces in source order.
    pub faces: Vec<Face>,
    /// Face indices per 512-unit bin, row-major in Z then X.
    bins: Vec<Vec<u16>>,
}

/// Identifies a face by canonical mesh index and triangle index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceRef {
    /// Row-major canonical mesh index, `z * 36 + x`.
    pub mesh: u16,
    /// Triangle index within the mesh.
    pub triangle: u16,
}

impl FaceRef {
    /// Returns the X and Z mesh coordinates.
    pub fn mesh_xz(&self) -> (i32, i32) {
        let mesh = i32::from(self.mesh);
        (mesh % MESH_COLUMNS, mesh / MESH_COLUMNS)
    }
}

/// Describes the floor below a sampled point.
#[derive(Clone, Copy)]
pub struct Hit {
    /// Selected face.
    pub face: FaceRef,
    /// Plane height at the point in world units.
    pub height: f64,
}

/// Holds the canonical surface meshes of a terrain stage.
pub struct Surface {
    /// Meshes in row-major order, `z * 36 + x`.
    pub meshes: Vec<Mesh>,
}

impl Surface {
    /// Reads `wm0.map` and applies the replacement blocks of the stage,
    /// except in the `base_blocks`, which keep their base geometry.
    pub fn load(data: &DataPath, stage: TerrainStage, base_blocks: &[[u8; 2]]) -> Result<Self> {
        let vfs = data.vfs()?;
        let map = vfs.get_parsed::<WorldTerrainMap>(&VFSPath::from("ff7/data/wm/wm0.map"))?;
        let mut meshes = Vec::with_capacity((MESH_COLUMNS * MESH_ROWS) as usize);
        for mesh_z in 0..MESH_ROWS {
            for mesh_x in 0..MESH_COLUMNS {
                let block_x = mesh_x / BLOCK_EDGE;
                let block_z = mesh_z / BLOCK_EDGE;
                let source = STAGE_REPLACEMENTS
                    .iter()
                    .rev()
                    .find(|replacement| {
                        i32::from(replacement.block_x) == block_x
                            && i32::from(replacement.block_z) == block_z
                            && stage >= replacement.first_stage
                            && !base_blocks.contains(&[replacement.block_x, replacement.block_z])
                    })
                    .map_or(
                        (block_z * BLOCK_COLUMNS + block_x) as usize,
                        |replacement| replacement.source_block,
                    );
                let slot = ((mesh_z % BLOCK_EDGE) * BLOCK_EDGE + mesh_x % BLOCK_EDGE) as usize;
                let mesh = map
                    .blocks
                    .get(source)
                    .and_then(|block| block.meshes.get(slot))
                    .with_context(|| format!("surface block {source} mesh {slot} is missing"))?;
                meshes.push(convert(mesh, mesh_x, mesh_z)?);
            }
        }
        Ok(Self { meshes })
    }

    /// Reads `wm2.map`, the underwater map, and repeats its 3 by 4 blocks over
    /// the canonical meshes as the world map loader does.
    ///
    /// Canonical block (x, z) takes source block
    /// `((z - 2) mod 4) * 3 + (x - 3) mod 3`, so blocks 3 to 5 and 2 to 5
    /// (meshes x 12 to 23, z 8 to 23) hold the source blocks in order.
    pub fn load_underwater(data: &DataPath) -> Result<Self> {
        let vfs = data.vfs()?;
        let map = vfs.get_parsed::<WorldTerrainMap>(&VFSPath::from("ff7/data/wm/wm2.map"))?;
        let mut meshes = Vec::with_capacity((MESH_COLUMNS * MESH_ROWS) as usize);
        for mesh_z in 0..MESH_ROWS {
            for mesh_x in 0..MESH_COLUMNS {
                let block_x =
                    (mesh_x / BLOCK_EDGE - UNDERWATER_ORIGIN[0]).rem_euclid(UNDERWATER_BLOCKS[0]);
                let block_z =
                    (mesh_z / BLOCK_EDGE - UNDERWATER_ORIGIN[1]).rem_euclid(UNDERWATER_BLOCKS[1]);
                let source = (block_z * UNDERWATER_BLOCKS[0] + block_x) as usize;
                let slot = ((mesh_z % BLOCK_EDGE) * BLOCK_EDGE + mesh_x % BLOCK_EDGE) as usize;
                let mesh = map
                    .blocks
                    .get(source)
                    .and_then(|block| block.meshes.get(slot))
                    .with_context(|| format!("underwater block {source} mesh {slot} is missing"))?;
                meshes.push(convert(mesh, mesh_x, mesh_z)?);
            }
        }
        Ok(Self { meshes })
    }

    /// Returns the face of a reference.
    pub fn face(&self, face: FaceRef) -> Option<&Face> {
        self.meshes
            .get(usize::from(face.mesh))
            .and_then(|mesh| mesh.faces.get(usize::from(face.triangle)))
    }

    /// Samples the floor at a world X/Z position closest to a height.
    pub fn sample(&self, x: i32, z: i32, height: f64) -> Option<Hit> {
        let x = x.rem_euclid(MESH_COLUMNS * MESH);
        let z = z.rem_euclid(MESH_ROWS * MESH);
        let index = (z / MESH) * MESH_COLUMNS + x / MESH;
        let mesh = self.meshes.get(index as usize)?;
        let local_x = x % MESH;
        let local_z = z % MESH;
        let bin = mesh
            .bins
            .get(((local_z / BIN) * BINS + local_x / BIN) as usize)?;
        let mut best: Option<(f64, Hit)> = None;
        for triangle in bin {
            let Some(face) = mesh.faces.get(usize::from(*triangle)) else {
                continue;
            };
            let Some(face_height) = face.height(f64::from(local_x), f64::from(local_z)) else {
                continue;
            };
            let score = (face_height - height).abs();
            if best.as_ref().is_some_and(|(prior, _)| *prior <= score) {
                continue;
            }
            best = Some((
                score,
                Hit {
                    face: FaceRef {
                        mesh: index as u16,
                        triangle: *triangle,
                    },
                    height: face_height,
                },
            ));
        }
        best.map(|(_, hit)| hit)
    }
}

impl Face {
    /// Returns the plane height at a mesh-local X/Z point inside the face.
    ///
    /// Edge points count as inside. Back faces and faces without X/Z extent
    /// give no height, as for the world map floor query.
    pub fn height(&self, x: f64, z: f64) -> Option<f64> {
        let [a, b, c] = self.corners;
        let edge = |start: [f64; 3], end: [f64; 3]| {
            (end[0] - start[0]) * (z - start[2]) - (end[2] - start[2]) * (x - start[0])
        };
        if edge(a, b) < 0.0 || edge(b, c) < 0.0 || edge(c, a) < 0.0 {
            return None;
        }
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let normal = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        if normal[1] >= 0.0 {
            return None;
        }
        Some(a[1] - (normal[0] * (x - a[0]) + normal[2] * (z - a[2])) / normal[1])
    }

    /// Returns the X/Z bounding box of the face as minimum and maximum corners.
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        let xs = self.corners.map(|corner| corner[0]);
        let zs = self.corners.map(|corner| corner[2]);
        (
            [xs[0].min(xs[1]).min(xs[2]), zs[0].min(zs[1]).min(zs[2])],
            [xs[0].max(xs[1]).max(xs[2]), zs[0].max(zs[1]).max(zs[2])],
        )
    }
}

/// Resolves the corners and attributes of a mesh and fills its bin grid.
fn convert(mesh: &TerrainMesh, mesh_x: i32, mesh_z: i32) -> Result<Mesh> {
    let mut faces = Vec::with_capacity(mesh.triangles.len());
    for (index, triangle) in mesh.triangles.iter().enumerate() {
        let mut corners = [[0.0; 3]; 3];
        for (corner, vertex) in corners.iter_mut().zip(triangle.vertices) {
            let position = mesh.positions.get(usize::from(vertex)).with_context(|| {
                format!("mesh ({mesh_x}, {mesh_z}) triangle {index} vertex {vertex}")
            })?;
            *corner = [
                f64::from(position.x),
                f64::from(position.y),
                f64::from(position.z),
            ];
        }
        faces.push(Face {
            corners,
            terrain: triangle.attributes.terrain,
            special: triangle.attributes.special,
            chocobo: triangle.attributes.chocobo,
            encounter_area: triangle.attributes.encounter_area,
        });
    }
    let mut bins = vec![Vec::new(); (BINS * BINS) as usize];
    for (index, face) in faces.iter().enumerate() {
        let (low, high) = face.bounds();
        let bin_range = |low: f64, high: f64| {
            let first = ((low / f64::from(BIN)).floor() as i32).clamp(0, BINS - 1);
            let last = ((high / f64::from(BIN)).floor() as i32).clamp(0, BINS - 1);
            first..=last
        };
        let triangle = u16::try_from(index)?;
        for bin_z in bin_range(low[1], high[1]) {
            for bin_x in bin_range(low[0], high[0]) {
                if let Some(bin) = bins.get_mut((bin_z * BINS + bin_x) as usize) {
                    bin.push(triangle);
                }
            }
        }
    }
    Ok(Mesh { faces, bins })
}
