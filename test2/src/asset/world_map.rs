//! Decompiles and compiles the world map resources: the terrain of the MAP and BOT files, and the `wm.ta`, `field.tbl`, `atn.tbl`, and `enc_w.bin` tables.
//!
//! | Source | Native file |
//! | --- | --- |
//! | `world/<program>/terrain/block_<nn>/mesh_<mm>.terrain` ([`terrain`]) | Mesh `mm` of block `nn` of `WM<n>.MAP` |
//! | `world/<program>/terrain/terrain.toml` | The BOT packets of `WM<n>.BOT` |
//! | `world/texture_animation/` ([`animation`]) | `wm.ta` |
//! | `world/destinations.toml` ([`tables`]) | `field.tbl` |
//! | `world/encounters.toml` ([`tables`]) | `enc_w.bin` |
//! | None | `atn.tbl`, which the compiler generates |
//!
//! `<program>` is `surface` (`WM0`), `underwater` (`WM2`), or `glacier`
//! (`WM3`). The block number is the MAP block index; overworld blocks 63 to
//! 68 replace base blocks at later terrain stages. Mesh `mm` covers mesh
//! column `mm % 4` and row `mm / 4` of its block. A BOT packet lists four
//! block numbers: top left, top right, bottom left, bottom right.
//!
//! `terrain.toml` has `schema_version = 1` and `packets`, a list of
//! four-block lists. Offsets, compressed sizes, alignment, and padding derive
//! from the meshes; the compressed stream is the stock stream. When the
//! catalog has `fields/maplist.toml`, the destinations must name its fields.

pub mod animation;
pub mod tables;
pub mod terrain;

use crate::asset::names::Names;
use crate::asset::reader::{load, parse, Reader};
use crate::diagnostic::{Code, Diagnostic};
use crate::lang::world::PROGRAMS;
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::source::SourceFile;

use anyhow::{ensure, Context, Result};
use lifestream_formats::world::terrain::mesh::TerrainMesh;
use lifestream_formats::world::terrain::{TerrainBlock, BLOCK_BYTES};
use lifestream_formats::world::terrain_textures::{
    self, TerrainTextureEntry, TerrainTextureSource,
};
use lifestream_formats::world::{
    WorldAngleTable, WorldEncounters, WorldFieldDestinations, WorldTerrainMap,
    WorldTextureAnimationFile,
};
use lifestream_formats::{MapList, Parsable};
use lifestream_vfs::{VFSPath, VFS};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::{env, process};
use toml_edit::DocumentMut;

/// Archive of the world tables.
const ARCHIVE: &str = "wm/world_us.lgp";
/// Byte length that the executable reads from `wm.ta`.
const ANIMATION_BYTES: u64 = 0xe000;
/// Bytes of a decoded mesh slot.
const MESH_SLOT: u64 = 0x1200;
/// Vertices that the renderer stages for a mesh.
const MAX_VERTICES: usize = 122;
/// Meshes of a terrain block.
const BLOCK_MESHES: usize = 16;
/// Block replacements of the overworld: replacement block, base block, and terrain stage.
const REPLACEMENTS: [(usize, usize, u8); 6] = [
    (63, 0x32, 1),
    (64, 0x29, 2),
    (65, 0x2a, 2),
    (66, 0x3c, 3),
    (67, 0x2f, 4),
    (68, 0x30, 4),
];

/// Returns the terrain texture registry of a world program.
fn registry(number: u8) -> Vec<&'static TerrainTextureEntry> {
    let parts = match number {
        0 => terrain_textures::SURFACE,
        2 => terrain_textures::UNDERWATER,
        _ => terrain_textures::GLACIER,
    };
    parts.iter().flat_map(|part| part.iter()).collect()
}

/// Returns the comment name of a terrain texture entry.
fn texture_name(entry: &TerrainTextureEntry) -> String {
    match &entry.0 {
        TerrainTextureSource::Static(name) => name.to_string(),
        TerrainTextureSource::Animated { frames, .. } => format!(
            "{} to {}",
            frames.first().unwrap_or(&""),
            frames.last().unwrap_or(&"")
        ),
    }
}

