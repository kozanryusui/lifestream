//! Writes the Fort Condor tables that only the executable holds.
//!
//! The Fort Condor module registers its HUD sprites at start with calls
//! whose arguments are immediate operands. The command runs the
//! registration function on the [`Machine`], records the arguments of each
//! registration call and reads the model frame counts and the marker
//! heights of the data section. It writes them as typed Rust statics to the
//! condor crate's `data` module; the types live in the crate's `tables`
//! module.

use super::{
    image::ExecutableImage,
    x86::{argument, CallResult, Machine},
};

use anyhow::{bail, Context, Result};
use clap::Args;
use std::{cell::RefCell, fmt::Write, path::PathBuf};

/// Selects the executable and the output file.
#[derive(Args)]
pub struct Options {
    /// Game executable.
    #[arg(long)]
    exe: PathBuf,
    /// Output Rust file.
    #[arg(long, default_value = "crates/lifestream-minigame-condor/src/data.rs")]
    output: PathBuf,
}

/// Sprite registration of the module start.
const REGISTER_FUNCTION: u32 = 0x005f_933f;
/// Registration call: `(id, width, height, u, v, palette, blended, anchor,
/// sheet, depth)`.
const SPRITE_FUNCTION: u32 = 0x0060_7b91;
/// Sprite slots of the module.
const SPRITE_COUNT: usize = 0xa9;
/// Model records of the unit types: a count byte, then 31 path pointers.
const MODEL_RECORDS: u32 = 0x0090_1b80;
/// Bytes per model record.
const MODEL_RECORD_SIZE: u32 = 0x7c;
/// Unit types with models.
const MODEL_TYPES: u32 = 29;
/// Marker height per unit type.
const MARKER_HEIGHTS: u32 = 0x0090_1a98;
/// Unit types with a marker height.
const MARKER_TYPES: u32 = 26;

/// Sprite anchors by the address the registration passes.
const ANCHORS: [(u32, &str); 4] = [
    (0, "None"),
    (0x00cb_ccc0, "Cursor"),
    (0x00c7_4ca0, "Panel"),
    (0x00c7_5268, "Target"),
];

/// Sheets by registration index; the module registers no sprite of the
/// effect sheet `0`.
const SHEETS: [&str; 9] = [
    "",
    "Panels",
    "Icons",
    "",
    "",
    "Messages",
    "Names",
    "MessagesJapanese",
    "Descriptions",
];

/// Holds the arguments of a registration call.
struct Registration {
    /// Sprite id.
    id: u32,
    /// Remaining arguments in call order.
    arguments: [u32; 9],
}

/// Writes the Fort Condor tables.
pub fn run(options: Options) -> Result<()> {
    let image = ExecutableImage::read(&options.exe)?;
    let calls = RefCell::new(Vec::new());
    let handler = |target: u32, machine: &Machine| -> Result<CallResult> {
        if target == SPRITE_FUNCTION {
            calls.borrow_mut().push(Registration {
                id: argument(machine, 0) & 0xffff,
                arguments: [1, 2, 3, 4, 5, 6, 7, 8, 9].map(|index| argument(machine, index)),
            });
        }
        Ok(CallResult::Return(0))
    };
    let mut machine = Machine::new(&image);
    machine
        .run(REGISTER_FUNCTION, &handler)
        .context("sprite registration")?;
    let mut out = String::new();
    writeln!(
        out,
        "//! Holds the Fort Condor tables that only the executable holds.\n//!\n//! `cargo run -p tools -- gen condor-tables` writes this file. The types\n//! live in [`crate::tables`].\n\nuse crate::tables::{{SpriteAnchor, SpriteRecord, SpriteSheet}};\n"
    )?;
    write_sprites(&calls.borrow(), &mut out)?;
    let counts = (0..MODEL_TYPES)
        .map(|unit_type| {
            image
                .bytes(MODEL_RECORDS + unit_type * MODEL_RECORD_SIZE, 1)
                .map(|bytes| bytes[0])
        })
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Model frames per unit type; type `t` owns the next `MODEL_FRAMES[t]`\n/// archive models in member order.\npub(crate) const MODEL_FRAMES: [u8; {MODEL_TYPES}] = {counts:?};\n"
    )?;
    let heights = image.bytes(MARKER_HEIGHTS, MARKER_TYPES as usize)?;
    writeln!(
        out,
        "/// Height in walk pixels above a unit of each type where the selection\n/// marker floats.\npub(crate) const MARKER_HEIGHTS: [u8; {MARKER_TYPES}] = {heights:?};"
    )?;
    std::fs::write(&options.output, out)
        .with_context(|| format!("{}", options.output.display()))?;
    println!("wrote {}", options.output.display());
    Ok(())
}

/// Writes the sprite records by sprite id.
fn write_sprites(calls: &[Registration], out: &mut String) -> Result<()> {
    let mut records: Vec<Option<String>> = vec![None; SPRITE_COUNT];
    for call in calls {
        let [width, height, u, v, palette, blended, anchor, sheet, depth] = call.arguments;
        let anchor = ANCHORS
            .iter()
            .find(|(address, _)| *address == anchor)
            .map(|(_, name)| *name)
            .with_context(|| format!("sprite {:#x} anchor {anchor:#x}", call.id))?;
        let sheet = SHEETS
            .get(sheet as usize)
            .filter(|name| !name.is_empty())
            .with_context(|| format!("sprite {:#x} sheet {sheet}", call.id))?;
        let Some(slot) = records.get_mut(call.id as usize) else {
            bail!("sprite id {:#x} outside the table", call.id);
        };
        *slot = Some(format!(
            "    Some(SpriteRecord {{ size: [{}, {}], uv: [{}, {}], palette: {}, sheet: SpriteSheet::{sheet}, blended: {}, anchor: SpriteAnchor::{anchor}, depth: {:?} }}),",
            width & 0xffff,
            height & 0xffff,
            u & 0xffff,
            v & 0xffff,
            palette & 0xff,
            blended & 0xffff != 0,
            f32::from_bits(depth)
        ));
    }
    writeln!(
        out,
        "/// Sprite records by sprite id; `None` marks ids the module does not\n/// register.\npub(crate) static SPRITES: [Option<SpriteRecord>; {SPRITE_COUNT}] = [\n{}\n];\n",
        records
            .into_iter()
            .map(|record| record.unwrap_or_else(|| "    None,".to_string()))
            .collect::<Vec<_>>()
            .join("\n")
    )?;
    Ok(())
}
