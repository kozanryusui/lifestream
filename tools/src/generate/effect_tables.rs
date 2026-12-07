//! Writes typed Rust tables for battle effect data that no archive member supplies.
//!
//! Some effect meshes, sprite tables and vertex lists exist only in the game
//! executable. Effect definitions declare them as Rust constants instead of
//! embedding the original bytes. The tool reads a binary input in its source
//! layout, decodes it with the format parsers and prints a Rust item for an
//! effect data module:
//!
//! | Kind | Input layout | Output |
//! | --- | --- | --- |
//! | `mesh` | Layout-zero LMD geometry | `MeshTable` static with `tri!`/`quad!` faces plus a `points!` position array |
//! | `sprites` | Sprite table with `#` header | Array of `sprite!` quad group slices |
//! | `vectors` | Fixed-stride records of little-endian `i16` words | `points!` arrays for three words, nested arrays otherwise |
//! | `camera` | Camera script block with script start offsets | Array of `CameraInstruction` script slices |
//!
//! Meshes keep positions, vertex indices, UVs, textured brightness and vertex
//! colors; palette, polygon mode and group flag fields have no effect on effect
//! meshes and are dropped. Textured intensity doubles into brightness, so
//! intensity `0x80` becomes white. Sprites keep the page, rectangle, texture
//! origin and the flip bits `0x01` and `0x02`; `sprites --texture-extents`
//! also keeps the high extent bytes that custom renderers read as the texture
//! rectangle size. Camera scripts drop the opcode
//! bytes; each instruction identifies its operation.
//!
//! The input is a file, or a region of the executable addressed by virtual
//! address and byte length. The macros live in the battle crate's effect table
//! module; data modules import the ones they use.

use super::image::ExecutableImage;

use anyhow::{bail, ensure, Context, Result};
use clap::{Args, Subcommand};
use lifestream_formats::{
    battle::{CameraLane, CameraScript, LmdMesh, SpriteFlip, SpriteTable},
    Parsable,
};
use std::{fmt::Write, io::Cursor, path::PathBuf};

/// Selects the input bytes, the item name and the table kind.
#[derive(Args)]
pub struct Options {
    /// Rust item name in upper snake case, such as `RECEIVER`.
    #[arg(long)]
    name: String,
    /// Summary sentence written as the item's doc comment.
    #[arg(long)]
    doc: String,
    /// Binary input file in the source layout.
    #[arg(long, conflicts_with = "exe")]
    file: Option<PathBuf>,
    /// Game executable that holds the input region.
    #[arg(long, requires_all = ["address", "length"])]
    exe: Option<PathBuf>,
    /// Hexadecimal virtual address of the region's first byte.
    #[arg(long, value_parser = |value: &str| u32::from_str_radix(value.trim_start_matches("0x"), 16))]
    address: Option<u32>,
    /// Region length in bytes.
    #[arg(long)]
    length: Option<usize>,
    /// Table kind of the input.
    #[command(subcommand)]
    kind: Kind,
}

/// Selects how the input bytes are decoded.
#[derive(Subcommand)]
enum Kind {
    /// Decodes layout-zero LMD geometry.
    Mesh,
    /// Decodes a sprite table.
    Sprites {
        /// Writes the high extent bytes as texture rectangle sizes, for consumers that read them.
        #[arg(long)]
        texture_extents: bool,
    },
    /// Decodes fixed-stride records of `i16` words.
    Vectors {
        /// Record size in bytes; must hold at least `words` words.
        #[arg(long)]
        stride: usize,
        /// Words read from the start of each record.
        #[arg(long, default_value_t = 3)]
        words: usize,
        /// Equal-length lists the records split into; one list prints a flat array.
        #[arg(long, default_value_t = 1)]
        lists: usize,
    },
    /// Decodes camera scripts that start at the given byte offsets of the input.
    Camera {
        /// Lane that determines operand interpretation.
        #[arg(long, value_parser = ["eye", "focus"])]
        lane: String,
        /// Comma-separated script start offsets within the input, in output order.
        #[arg(long, value_delimiter = ',')]
        starts: Vec<usize>,
    },
}