/// Writes a file below `root`, creating its folder.
fn write(root: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    let target = root.join(path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))
}

/// Returns the block number of each BOT block of a program.
///
/// A BOT block equals a MAP block byte for byte. Several identical ocean
/// blocks exist, so a base overworld packet prefers the block at its grid
/// position: packet `z * 9 + x` holds blocks `(x, z)` to `(x + 1, z + 1)`,
/// wrapped over 9 by 7 blocks.
fn packet_blocks(number: u8, map: &[u8], bot: &[u8]) -> Result<Vec<[usize; 4]>> {
    let blocks: Vec<&[u8]> = map.chunks(BLOCK_BYTES).collect();
    let mut packets = Vec::new();
    for (packet, bytes) in bot.chunks(4 * BLOCK_BYTES).enumerate() {
        let mut entry = [0usize; 4];
        for (quadrant, (slot, block)) in entry.iter_mut().zip(bytes.chunks(BLOCK_BYTES)).enumerate()
        {
            let candidates: Vec<usize> = blocks
                .iter()
                .enumerate()
                .filter(|(_, candidate)| **candidate == block)
                .map(|(index, _)| index)
                .collect();
            let (x, z) = (packet % 9, packet / 9);
            let grid = ((z + quadrant / 2) % 7) * 9 + (x + quadrant % 2) % 9;
            *slot = match number == 0 && packet < 63 && candidates.contains(&grid) {
                true => grid,
                false => *candidates.first().with_context(|| {
                    format!("BOT packet {packet} block {quadrant} matches no MAP block")
                })?,
            };
        }
        packets.push(entry);
    }
    Ok(packets)
}

/// Returns the text of `terrain.toml`.
fn render_terrain_settings(number: u8, packets: &[[usize; 4]]) -> String {
    let mut out = String::from("schema_version = 1\n\n");
    if number == 0 {
        out.push_str("# Replacement blocks of later terrain stages:\n");
        for (replacement, base, stage) in REPLACEMENTS {
            let _ = writeln!(
                out,
                "# block {replacement} replaces block {base} from stage {stage}"
            );
        }
        out.push('\n');
    }
    out.push_str("packets = [\n");
    for (index, [a, b, c, d]) in packets.iter().enumerate() {
        let _ = writeln!(out, "    [{a}, {b}, {c}, {d}], # packet {index}");
    }
    out.push_str("]\n");
    out
}

/// Decompiles the world map resources into `catalog/`.
pub fn decompile_all(vfs: &VFS, catalog: &Path) -> Result<()> {
    let world = Path::new("world");
    for (number, folder) in PROGRAMS {
        let map_bytes = vfs.get(VFSPath::from(
            format!("ff7/data/wm/wm{number}.map").as_str(),
        ))?;
        let bot_bytes = vfs.get(VFSPath::from(
            format!("ff7/data/wm/wm{number}.bot").as_str(),
        ))?;
        let map = WorldTerrainMap::from_bytes(&map_bytes)
            .with_context(|| format!("reading WM{number}.MAP"))?;
        let entries = registry(number);
        let name = |id: u16| {
            entries
                .get(usize::from(id))
                .map(|entry| texture_name(entry))
        };
        let terrain = world.join(folder).join("terrain");
        for (block_index, block) in map.blocks.iter().enumerate() {
            ensure!(
                block.offset_flags.iter().all(|flags| *flags == 0),
                "WM{number}.MAP block {block_index} has offset flags that are not 0"
            );
            for (mesh_index, mesh) in block.meshes.iter().enumerate() {
                let text = terrain::render(mesh, &name).with_context(|| {
                    format!("WM{number}.MAP block {block_index} mesh {mesh_index}")
                })?;
                write(
                    catalog,
                    &terrain
                        .join(format!("block_{block_index:02}"))
                        .join(format!("mesh_{mesh_index:02}.terrain")),
                    text.as_bytes(),
                )?;
            }
        }
        let packets = packet_blocks(number, &map_bytes, &bot_bytes)?;
        write(
            catalog,
            &terrain.join("terrain.toml"),
            render_terrain_settings(number, &packets).as_bytes(),
        )?;
    }
    let animation =
        WorldTextureAnimationFile::from_bytes(&vfs.get(VFSPath::from("ff7/data/wm/wm.ta"))?)
            .context("reading wm.ta")?;
    let (settings, images) = animation::render(&animation)?;
    let folder = world.join("texture_animation");
    write(catalog, &folder.join("animation.toml"), settings.as_bytes())?;
    for (stem, png) in images {
        write(catalog, &folder.join(format!("{stem}.png")), &png)?;
    }
    let maplist = vfs.get_parsed::<MapList>(&VFSPath::from("ff7/data/field/maplist"))?;
    let destinations =
        vfs.get_parsed::<WorldFieldDestinations>(&VFSPath::from("ff7/data/wm/field.tbl"))?;
    let field_name = |index: u16| maplist.fields.get(usize::from(index)).cloned();
    write(
        catalog,
        &world.join("destinations.toml"),
        tables::render_destinations(&destinations, &field_name)?.as_bytes(),
    )?;
    let names = Names::load(vfs)?;
    let encounters = vfs.get_parsed::<WorldEncounters>(&VFSPath::from("ff7/data/wm/enc_w.bin"))?;
    write(
        catalog,
        &world.join("encounters.toml"),
        tables::render_encounters(&encounters, &names)?.as_bytes(),
    )?;
    Ok(())
}

