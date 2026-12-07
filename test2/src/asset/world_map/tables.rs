//! Writes and reads `world/destinations.toml` (`field.tbl`) and `world/encounters.toml` (`enc_w.bin`).
//!
//! # `destinations.toml`
//!
//! | Key | Value |
//! | --- | --- |
//! | `pair[]` | 64 destination pairs; pair `n` answers destination codes `(n + 1) << 8` (first) and `((n + 1) << 8) \| 1` (second) |
//! | `pair[].first`, `second` | `{ field, x, y, triangle, facing }`: `maplist` index, native field position in field units, walkmesh triangle, facing in 256 units per turn |
//!
//! The three bytes after the facing repeat it.
//!
//! # `encounters.toml`
//!
//! | Key | Value |
//! | --- | --- |
//! | `yuffie` | 8 `{ level, formation }` records: Cloud level threshold and Yuffie formation, 0 to 1022; terrain `0x19` adds one to the formation |
//! | `chocobo` | 32 `{ formation, rating }` records: chocobo formation and capture rating; formation 9999 matches no encounter |
//! | `table[]` | 64 encounter tables, 4 terrain slots per region, region after region |
//! | `table[].enabled` | Whether the table allows encounters |
//! | `table[].divisor` | Encounter-meter divisor, 0 to 255; 0 fills the meter at once |
//! | `table[].normal`, `back_attack`, `side_attack`, `pincer`, `chocobo` | 6, 2, 1, 1, and 4 `{ formation, weight }` slots: formation 0 to 1023, weight 0 to 63 |
//!
//! The reserved enable bits and the last word of a table are 0.

use crate::asset::names::{comment, Names};
use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{ensure, Result};
use lifestream_formats::world::encounter::formation::{
    ChocoboEncounter, PackedWorldFormation, YuffieEncounter,
};
use lifestream_formats::world::encounter::table::WorldEncounterTable;
use lifestream_formats::world::{WorldEncounters, WorldFieldDestinations, WorldFieldPlacement};
use std::array;
use std::fmt::Write;
use std::slice;
use toml_edit::{InlineTable, Table, Value};

/// Returns the text of `destinations.toml`; `field_name` gives the comment name of a `maplist` index.
///
/// Fails when the three bytes after a facing do not repeat it.
pub fn render_destinations(
    table: &WorldFieldDestinations,
    field_name: &dyn Fn(u16) -> Option<String>,
) -> Result<String> {
    // An all-zero placement is an unused entrance; it gets no field comment.
    let empty = WorldFieldPlacement {
        x: 0,
        y: 0,
        triangle: 0,
        field: 0,
        facing: 0,
        unused: [0; 3],
    };
    let mut out = String::from("schema_version = 1\n");
    for (index, pair) in table.placements.iter().enumerate() {
        let _ = writeln!(out, "\n[[pair]] # destination {:#06x}", (index + 1) << 8);
        for (key, placement) in ["first", "second"].iter().zip(pair) {
            ensure!(
                placement.unused == [placement.facing; 3],
                "destination pair {index} {key}: the bytes after the facing do not repeat it"
            );
            let _ = writeln!(
                out,
                "{key} = {{ field = {}, x = {}, y = {}, triangle = {}, facing = {} }}{}",
                placement.field,
                placement.x,
                placement.y,
                placement.triangle,
                placement.facing,
                match *placement == empty {
                    true => String::new(),
                    false => comment(field_name(placement.field).as_deref()),
                }
            );
        }
    }
    Ok(out)
}

/// Returns the integer of key `key` of an inline table from `min` to `max`.
fn inline_integer(
    reader: &mut Reader,
    record: &InlineTable,
    table: &Table,
    key: &str,
    min: i64,
    max: i64,
) -> i64 {
    match record.get(key) {
        Some(value) => reader.value_integer(value, table, key, min, max),
        None => {
            reader.error(None, table, format!("a record needs `{key}`"));
            0
        }
    }
}

