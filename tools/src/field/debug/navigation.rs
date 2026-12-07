//! Prints field names and walkmesh topology.

use anyhow::Result;
use lifestream_formats::{MapList, FLD};
use lifestream_vfs::{VFSPath, VFS};

/// Prints walkmesh sector vertices and edge connections.
pub(super) fn print_walkmesh_info(field: &FLD) {
    println!("Field name: {}", field.name);
    println!("Number of walkmesh sectors: {}", field.walkmesh.len());

    for (sector_index, sector) in field.walkmesh.iter().enumerate() {
        println!("Sector {}", sector_index);
        for (vertex_index, vertex) in sector.area.vertices.iter().enumerate() {
            println!(
                "\tVertex {}: {}, {}, {}",
                vertex_index, vertex.x, vertex.y, vertex.z
            );
        }
        println!("\tConnections: {:?}", sector.connections);
    }
}

/// Prints the available maplist field names.
pub(super) fn print_fields(vfs: VFS) -> Result<()> {
    let fields = vfs.get_parsed::<MapList>("ff7/data/field/maplist")?.fields;
    for (i, field) in fields.iter().enumerate() {
        let field_name = VFSPath::from(format!("ff7/data/field/{0}", field));
        if !vfs.file_exists(&field_name) {
            println!("{} *{}", i, field_name);
            continue;
        }
        println!("{} {}", i, field_name);
    }
    Ok(())
}
