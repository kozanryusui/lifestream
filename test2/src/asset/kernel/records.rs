//! Lists the source fields of the growth and initial character records of `KERNEL.BIN`.
//!
//! Each [`record!`](crate::record) line names the fields that a source file
//! holds and the fixed fields with their stock fill. The other records are in
//! [`super::inventory`].

use crate::asset::field::models::quoted;
use crate::asset::kernel::{Field, Record};
use crate::asset::named::{Bits, CHARACTER};
use crate::asset::names::{list_comment, Names};
use crate::asset::reader::Reader;
use crate::lang::battle_ai::names::STATUS_FLAGS;
use crate::lang::text::{decode_field, encode_field, FieldDomain};
use crate::record;

use anyhow::{ensure, Context, Result};
use lifestream_formats::kernel::kernel1::raw::{GrowthRecord, InitCharacter};
use std::fmt::Write;
use toml_edit::{Item, Table, Value};

record!(GrowthRecord {
    curves,
    join_level,
    limits,
    kill_thresholds,
    use_thresholds,
    gauge_divisors,
} fixed {
    unused_9 = 0xFF,
    unused_b = 0xFF,
});

/// Returns the field text body of a fixed name field, and checks its `0xFF` fill.
fn name_text(field: &[u8]) -> Result<String> {
    let end = field
        .iter()
        .position(|byte| *byte == 0xFF)
        .unwrap_or(field.len());
    let (text, fill) = field.split_at(end);
    ensure!(
        fill.iter().all(|byte| *byte == 0xFF),
        "the name field has bytes after its terminator"
    );
    decode_field(text, &FieldDomain::Field).context("the name has bytes without a source form")
}

/// Bit of the row byte that the source keeps; the stock data sets the other bits.
const FRONT_ROW: u8 = 1;

/// First inventory IDs of the weapons, armor, and accessories, in equipment slot order.
const EQUIPMENT_BASES: [u16; 3] = [128, 256, 288];

/// Returns the comment with the materia names of the occupied slots of a materia slot list.
fn materia_comment(slots: &[u32], names: &Names) -> String {
    list_comment(
        slots
            .iter()
            .filter(|slot| **slot != u32::MAX)
            .map(|slot| names.materia(slot & 0xFF)),
    )
}

/// Saved status flags of a character record.
const SAVED_STATUSES: Bits = Bits {
    names: &STATUS_FLAGS,
    width: 8,
};

/// Key prefix of the saved statuses.
const STATUS_BIT: &str = "status_";

/// Bits 12 to 15 of `learned_limits`, shifted down by 12; they have no known effect.
const UNKNOWN_LEARNED_LIMITS: Bits = Bits {
    names: &[
        "unknown_learned_limit_12",
        "unknown_learned_limit_13",
        "unknown_learned_limit_14",
        "unknown_learned_limit_15",
    ],
    width: 4,
};

/// Returns the text of the learned Limits: `[level, position]` pairs, both from 1.
fn learned_limits_text(learned: u16) -> String {
    let pairs: Vec<String> = (0..12)
        .filter(|bit| learned & (1 << bit) != 0)
        .map(|bit| format!("[{}, {}]", bit / 3 + 1, bit % 3 + 1))
        .collect();
    format!("[{}]", pairs.join(", "))
}

/// Returns the learned Limit bits of key `learned_limits`: `[level, position]` pairs, level 1 to 4,
/// position 1 to 3.
fn read_learned_limits(reader: &mut Reader, table: &Table) -> u16 {
    let value = table.get("learned_limits").and_then(Item::as_value);
    let mut learned = 0;
    let mut valid = true;
    match value.and_then(Value::as_array) {
        Some(array) => {
            for entry in array.iter() {
                let pair: Option<Vec<i64>> = entry
                    .as_array()
                    .map(|pair| pair.iter().filter_map(Value::as_integer).collect());
                match pair.as_deref() {
                    Some([level @ 1..=4, position @ 1..=3]) => {
                        learned |= 1 << ((level - 1) * 3 + position - 1);
                    }
                    _ => valid = false,
                }
            }
        }
        None => valid = false,
    }
    if !valid {
        reader.value_error(
            value,
            table,
            "`learned_limits` needs `[level, position]` pairs, level 1 to 4 and position 1 to 3",
        );
    }
    learned
}