/// Reads the input, decodes it and prints the Rust item.
pub fn run(args: Options) -> Result<()> {
    let bytes = match (&args.file, &args.exe, args.address, args.length) {
        (Some(file), None, _, _) => std::fs::read(file).with_context(|| format!("{file:?}"))?,
        (None, Some(exe), Some(address), Some(length)) => {
            ExecutableImage::read(exe)?.bytes(address, length)?.to_vec()
        }
        _ => bail!("pass --file, or --exe with --address and --length"),
    };
    let item = match args.kind {
        Kind::Mesh => mesh(&args.name, &args.doc, &bytes)?,
        Kind::Sprites { texture_extents } => {
            sprites(&args.name, &args.doc, &bytes, texture_extents)?
        }
        Kind::Vectors {
            stride,
            words,
            lists,
        } => vectors(&args.name, &args.doc, &bytes, stride, words, lists)?,
        Kind::Camera { lane, starts } => camera(&args.name, &args.doc, &bytes, &lane, &starts)?,
    };
    print!("{item}");
    Ok(())
}

/// Formats native positions as `points!` rows within the line width.
///
/// `indent` is the number of leading spaces of each row.
fn points(positions: &[[i16; 3]], indent: usize) -> Result<String> {
    let mut out = String::from("points![\n");
    let mut line = String::new();
    for [x, y, z] in positions {
        let item = format!("{x} {y} {z},");
        if !line.is_empty() && indent + 4 + line.len() + 1 + item.len() > 100 {
            writeln!(out, "{:indent$}    {line}", "")?;
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&item);
    }
    if !line.is_empty() {
        writeln!(out, "{:indent$}    {line}", "")?;
    }
    write!(out, "{:indent$}]", "")?;
    Ok(out)
}