/// Returns a checked file with an error at the start of `path`.
fn problem(path: &Path, code: Code, message: String) -> CheckedFile {
    let text = fs::read_to_string(path).unwrap_or_default();
    CheckedFile {
        source: SourceFile::new(path.to_path_buf(), text),
        diagnostics: vec![Diagnostic::error(code, 0..0, message)],
    }
}

/// Returns the BOT packets of `terrain.toml`.
fn read_terrain_settings(source: &SourceFile) -> Result<Vec<[usize; 4]>, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "packets"]);
    let packets: Option<Vec<[usize; 4]>> = root
        .get("packets")
        .and_then(|item| item.as_array())
        .and_then(|array| {
            array
                .iter()
                .map(|packet| {
                    let values: Option<Vec<usize>> = packet
                        .as_array()?
                        .iter()
                        .map(|value| {
                            value
                                .as_integer()
                                .and_then(|value| usize::try_from(value).ok())
                        })
                        .collect();
                    <[usize; 4]>::try_from(values?).ok()
                })
                .collect()
        });
    let packets = packets.unwrap_or_else(|| {
        reader.error(
            root.get("packets"),
            root,
            "`packets` needs lists of four block numbers",
        );
        Vec::new()
    });
    match reader.finish(source) {
        None => Ok(packets),
        Some(file) => Err(file),
    }
}