impl Record for InitCharacter {
    const KEYS: &'static [&'static str] = &[
        "character",
        "level",
        "stats",
        "bonuses",
        "limit_level",
        "limit_gauge",
        "display_name",
        "equipment",
        "front_row",
        "level_gauge",
        "learned_limits",
        "kills",
        "limit_uses",
        "hp",
        "mp",
        "hp_max",
        "mp_max",
        "exp",
        "weapon_materia",
        "armor_materia",
        "exp_to_next",
    ];
    const BITS: &'static [(&'static Bits, &'static str)] =
        &[(&SAVED_STATUSES, STATUS_BIT), (&UNKNOWN_LEARNED_LIMITS, "")];

    fn render(&self, out: &mut String, names: &Names) -> Result<()> {
        ensure!(self.unused_34 == 0, "the unused character word is not 0");
        ensure!(
            self.row | FRONT_ROW == 0xFF,
            "the row byte clears an unused bit"
        );
        let _ = writeln!(out, "character = {}", CHARACTER.text(u32::from(self.id)));
        let _ = writeln!(out, "level = {}", self.level);
        let _ = writeln!(out, "stats = {}", self.stats.text());
        let _ = writeln!(out, "bonuses = {}", self.bonuses.text());
        let _ = writeln!(out, "limit_level = {}", self.limit_level);
        let _ = writeln!(out, "limit_gauge = {}", self.limit_gauge);
        let name = name_text(&self.name)?;
        let _ = writeln!(out, "display_name = {}", quoted(&name));
        let equipment = self
            .equipment
            .iter()
            .zip(EQUIPMENT_BASES)
            .filter(|(id, _)| **id != 0xFF)
            .map(|(id, base)| names.item(base + u16::from(*id)));
        let _ = writeln!(
            out,
            "equipment = {}{}",
            self.equipment.text(),
            list_comment(equipment)
        );
        let _ = writeln!(out, "front_row = {}", self.row & FRONT_ROW != 0);
        let _ = writeln!(out, "level_gauge = {}", self.level_gauge);
        let _ = writeln!(
            out,
            "learned_limits = {}",
            learned_limits_text(self.learned_limits)
        );
        let _ = writeln!(out, "kills = {}", self.kills);
        let _ = writeln!(out, "limit_uses = {}", self.limit_uses.text());
        let _ = writeln!(out, "hp = {}", self.hp.text());
        let _ = writeln!(out, "mp = {}", self.mp.text());
        let _ = writeln!(out, "hp_max = {}", self.hp_max);
        let _ = writeln!(out, "mp_max = {}", self.mp_max);
        let _ = writeln!(out, "exp = {}", self.exp);
        let _ = writeln!(
            out,
            "weapon_materia = {}{}",
            self.weapon_materia.text(),
            materia_comment(&self.weapon_materia, names)
        );
        let _ = writeln!(
            out,
            "armor_materia = {}{}",
            self.armor_materia.text(),
            materia_comment(&self.armor_materia, names)
        );
        let _ = writeln!(out, "exp_to_next = {}", self.exp_to_next);
        SAVED_STATUSES.write(out, STATUS_BIT, u32::from(self.statuses));
        UNKNOWN_LEARNED_LIMITS.write(out, "", u32::from(self.learned_limits >> 12));
        Ok(())
    }

    fn read(reader: &mut Reader, table: &Table) -> Self {
        let text = reader.string(table, "display_name");
        let span = 0..text.len();
        let mut name = [0xFFu8; 12];
        match encode_field(&text, &span, &FieldDomain::Field) {
            Ok(bytes) if bytes.len() <= name.len() => name[..bytes.len()].copy_from_slice(&bytes),
            _ => reader.error(
                table.get("display_name"),
                table,
                "the name needs at most 12 bytes of field text",
            ),
        }
        let front = reader.boolean(table, "front_row");
        Self {
            id: CHARACTER.read(reader, table, "character") as u8,
            level: Field::read(reader, table, "level"),
            stats: Field::read(reader, table, "stats"),
            bonuses: Field::read(reader, table, "bonuses"),
            limit_level: Field::read(reader, table, "limit_level"),
            limit_gauge: Field::read(reader, table, "limit_gauge"),
            name,
            equipment: Field::read(reader, table, "equipment"),
            statuses: SAVED_STATUSES.read(reader, table, STATUS_BIT) as u8,
            row: !FRONT_ROW | u8::from(front),
            level_gauge: Field::read(reader, table, "level_gauge"),
            learned_limits: read_learned_limits(reader, table)
                | (UNKNOWN_LEARNED_LIMITS.read(reader, table, "") << 12) as u16,
            kills: Field::read(reader, table, "kills"),
            limit_uses: Field::read(reader, table, "limit_uses"),
            hp: Field::read(reader, table, "hp"),
            mp: Field::read(reader, table, "mp"),
            unused_34: 0,
            hp_max: Field::read(reader, table, "hp_max"),
            mp_max: Field::read(reader, table, "mp_max"),
            exp: Field::read(reader, table, "exp"),
            weapon_materia: Field::read(reader, table, "weapon_materia"),
            armor_materia: Field::read(reader, table, "armor_materia"),
            exp_to_next: Field::read(reader, table, "exp_to_next"),
        }
    }
}
