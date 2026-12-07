//! Lists the terrain triangles of a world map mesh.
//!
//! Each output line is tab-separated:
//!
//! `triangle  terrain  special  world_x  height  world_z`
//!
//! The coordinates are the triangle center in world units: the mesh index
//! times `0x2000` plus the position inside the mesh. The randomizer uses them
//! to place vehicles on a terrain that they can stand on, such as water for
//! the Tiny Bronco. The special marks entrance triangles, whose mesh events
//! lead to fields. The command reads the surface map `wm0.map` in its
//! original terrain stage.

use crate::data::DataPath;

use anyhow::{Context, Result};
use clap::Args;
use lifestream_formats::world::terrain::mesh::TerrainPosition;
use lifestream_formats::WorldTerrainMap;
use lifestream_vfs::VFSPath;

/// Mesh edge length in world units.
const MESH: i32 = 0x2000;

/// Number of surface blocks along the world X axis: 36 meshes in blocks of 4.
const BLOCK_COLUMNS: usize = 9;

/// Terrain command line arguments.
#[derive(Args)]
pub struct Options {
    /// Mesh column, 0 to 35.
    mesh_x: usize,
    /// Mesh row, 0 to 27.
    mesh_z: usize,
}

/// Prints the triangles of the mesh.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let map = vfs.get_parsed::<WorldTerrainMap>(&VFSPath::from("ff7/data/wm/wm0.map"))?;
    let block = (args.mesh_z / 4) * BLOCK_COLUMNS + args.mesh_x / 4;
    let slot = (args.mesh_z % 4) * 4 + args.mesh_x % 4;
    let mesh = map
        .blocks
        .get(block)
        .and_then(|block| block.meshes.get(slot))
        .context("mesh outside the surface map")?;
    let origin_x = i32::try_from(args.mesh_x)? * MESH;
    let origin_z = i32::try_from(args.mesh_z)? * MESH;
    println!("triangle\tterrain\tspecial\tworld_x\theight\tworld_z");
    for (index, triangle) in mesh.triangles.iter().enumerate() {
        let corners: Vec<_> = triangle
            .vertices
            .iter()
            .filter_map(|vertex| mesh.positions.get(usize::from(*vertex)))
            .collect();
        if corners.len() != 3 {
            continue;
        }
        let mean = |value: fn(&&TerrainPosition) -> i16| {
            corners
                .iter()
                .map(|corner| i32::from(value(corner)))
                .sum::<i32>()
                / 3
        };
        println!(
            "{index}\t{:?}\t{:?}\t{}\t{}\t{}",
            triangle.attributes.terrain,
            triangle.attributes.special,
            origin_x + mean(|corner| corner.x),
            mean(|corner| corner.y),
            origin_z + mean(|corner| corner.z),
        );
    }
    Ok(())
}