/// Compiles the terrain of a program folder into the MAP and BOT bytes, or returns the files with problems.
fn compile_terrain(
    number: u8,
    terrain: &Path,
    output: &mut Output,
) -> Result<Result<(Vec<u8>, Vec<u8>), Vec<CheckedFile>>> {
    let mut checked = Vec::new();
    let settings =
        match load(terrain, "terrain.toml").and_then(|source| read_terrain_settings(&source)) {
            Ok(packets) => packets,
            Err(file) => return Ok(Err(vec![file])),
        };
    let mut folders: Vec<PathBuf> = fs::read_dir(terrain)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    let textures = registry(number).len();
    let mut map = Vec::new();
    for (index, folder) in folders.iter().enumerate() {
        let expected = format!("block_{index:02}");
        if folder
            .file_name()
            .is_none_or(|name| name != expected.as_str())
        {
            checked.push(problem(
                folder,
                Code::Name,
                format!("the block folders need the names block_00 to block_nn in order; expected {expected}"),
            ));
            continue;
        }
        let mut meshes: Vec<TerrainMesh> = Vec::with_capacity(BLOCK_MESHES);
        for mesh_index in 0..BLOCK_MESHES {
            let name = format!("mesh_{mesh_index:02}.terrain");
            let mesh = match load(folder, &name).and_then(|source| {
                let mesh = terrain::read(&source)?;
                let mut diagnostics = Vec::new();
                let bytes = 4 + 12 * mesh.triangles.len() as u64 + 16 * mesh.positions.len() as u64;
                if mesh.triangles.is_empty() || mesh.positions.len() > MAX_VERTICES || bytes > MESH_SLOT {
                    diagnostics.push(Diagnostic::error(
                        Code::Capacity,
                        0..0,
                        format!(
                            "a mesh needs 1 or more triangles, at most {MAX_VERTICES} vertices, and at most {MESH_SLOT:#x} decoded bytes; this mesh has {} triangles, {} vertices, and {bytes:#x} bytes",
                            mesh.triangles.len(),
                            mesh.positions.len()
                        ),
                    ));
                }
                if let Some(face) = mesh.triangles.iter().position(|face| usize::from(face.texture) >= textures) {
                    diagnostics.push(Diagnostic::error(
                        Code::Name,
                        0..0,
                        format!("triangle {face} uses a texture ID that the registry of this map does not define; the IDs are 0 to {}", textures.saturating_sub(1)),
                    ));
                }
                output.capacity("decoded terrain mesh bytes", bytes, MESH_SLOT, &format!("WM{number}.MAP {expected} {name}"));
                match diagnostics.is_empty() {
                    true => Ok(mesh),
                    false => Err(CheckedFile { source, diagnostics }),
                }
            }) {
                Ok(mesh) => mesh,
                Err(file) => {
                    checked.push(file);
                    continue;
                }
            };
            meshes.push(mesh);
        }
        let Ok(meshes) = <[TerrainMesh; BLOCK_MESHES]>::try_from(meshes) else {
            continue;
        };
        let block = TerrainBlock {
            meshes,
            offset_flags: [0; BLOCK_MESHES],
        };
        let mut bytes = block.encode_unpadded()?;
        output.capacity(
            "terrain block bytes",
            bytes.len() as u64,
            BLOCK_BYTES as u64,
            &format!("WM{number}.MAP {expected}"),
        );
        if bytes.len() > BLOCK_BYTES {
            checked.push(problem(
                folder,
                Code::Capacity,
                format!(
                    "the compressed meshes need {:#x} bytes; a block holds {BLOCK_BYTES:#x}",
                    bytes.len()
                ),
            ));
            continue;
        }
        bytes.resize(BLOCK_BYTES, 0);
        map.extend(bytes);
    }
    let blocks = folders.len();
    let mut bot = Vec::with_capacity(settings.len() * 4 * BLOCK_BYTES);
    for (packet, entry) in settings.iter().enumerate() {
        for block in entry {
            if *block >= blocks {
                checked.push(problem(
                    &terrain.join("terrain.toml"),
                    Code::Name,
                    format!(
                        "packet {packet} names block {block}; the blocks are 0 to {}",
                        blocks.saturating_sub(1)
                    ),
                ));
            } else if let Some(bytes) = map.get(block * BLOCK_BYTES..(block + 1) * BLOCK_BYTES) {
                // A block that failed leaves the MAP short; the errors above then stop the output.
                bot.extend_from_slice(bytes);
            }
        }
    }
    Ok(match checked.is_empty() {
        true => Ok((map, bot)),
        false => Err(checked),
    })
}