/// Formats U/V pairs as Rust arrays.
fn uvs(uv: &[[u8; 2]]) -> String {
    uv.iter()
        .map(|[u, v]| format!("[{u}, {v}]"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Formats a textured face macro with its brightness when the face is not white.
fn textured(kind: &str, vertices: &[usize], uv: &[[u8; 2]], intensity: u8) -> String {
    let brightness = intensity.saturating_mul(2);
    let vertices = vertices
        .iter()
        .map(|vertex| vertex.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let suffix = if brightness == u8::MAX {
        String::new()
    } else {
        format!("; {brightness}")
    };
    format!("        {kind}!({vertices}; {}{suffix}),", uvs(uv))
}

/// Formats a vertex-colored face macro.
fn colored(kind: &str, vertices: &[usize], rgb: &[[u8; 3]]) -> String {
    let vertices = vertices
        .iter()
        .map(|vertex| vertex.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let colors = rgb
        .iter()
        .map(|[r, g, b]| format!("[{r}, {g}, {b}]"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("        {kind}!({vertices}; rgb {colors}),")
}

/// Formats a mesh table static and its position array.
fn mesh(name: &str, doc: &str, bytes: &[u8]) -> Result<String> {
    let mesh = LmdMesh::from_reader(&mut Cursor::new(bytes))?;
    let mut out = String::new();
    writeln!(out, "/// {doc}")?;
    writeln!(out, "pub(super) static {name}: MeshTable = MeshTable {{")?;
    writeln!(out, "    positions: &{name}_POSITIONS,")?;
    writeln!(out, "    textured: &[")?;
    for face in &mesh.textured_triangles {
        writeln!(
            out,
            "{}",
            textured("tri", &face.vertices, &face.uv, face.intensity)
        )?;
    }
    for face in &mesh.textured_quads {
        writeln!(
            out,
            "{}",
            textured("quad", &face.vertices, &face.uv, face.intensity)
        )?;
    }
    writeln!(out, "    ],\n    colored: &[")?;
    for face in &mesh.triangles {
        let rgb = face.colors.each_ref().map(|color| color.rgb);
        writeln!(out, "{}", colored("tri", &face.vertices, &rgb))?;
    }
    for face in &mesh.quads {
        let rgb = face.colors.each_ref().map(|color| color.rgb);
        writeln!(out, "{}", colored("quad", &face.vertices, &rgb))?;
    }
    writeln!(out, "    ],\n}};\n")?;
    writeln!(out, "/// Lists the native positions of [`{name}`].")?;
    writeln!(
        out,
        "pub(super) static {name}_POSITIONS: [[i16; 3]; {}] = {};",
        mesh.vertices.len(),
        points(&mesh.vertices, 0)?
    )?;
    Ok(out)
}

/// Formats a sprite quad group array.
///
/// With `texture_extents`, a quad whose high extent bytes differ from its
/// geometry size declares them as its texture rectangle size.
fn sprites(name: &str, doc: &str, bytes: &[u8], texture_extents: bool) -> Result<String> {
    let table = SpriteTable::from_reader(&mut Cursor::new(bytes))?;
    let mut out = String::new();
    writeln!(out, "/// {doc}")?;
    writeln!(
        out,
        "pub(super) static {name}: [&[SpriteQuad]; {}] = [",
        table.groups.len()
    )?;
    for group in &table.groups {
        writeln!(out, "    &[")?;
        for sprite in &group.sprites {
            let flip = match sprite.flip() {
                SpriteFlip::None => "",
                SpriteFlip::Horizontal => "; Horizontal",
                SpriteFlip::Vertical => "; Vertical",
                SpriteFlip::Both => "; Both",
            };
            let [x, y] = sprite.origin;
            let [u, v] = sprite.texture_origin;
            let extents = [sprite.texture_width, sprite.texture_height];
            if texture_extents && extents != [sprite.width, sprite.height] {
                ensure!(
                    flip.is_empty(),
                    "sprite quads with texture extents cannot also flip"
                );
                writeln!(
                    out,
                    "        sprite!({}; [{x}, {y}] [{}, {}] / [{}, {}]; [{u}, {v}]),",
                    sprite.texture_page, sprite.width, sprite.height, extents[0], extents[1]
                )?;
            } else {
                writeln!(
                    out,
                    "        sprite!({}; [{x}, {y}] [{}, {}]; [{u}, {v}]{flip}),",
                    sprite.texture_page, sprite.width, sprite.height
                )?;
            }
        }
        writeln!(out, "    ],")?;
    }
    writeln!(out, "];")?;
    Ok(out)
}

/// Formats fixed-stride `i16` records as a flat array or as equal-length lists.
fn vectors(
    name: &str,
    doc: &str,
    bytes: &[u8],
    stride: usize,
    words: usize,
    lists: usize,
) -> Result<String> {
    ensure!(
        words != 0 && stride >= words * 2 && lists != 0,
        "stride must hold the requested words"
    );
    ensure!(
        bytes.len().is_multiple_of(stride),
        "input length is not a multiple of the stride"
    );
    let records = bytes.len() / stride;
    ensure!(
        records.is_multiple_of(lists),
        "records do not split into equal lists"
    );
    let per_list = records / lists;
    let decoded: Vec<Vec<i16>> = bytes
        .chunks_exact(stride)
        .map(|record| {
            record
                .chunks_exact(2)
                .take(words)
                .map_while(|word| word.try_into().ok().map(i16::from_le_bytes))
                .collect()
        })
        .collect();
    let list = |records: &[Vec<i16>], indent: usize| -> Result<String> {
        if words == 3 {
            let positions: Vec<[i16; 3]> = records
                .iter()
                .filter_map(|record| record.as_slice().try_into().ok())
                .collect();
            return points(&positions, indent);
        }
        let mut out = String::from("[\n");
        for record in records {
            writeln!(out, "{:indent$}    {record:?},", "")?;
        }
        write!(out, "{:indent$}]", "")?;
        Ok(out)
    };
    let mut out = String::new();
    writeln!(out, "/// {doc}")?;
    if lists == 1 {
        writeln!(
            out,
            "pub(super) static {name}: [[i16; {words}]; {per_list}] = {};",
            list(&decoded, 0)?
        )?;
    } else {
        writeln!(
            out,
            "pub(super) static {name}: [[[i16; {words}]; {per_list}]; {lists}] = ["
        )?;
        for records in decoded.chunks_exact(per_list) {
            writeln!(out, "    {},", list(records, 4)?)?;
        }
        writeln!(out, "];")?;
    }
    Ok(out)
}

/// Formats camera scripts as slices of instructions.
///
/// Instructions print through their `Debug` form, so the data module imports
/// every variant it uses.
fn camera(name: &str, doc: &str, bytes: &[u8], lane: &str, starts: &[usize]) -> Result<String> {
    let lane = match lane {
        "eye" => CameraLane::Eye,
        _ => CameraLane::Focus,
    };
    let mut out = String::new();
    writeln!(out, "/// {doc}")?;
    writeln!(
        out,
        "pub(super) static {name}: [&[CameraInstruction]; {}] = [",
        starts.len()
    )?;
    for start in starts {
        let script = CameraScript::decode(bytes, *start, lane)?;
        writeln!(out, "    &[")?;
        for entry in &script.entries {
            writeln!(out, "        {:?},", entry.instruction)?;
        }
        writeln!(out, "    ],")?;
    }
    writeln!(out, "];")?;
    Ok(out)
}
