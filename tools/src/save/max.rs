//! Raises every character of a Lifestream autosave to its limits in place.
//!
//! Test scenes load the result with `--load-save` to win scripted fights
//! without grinding. The tool decodes the `.las` file, sets level 99, all six
//! base stats to 255, 9999 HP and 999 MP on every playable record, and writes
//! the file again with the same header. `--field` and `--spawn` also move the
//! saved field placement, so a scene starts next to the event it tests, and
//! `--gp` sets the Gold Saucer GP. `--ridden-chocobo` marks a bred chocobo
//! of a color as ridden, so the next world arrival that remounts it puts the
//! party on it, `--buggy` gives or removes the Buggy, and `--buggy-boarded`
//! puts the party on board. The other field bank
//! values and the save extension, such as the randomizer state, stay
//! unchanged.

use anyhow::{anyhow, ensure, Context, Result};
use clap::{value_parser, Args, ValueEnum};
use lifestream_state::autosave::{
    AutosaveFile, AutosaveTarget, SaveTargetSpawn, SAVE_FORMAT_VERSION, SAVE_MAGIC,
};
use lifestream_state::{BankId, FF7Memory};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

/// Field bank 2 address of the Gold Saucer GP, a 16-bit value.
const GP_ADDRESS: u8 = 74;

/// Field bank 1 address of the bred chocobo flags: bit 1 marks the chocobo as
/// ridden, bits 2 to 6 select yellow, green, blue, black or gold.
const CHOCOBO_ADDRESS: u8 = 126;

/// Field bank 1 address of the vehicle flags: bit 0 marks the Buggy as owned,
/// bit 1 the party on board.
const VEHICLE_ADDRESS: u8 = 127;

/// Selects the color of the ridden bred chocobo.
#[derive(Clone, Copy, ValueEnum)]
enum ChocoboColor {
    /// Color bit 2.
    Yellow,
    /// Color bit 3.
    Green,
    /// Color bit 4.
    Blue,
    /// Color bit 5.
    Black,
    /// Color bit 6.
    Gold,
}

/// Selects the autosave to edit.
#[derive(Args)]
pub struct Options {
    /// Filesystem path to the `.las` autosave; the file is overwritten.
    path: PathBuf,
    /// New field placement as `X:Y:TRIANGLE:DIRECTION`, in the units of the
    /// saved placement, which the tool prints; field saves only.
    #[arg(long, value_name = "X:Y:TRIANGLE:DIRECTION")]
    spawn: Option<String>,
    /// New field as `NAME:MAP_ID`, with the `maplist` id; field saves only.
    /// Pass `--spawn` as well, because the old placement belongs to the old field.
    #[arg(long, value_name = "NAME:MAP_ID", requires = "spawn")]
    field: Option<String>,
    /// Gold Saucer GP to set, up to 10000 (field bank 2, 16-bit value at 74).
    #[arg(long, value_parser = value_parser!(u16).range(0..=10000))]
    gp: Option<u16>,
    /// Bred chocobo color to mark as ridden (field bank 1, bits 1 to 6 at 126).
    #[arg(long, value_enum)]
    ridden_chocobo: Option<ChocoboColor>,
    /// Gives the Buggy with `true` (field bank 1, bit 0 at 127) or removes it
    /// with `false` (bits 0 and 1 at 127). The party is not on board.
    #[arg(long)]
    buggy: Option<bool>,
    /// Puts the party on board the given Buggy (field bank 1, bit 1 at 127),
    /// as after driving into a town; needs `--buggy true`.
    #[arg(long, requires = "buggy")]
    buggy_boarded: bool,
}

/// Raises the characters of the autosave and rewrites the file.
pub fn run(args: Options) -> Result<()> {
    let bytes = fs::read(&args.path).with_context(|| format!("read {}", args.path.display()))?;
    let header = SAVE_MAGIC.len() + 2;
    let version = bytes
        .get(SAVE_MAGIC.len()..header)
        .map(|version| u16::from_le_bytes([version[0], version[1]]));
    ensure!(
        bytes.starts_with(&SAVE_MAGIC) && version == Some(SAVE_FORMAT_VERSION),
        "{} is not a Lifestream autosave of format {SAVE_FORMAT_VERSION}",
        args.path.display()
    );
    let mut save: AutosaveFile = ciborium::de::from_reader(&bytes[header..])
        .map_err(|error| anyhow!("decode autosave payload: {error}"))?;
    let mut memory = FF7Memory::for_inspection();
    memory.apply_snapshot(save.memory);
    memory.max_character_records();
    if let Some(gp) = args.gp {
        memory.write_u16(&BankId::Bank2U16, GP_ADDRESS, gp);
    }
    if let Some(color) = args.ridden_chocobo {
        // Bit 0, the caught wild chocobo, and bit 7 stay unchanged.
        let flags = memory.read_u8(&BankId::Bank1U8, CHOCOBO_ADDRESS) & 0b1000_0001;
        let color_bit = 2 + color as u8;
        memory.write_u8(
            &BankId::Bank1U8,
            CHOCOBO_ADDRESS,
            flags | 0b10 | (1 << color_bit),
        );
    }
    if let Some(owned) = args.buggy {
        let flags = memory.read_u8(&BankId::Bank1U8, VEHICLE_ADDRESS) & !0b11;
        let boarded = if owned && args.buggy_boarded { 0b10 } else { 0 };
        memory.write_u8(
            &BankId::Bank1U8,
            VEHICLE_ADDRESS,
            flags | u8::from(owned) | boarded,
        );
    }
    save.memory = memory.snapshot();
    if let AutosaveTarget::Field(location) = &mut save.target {
        if let Some(spawn) = &location.spawn {
            println!(
                "saved placement in {}: {}:{}:{}:{}",
                location.target_field_name, spawn.x, spawn.y, spawn.walkmesh, spawn.direction
            );
        }
    }
    if let Some(text) = &args.field {
        let Some((name, id)) = text.split_once(':') else {
            return Err(anyhow!("--field reads NAME:MAP_ID, not {text}"));
        };
        let AutosaveTarget::Field(location) = &mut save.target else {
            return Err(anyhow!("--field needs a field autosave"));
        };
        location.target_field_name = name.to_string();
        location.target_map_id = id.parse()?;
    }
    if let Some(text) = &args.spawn {
        let parts: Vec<&str> = text.split(':').collect();
        let [x, y, walkmesh, direction] = parts.as_slice() else {
            return Err(anyhow!("--spawn reads X:Y:TRIANGLE:DIRECTION, not {text}"));
        };
        let AutosaveTarget::Field(location) = &mut save.target else {
            return Err(anyhow!("--spawn needs a field autosave"));
        };
        let spawn = location
            .spawn
            .as_mut()
            .context("the autosave has no field placement")?;
        *spawn = SaveTargetSpawn {
            x: x.parse()?,
            y: y.parse()?,
            walkmesh: walkmesh.parse()?,
            direction: direction.parse()?,
        };
    }

    let mut encoded = Vec::new();
    encoded.write_all(&SAVE_MAGIC)?;
    encoded.write_all(&SAVE_FORMAT_VERSION.to_le_bytes())?;
    ciborium::ser::into_writer(&save, &mut encoded)
        .map_err(|error| anyhow!("encode autosave payload: {error}"))?;
    fs::write(&args.path, &encoded).with_context(|| format!("write {}", args.path.display()))?;
    println!("maxed the characters of {}", args.path.display());
    Ok(())
}