/// Compiles the world map resources of `catalog/` into the MAP and BOT files and the table members of `wm/world_us.lgp`.
///
/// A source that is missing leaves its native file out. Returns the
/// diagnostics of every file that has any.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let mut checked = Vec::new();
    let world = catalog.join("world");
    let archive = Path::new(ARCHIVE);
    for (number, folder) in PROGRAMS {
        let terrain = world.join(folder).join("terrain");
        if !terrain.is_dir() {
            continue;
        }
        match compile_terrain(number, &terrain, output)? {
            Ok((map, bot)) => {
                output.write(format!("wm/WM{number}.MAP"), map)?;
                output.write(format!("wm/WM{number}.BOT"), bot)?;
            }
            Err(mut files) => checked.append(&mut files),
        }
    }
    let animation = world.join("texture_animation");
    if animation.is_dir() {
        match load(&animation, "animation.toml")
            .and_then(|source| animation::read(&source, &animation))
        {
            Ok(file) => {
                let bytes = file.to_bytes()?;
                output.capacity("wm.ta bytes", bytes.len() as u64, ANIMATION_BYTES, "wm.ta");
                if bytes.len() as u64 > ANIMATION_BYTES {
                    checked.push(problem(
                        &animation.join("animation.toml"),
                        Code::Capacity,
                        format!(
                            "wm.ta needs {:#x} bytes; the game reads {ANIMATION_BYTES:#x}",
                            bytes.len()
                        ),
                    ));
                } else {
                    output.write(archive.join("wm.ta"), bytes)?;
                }
            }
            Err(file) => checked.push(file),
        }
    }
    if world.join("destinations.toml").is_file() {
        // The field check needs the field list of the catalog; without it the IDs stay unchecked.
        let fields = fs::read_to_string(catalog.join("fields").join("maplist.toml"))
            .ok()
            .and_then(|text| text.parse::<DocumentMut>().ok())
            .and_then(|document| {
                document
                    .get("field")
                    .and_then(|item| item.as_array_of_tables())
                    .map(|array| array.len())
            });
        match load(&world, "destinations.toml")
            .and_then(|source| tables::read_destinations(&source, fields))
        {
            Ok(table) => output.write(archive.join("field.tbl"), table.to_bytes()?)?,
            Err(file) => checked.push(file),
        }
    }
    if world.join("encounters.toml").is_file() {
        match load(&world, "encounters.toml").and_then(|source| tables::read_encounters(&source)) {
            Ok(table) => output.write(archive.join("enc_w.bin"), table.to_bytes()?)?,
            Err(file) => checked.push(file),
        }
        output.write(
            archive.join("atn.tbl"),
            WorldAngleTable::generate().to_bytes()?,
        )?;
    }
    Ok(checked)
}

/// Decompiles the world map resources into a scratch catalog, compiles it,
/// and compares every native file with the stock file.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let scratch = env::temp_dir().join(format!("test2-world-map-{}", process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let catalog = scratch.join("catalog");
    let compiled = scratch.join("output");
    decompile_all(vfs, &catalog)?;
    let mut output = Output::new(Some(&compiled));
    let checked = compile_all(&catalog, &mut output)?;
    let mut report = Report::default();
    if let Some(file) = checked.first() {
        let message = file
            .diagnostics
            .first()
            .map_or(String::new(), |diagnostic| diagnostic.message.clone());
        report.units.push((
            file.source.path.display().to_string(),
            Outcome::Failed(format!("the source does not compile: {message}")),
        ));
    }
    let members = output.archives.get(Path::new(ARCHIVE));
    let mut units: Vec<(String, Option<Vec<u8>>)> = Vec::new();
    for (number, _) in PROGRAMS {
        for extension in ["MAP", "BOT"] {
            let name = format!("WM{number}.{extension}");
            units.push((name.clone(), fs::read(compiled.join("wm").join(&name)).ok()));
        }
    }
    for name in ["wm.ta", "field.tbl", "atn.tbl", "enc_w.bin"] {
        units.push((
            name.to_string(),
            members.and_then(|members| members.get(name)).cloned(),
        ));
    }
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    for (name, rebuilt) in units {
        let stock = vfs.get(VFSPath::from(
            format!("ff7/data/wm/{}", name.to_lowercase()).as_str(),
        ))?;
        let outcome = match rebuilt {
            None => Outcome::Failed("the catalog does not produce this file".to_string()),
            Some(rebuilt) => match first_difference(&stock, &rebuilt) {
                None => Outcome::Identical,
                Some(offset) => {
                    Outcome::Failed(format!("the rebuilt file differs from byte {offset:#x}"))
                }
            },
        };
        report.units.push((name, outcome));
    }
    Ok(report)
}