/// Returns the field destination table of `destinations.toml`.
///
/// With `fields`, the number of fields of the catalog's `maplist.toml`, a
/// used placement must name a field ID below it.
pub fn read_destinations(
    source: &SourceFile,
    fields: Option<usize>,
) -> Result<WorldFieldDestinations, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "pair"]);
    let pairs = reader.tables(root, "pair");
    if pairs.len() != 64 {
        reader.error(
            root.get("pair"),
            root,
            "the table needs 64 `[[pair]]` records",
        );
    }
    let empty = WorldFieldPlacement {
        x: 0,
        y: 0,
        triangle: 0,
        field: 0,
        facing: 0,
        unused: [0; 3],
    };
    let mut placements: [[WorldFieldPlacement; 2]; 64] = array::from_fn(|_| [empty, empty]);
    for (pair, table) in placements.iter_mut().zip(&pairs) {
        reader.known_keys(table, &["first", "second"]);
        for (placement, key) in pair.iter_mut().zip(["first", "second"]) {
            let Some(record) = table.get(key).and_then(|item| item.as_inline_table()) else {
                reader.error(
                    table.get(key),
                    table,
                    format!("`{key}` needs an inline table"),
                );
                continue;
            };
            let short = i64::from(u16::MAX);
            let signed = (i64::from(i16::MIN), i64::from(i16::MAX));
            let facing = inline_integer(&mut reader, record, table, "facing", 0, 255) as u8;
            *placement = WorldFieldPlacement {
                x: inline_integer(&mut reader, record, table, "x", signed.0, signed.1) as i16,
                y: inline_integer(&mut reader, record, table, "y", signed.0, signed.1) as i16,
                triangle: inline_integer(&mut reader, record, table, "triangle", 0, short) as u16,
                field: inline_integer(&mut reader, record, table, "field", 0, short) as u16,
                facing,
                unused: [facing; 3],
            };
            if let Some(fields) = fields
                .filter(|fields| *placement != empty && usize::from(placement.field) >= *fields)
            {
                reader.error(
                    table.get(key),
                    table,
                    format!(
                        "field {} is not in `fields/maplist.toml`, which has fields 0 to {}",
                        placement.field,
                        fields.saturating_sub(1)
                    ),
                );
            }
            for (name, _) in record.iter() {
                if !["field", "x", "y", "triangle", "facing"].contains(&name) {
                    reader.error(table.get(key), table, format!("unknown key `{name}`"));
                }
            }
        }
    }
    match reader.finish(source) {
        None => Ok(WorldFieldDestinations { placements }),
        Some(file) => Err(file),
    }
}

/// Appends a key with formation slots, a slot per line with its formation names.
fn write_slots(out: &mut String, key: &str, slots: &[PackedWorldFormation], names: &Names) {
    let _ = writeln!(out, "{key} = [");
    for slot in slots {
        let _ = writeln!(
            out,
            "    {{ formation = {}, weight = {} }},{}",
            slot.formation(),
            slot.weight(),
            match slot.0 {
                0 => String::new(),
                _ => comment(names.formation(slot.formation())),
            }
        );
    }
    let _ = writeln!(out, "]");
}

/// Returns the text of `encounters.toml`.
///
/// Fails when reserved enable bits or the last word of a table are not 0.
pub fn render_encounters(encounters: &WorldEncounters, names: &Names) -> Result<String> {
    let mut out = String::from("schema_version = 1\n\nyuffie = [\n");
    for record in &encounters.yuffie {
        let _ = writeln!(
            out,
            "    {{ level = {}, formation = {} }},{}",
            record.level_threshold,
            record.formation,
            comment(names.formation(record.formation))
        );
    }
    out.push_str("]\n\nchocobo = [\n");
    for record in &encounters.chocobo {
        let _ = writeln!(
            out,
            "    {{ formation = {}, rating = {} }},{}",
            record.formation,
            record.rating,
            comment(names.formation(record.formation))
        );
    }
    out.push_str("]\n");
    for (region, slots) in encounters.areas.iter().enumerate() {
        for (slot, table) in slots.iter().enumerate() {
            ensure!(
                table.unknown_flags() == 0 && table.unused == 0,
                "encounter region {region}, slot {slot} has reserved bits that are not 0"
            );
            let _ = writeln!(out, "\n[[table]] # region {region}, terrain slot {slot}");
            let _ = writeln!(out, "enabled = {}", table.enabled());
            let _ = writeln!(out, "divisor = {}", table.rate_divisor);
            write_slots(&mut out, "normal", &table.normal, names);
            write_slots(&mut out, "back_attack", &table.alternate_pair, names);
            write_slots(
                &mut out,
                "side_attack",
                slice::from_ref(&table.multiple_party),
                names,
            );
            write_slots(
                &mut out,
                "pincer",
                slice::from_ref(&table.alternate_single),
                names,
            );
            write_slots(&mut out, "chocobo", &table.chocobo, names);
        }
    }
    Ok(out)
}

