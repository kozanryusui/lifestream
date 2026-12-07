//! Report overlapping layer 1 field tiles side by side.
//!
//! The tool loads one field, finds layer 1 tiles that share the same screen
//! position, and prints every raw tile field in a comparison table.

use crate::data::DataPath;

use anyhow::{anyhow, Result};
use clap::Args;
use lifestream_formats::fld::Tile;
use lifestream_formats::FLD;
use lifestream_vfs::VFSPath;
use std::collections::BTreeMap;

/// Options of the overlap report.
#[derive(Args)]
pub struct Options {
    /// Field name without the `ff7/data/field/` prefix.
    #[arg(short = 'f', long = "field")]
    field_name: String,
}

/// Prints the overlap report for the selected field.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let field_path = VFSPath::from(format!("ff7/data/field/{}", args.field_name));
    if !vfs.file_exists(&field_path) {
        return Err(anyhow!("field does not exist: {}", field_path.as_str()));
    }

    let field = vfs.get_parsed::<FLD>(&field_path)?;
    let Some(layer) = field.layers.get(1).and_then(Option::as_ref) else {
        return Err(anyhow!("field {} has no layer 1", field.name));
    };

    let mut overlaps = BTreeMap::<(i16, i16), Vec<(usize, &Tile)>>::new();
    for (tile_index, tile) in layer.tiles.iter().enumerate() {
        overlaps
            .entry((tile.position_x, tile.position_y))
            .or_default()
            .push((tile_index, tile));
    }

    let overlap_count = overlaps.values().filter(|tiles| tiles.len() > 1).count();
    println!(
        "Field {} layer 1 overlapping coordinates: {}",
        field.name, overlap_count
    );

    for ((position_x, position_y), tiles) in
        overlaps.into_iter().filter(|(_, tiles)| tiles.len() > 1)
    {
        println!();
        println!(
            "Position x={} y={} tile_count={}",
            position_x,
            position_y,
            tiles.len()
        );
        print_tile_group(&tiles);
    }

    Ok(())
}

/// Print one overlap group as a side-by-side table.
fn print_tile_group(tiles: &[(usize, &Tile)]) {
    let mut rows = vec![
        build_row("tile_index", tiles, |tile_index, _| tile_index.to_string()),
        build_row("position_x", tiles, |_, tile| tile.position_x.to_string()),
        build_row("position_y", tiles, |_, tile| tile.position_y.to_string()),
        build_row("legacy_source_x", tiles, |_, tile| {
            tile.legacy_source_x.to_string()
        }),
        build_row("legacy_source_y", tiles, |_, tile| {
            tile.legacy_source_y.to_string()
        }),
        build_row("source_x", tiles, |_, tile| tile.source_x.to_string()),
        build_row("source_y", tiles, |_, tile| tile.source_y.to_string()),
        build_row("source_x2", tiles, |_, tile| tile.source_x2.to_string()),
        build_row("source_y2", tiles, |_, tile| tile.source_y2.to_string()),
        build_row("unused_width", tiles, |_, tile| {
            tile.unused_width.to_string()
        }),
        build_row("unused_height", tiles, |_, tile| {
            tile.unused_height.to_string()
        }),
        build_row("active_palette_index", tiles, |_, tile| {
            tile.active_palette_index.to_string()
        }),
        build_row("z_order", tiles, |_, tile| tile.z_order.to_string()),
        build_row("visibility_register_index", tiles, |_, tile| {
            tile.visibility_register_index.to_string()
        }),
        build_row("visibility_bitmask", tiles, |_, tile| {
            tile.visibility_bitmask.to_string()
        }),
        build_row("alternate_texture_page", tiles, |_, tile| {
            tile.alternate_texture_page.to_string()
        }),
        build_row("texture_page_metadata", tiles, |_, tile| {
            tile.texture_page_metadata.to_string()
        }),
        build_row("blend_mode", tiles, |_, tile| {
            format!("{:?}", tile.blend_mode)
        }),
        build_row("texture_index", tiles, |_, tile| {
            tile.texture_index.to_string()
        }),
        build_row("texture_index2", tiles, |_, tile| {
            tile.texture_index2.to_string()
        }),
        build_row("pixel_format", tiles, |_, tile| {
            format!("{:?}", tile.pixel_format)
        }),
        build_row("runtime_z_depth_1", tiles, |_, tile| {
            tile.runtime_z_depth_1.to_string()
        }),
    ];

    rows.push(build_row("source_u", tiles, |_, tile| {
        tile.source_u.to_string()
    }));
    rows.push(build_row("source_v", tiles, |_, tile| {
        tile.source_v.to_string()
    }));

    print_rows(rows);
}

/// Build one table row for all overlapping tiles.
fn build_row<F>(label: &str, tiles: &[(usize, &Tile)], formatter: F) -> Vec<String>
where
    F: Fn(usize, &Tile) -> String,
{
    let mut row = vec![label.to_string()];
    for (tile_index, tile) in tiles {
        row.push(formatter(*tile_index, tile));
    }
    row
}

/// Print already formatted rows with aligned columns.
fn print_rows(rows: Vec<Vec<String>>) {
    let column_count = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut widths = vec![0usize; column_count];

    for row in &rows {
        for (column_index, cell) in row.iter().enumerate() {
            widths[column_index] = widths[column_index].max(cell.len());
        }
    }

    for row in rows {
        for (column_index, cell) in row.iter().enumerate() {
            if column_index > 0 {
                print!(" | ");
            }
            print!("{cell:width$}", width = widths[column_index]);
        }
        println!();
    }
}
