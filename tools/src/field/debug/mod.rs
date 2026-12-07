//! Field inspection utility for FF7 field data.
//!
//! The utility reads a field through the project VFS and prints focused
//! debug output for renderer and parser work. It does not mutate game data.

/// Exports field layers and tiles as PNG files in the working directory.
#[path = "background.rs"]
mod background;
/// Resolves tile textures and layer export dimensions.
#[path = "background_atlas.rs"]
mod background_atlas;
/// Composites field tiles into centered RGBA export canvases.
#[path = "background_blit.rs"]
mod background_blit;
/// Stores RGBA output pixels for field background exports.
#[path = "background_canvas.rs"]
mod background_canvas;
/// Prints field lists, metadata, and walkmesh records.
#[path = "info.rs"]
mod info;
/// Loads field-model sources and reports lighting inputs.
#[path = "lighting.rs"]
mod lighting;
/// Calculates field-model lighting in mesh-local coordinates.
#[path = "lighting_math.rs"]
mod lighting_math;
/// Reports mesh colors, normals, and calculated lighting ranges.
#[path = "lighting_mesh.rs"]
mod lighting_mesh;
/// Accumulates color-channel and normal-length statistics.
#[path = "lighting_stats.rs"]
mod lighting_stats;
/// Prints field names and walkmesh topology.
#[path = "navigation.rs"]
mod navigation;

use crate::data::DataPath;

use background::{export_layers, export_tiles};
use info::print_field_info;
use lighting::print_model_lighting_info;
use navigation::{print_fields, print_walkmesh_info};

use anyhow::Result;
use clap::Args;
use lifestream_formats::FLD;
use lifestream_vfs::VFSPath;
use log::error;

/// Selects a field and the requested inspection output.
#[derive(Args)]
pub struct Options {
    /// List all available fields
    #[arg(required = false, long = "list", action = clap::ArgAction::SetTrue)]
    list: bool,
    #[arg(required_unless_present = "list")]
    /// The field to operate on
    field: Option<String>,
    /// Display field information
    #[arg(long, action = clap::ArgAction::SetTrue, group = "mode")]
    info: bool,
    /// Export background layers as PNG
    #[arg(long, long = "export-layers", action = clap::ArgAction::SetTrue, group = "mode")]
    export_layers: bool,
    /// Print model light and color statistics
    #[arg(long, action = clap::ArgAction::SetTrue, group = "mode")]
    model_lighting: bool,
    /// Print walkmesh sectors and edge connections
    #[arg(long, action = clap::ArgAction::SetTrue, group = "mode")]
    walkmesh: bool,
    /// Print both random encounter tables
    #[arg(long, action = clap::ArgAction::SetTrue, group = "mode")]
    encounters: bool,
    /// Export background tiles as PNG
    #[arg(long, long = "export-tiles", action = clap::ArgAction::SetTrue)]
    export_tiles: bool,
}

/// Runs the field inspection command.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;

    if args.list {
        return print_fields(vfs);
    }

    let Some(field) = args.field else {
        error!("Field name is required unless --list is used");
        return Ok(());
    };

    let field_name = VFSPath::from(format!("ff7/data/field/{0}", field));
    if !vfs.file_exists(&field_name) {
        error!("Field does not exist");
        return Ok(());
    }

    let field = vfs.get_parsed::<FLD>(&field_name)?;

    if args.info {
        print_field_info(&field);
        return Ok(());
    }

    if args.model_lighting {
        print_model_lighting_info(&vfs, &field);
        return Ok(());
    }

    if args.walkmesh {
        print_walkmesh_info(&field);
        return Ok(());
    }

    if args.encounters {
        for (index, table) in field.encounters.iter().enumerate() {
            println!("table {index}: {table:?}");
        }
        return Ok(());
    }

    if args.export_layers {
        export_layers(&field)?;
    }

    if args.export_tiles {
        export_tiles(&field)?;
    }

    Ok(())
}