/// Returns the inline tables of array key `key` of `table`, or reports that it needs `count` of them.
fn records<'a>(
    reader: &mut Reader,
    table: &'a Table,
    key: &str,
    count: usize,
) -> Vec<&'a InlineTable> {
    let records: Option<Vec<&InlineTable>> = table
        .get(key)
        .and_then(|item| item.as_array())
        .and_then(|array| array.iter().map(Value::as_inline_table).collect());
    match records {
        Some(records) if records.len() == count => records,
        _ => {
            reader.error(
                table.get(key),
                table,
                format!("`{key}` needs {count} inline tables"),
            );
            Vec::new()
        }
    }
}

/// Returns the formation slots of key `key` of `table`.
fn read_slots<const N: usize>(
    reader: &mut Reader,
    table: &Table,
    key: &str,
) -> [PackedWorldFormation; N] {
    let mut slots: [PackedWorldFormation; N] = array::from_fn(|_| PackedWorldFormation(0));
    for (slot, record) in slots.iter_mut().zip(records(reader, table, key, N)) {
        let formation = inline_integer(reader, record, table, "formation", 0, 1023) as u16;
        let weight = inline_integer(reader, record, table, "weight", 0, 63) as u16;
        *slot = PackedWorldFormation(formation | weight << 10);
    }
    slots
}

/// Returns the encounter tables of `encounters.toml`.
pub fn read_encounters(source: &SourceFile) -> Result<WorldEncounters, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    let short = i64::from(u16::MAX);
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "yuffie", "chocobo", "table"]);
    let mut yuffie: [YuffieEncounter; 8] = array::from_fn(|_| YuffieEncounter {
        level_threshold: 0,
        formation: 0,
    });
    for (entry, record) in yuffie
        .iter_mut()
        .zip(records(&mut reader, root, "yuffie", 8))
    {
        entry.level_threshold = inline_integer(&mut reader, record, root, "level", 0, short) as u16;
        // Terrain 0x19 adds one to the Yuffie formation, so 1022 is the last valid ID.
        entry.formation = inline_integer(&mut reader, record, root, "formation", 0, 1022) as u16;
    }
    let mut chocobo: [ChocoboEncounter; 32] = array::from_fn(|_| ChocoboEncounter {
        formation: 0,
        rating: 0,
    });
    for (entry, record) in chocobo
        .iter_mut()
        .zip(records(&mut reader, root, "chocobo", 32))
    {
        entry.formation = inline_integer(&mut reader, record, root, "formation", 0, short) as u16;
        entry.rating = inline_integer(&mut reader, record, root, "rating", 0, short) as u16;
    }
    let tables = reader.tables(root, "table");
    if tables.len() != 64 {
        reader.error(
            root.get("table"),
            root,
            "the file needs 64 `[[table]]` records",
        );
    }
    let mut areas: [[WorldEncounterTable; 4]; 16] = array::from_fn(|_| {
        array::from_fn(|_| WorldEncounterTable {
            flags: 0,
            rate_divisor: 0,
            normal: array::from_fn(|_| PackedWorldFormation(0)),
            alternate_pair: array::from_fn(|_| PackedWorldFormation(0)),
            multiple_party: PackedWorldFormation(0),
            alternate_single: PackedWorldFormation(0),
            chocobo: array::from_fn(|_| PackedWorldFormation(0)),
            unused: 0,
        })
    });
    for (slot, table) in areas.iter_mut().flatten().zip(&tables) {
        reader.known_keys(
            table,
            &[
                "enabled",
                "divisor",
                "normal",
                "back_attack",
                "side_attack",
                "pincer",
                "chocobo",
            ],
        );
        let [side_attack] = read_slots::<1>(&mut reader, table, "side_attack");
        let [pincer] = read_slots::<1>(&mut reader, table, "pincer");
        *slot = WorldEncounterTable {
            flags: u8::from(reader.boolean(table, "enabled")),
            rate_divisor: reader.integer(table, "divisor", 0, 255) as u8,
            normal: read_slots(&mut reader, table, "normal"),
            alternate_pair: read_slots(&mut reader, table, "back_attack"),
            multiple_party: side_attack,
            alternate_single: pincer,
            chocobo: read_slots(&mut reader, table, "chocobo"),
            unused: 0,
        };
    }
    match reader.finish(source) {
        None => Ok(WorldEncounters {
            yuffie,
            chocobo,
            areas,
        }),
        Some(file) => Err(file),
    }
}
