//! Writes and reads `encounters.toml`, the random battle tables of field section 6.
//!
//! The file has exactly two `[[table]]` records; field scripts select one with
//! `BTLTB`. Each slot is an inline table `{ formation = n, probability = n }`.
//!
//! | Key | Value |
//! | --- | --- |
//! | `table[].enabled` | Whether random battles can occur |
//! | `table[].rate` | Danger divisor, 0 to 255 |
//! | `table[].normal` | Six normal slots; the first five use their probability out of 64, the sixth takes the remainder |
//! | `table[].back_attack` | Two back attack slots |
//! | `table[].side_attack`, `pincer_attack` | A side attack slot and a pincer attack slot |
//!
//! `formation` is a scene formation ID from 0 to 1023; `probability` is 0 to 63.

use crate::asset::names::{comment, Names};
use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use lifestream_formats::fld::{EncounterSection, EncounterSlot, EncounterTable};
use std::fmt::Write;
use toml_edit::{Table, Value};

/// Returns the text of an encounter slot.
fn slot_text(slot: &EncounterSlot) -> String {
    format!(
        "{{ formation = {}, probability = {} }}",
        slot.formation, slot.probability
    )
}

/// Returns the comment with the enemies of the formation of a slot; empty slots have probability 0 and no comment.
fn slot_comment(slot: &EncounterSlot, names: &Names) -> String {
    match slot.probability {
        0 => String::new(),
        _ => comment(names.formation(slot.formation)),
    }
}

/// Returns the text of `encounters.toml`, with `names` in formation comments.
pub fn render(section: &EncounterSection, names: &Names) -> String {
    let mut out = String::from("schema_version = 1\n");
    for table in &section.encounter_tables {
        let list = |slots: &[EncounterSlot]| {
            let items: Vec<String> = slots
                .iter()
                .map(|slot| format!("    {},{}\n", slot_text(slot), slot_comment(slot, names)))
                .collect();
            format!("[\n{}]", items.concat())
        };
        let _ = writeln!(out, "\n[[table]]");
        let _ = writeln!(out, "enabled = {}", table.enabled);
        let _ = writeln!(out, "rate = {}", table.rate);
        let _ = writeln!(out, "normal = {}", list(&table.normal));
        let _ = writeln!(out, "back_attack = {}", list(&table.back_attacks));
        let _ = writeln!(
            out,
            "side_attack = {}{}",
            slot_text(&table.side_attack),
            slot_comment(&table.side_attack, names)
        );
        let _ = writeln!(
            out,
            "pincer_attack = {}{}",
            slot_text(&table.pincer_attack),
            slot_comment(&table.pincer_attack, names)
        );
    }
    out
}

/// Returns an encounter slot of an inline table value.
fn read_slot(
    reader: &mut Reader,
    value: Option<&Value>,
    table: &Table,
    key: &str,
) -> EncounterSlot {
    let slot = value.and_then(Value::as_inline_table);
    let field = |name: &str| slot.and_then(|slot| slot.get(name));
    match (field("formation"), field("probability")) {
        (Some(formation), Some(probability)) => EncounterSlot {
            formation: reader.value_integer(formation, table, key, 0, 1023) as u16,
            probability: reader.value_integer(probability, table, key, 0, 63) as u8,
        },
        _ => {
            reader.error(
                table.get(key),
                table,
                format!("`{key}` needs slots `{{ formation = n, probability = n }}`"),
            );
            EncounterSlot {
                formation: 0,
                probability: 0,
            }
        }
    }
}

/// Returns `N` encounter slots of an array key.
fn read_slots<const N: usize>(reader: &mut Reader, table: &Table, key: &str) -> [EncounterSlot; N] {
    let values: Vec<&Value> = table
        .get(key)
        .and_then(|item| item.as_array())
        .map(|array| array.iter().collect())
        .unwrap_or_default();
    if values.len() != N {
        reader.error(table.get(key), table, format!("`{key}` needs {N} slots"));
    }
    std::array::from_fn(|index| read_slot(reader, values.get(index).copied(), table, key))
}

/// Returns the encounter section of `encounters.toml`.
pub fn read(source: &SourceFile) -> Result<EncounterSection, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "table"]);
    let tables = reader.tables(root, "table");
    if tables.len() != 2 {
        reader.error(
            root.get("table"),
            root,
            "`encounters.toml` needs two `[[table]]` records",
        );
    }
    let tables: Vec<EncounterTable> = tables
        .iter()
        .map(|table| {
            reader.known_keys(
                table,
                &[
                    "enabled",
                    "rate",
                    "normal",
                    "back_attack",
                    "side_attack",
                    "pincer_attack",
                ],
            );
            EncounterTable {
                enabled: reader.boolean(table, "enabled"),
                rate: reader.integer(table, "rate", 0, 255) as u8,
                normal: read_slots::<6>(&mut reader, table, "normal"),
                back_attacks: read_slots::<2>(&mut reader, table, "back_attack"),
                side_attack: read_slot(
                    &mut reader,
                    table.get("side_attack").and_then(|i| i.as_value()),
                    table,
                    "side_attack",
                ),
                pincer_attack: read_slot(
                    &mut reader,
                    table.get("pincer_attack").and_then(|i| i.as_value()),
                    table,
                    "pincer_attack",
                ),
            }
        })
        .collect();
    let tables = <[EncounterTable; 2]>::try_from(tables);
    match (reader.finish(source), tables) {
        (None, Ok(encounter_tables)) => Ok(EncounterSection { encounter_tables }),
        (Some(file), _) => Err(file),
        (None, Err(_)) => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics: Vec::new(),
        }),
    }
}
