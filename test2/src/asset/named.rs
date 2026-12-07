//! Writes and reads named values: selectors as names and bit fields as a boolean key per bit.
//!
//! Values whose meaning the executable fixes are written as names, so that an
//! editor needs no lookup table. Every value stays expressible:
//!
//! | Form | Text | Value |
//! | --- | --- | --- |
//! | Selector | `"back_attack"`, or an integer without a name | The value of the name |
//! | Bit field, flat | `element_fire = true`, `element_ice = false`, ... | Each key sets or clears its bit |
//! | Bit field, sub-table | `[attack.elements]` with `fire = true`, `ice = false`, ... | Each key sets or clears its bit |
//! | Bit field in a text table | `mirror_x unknown_4` after the fixed fields of a record | Each listed name sets its bit |
//!
//! A [`Selector`] lists the named values; a [`Bits`] table lists the bit
//! names by bit number, where an empty entry has no name and is written
//! `unknown_<n>`. Every bit of a TOML field has a key, and the readers
//! require all of them. Line-based text tables list the names of the set
//! bits instead, because a key per bit on every record would bury the data. Callers write active-low fields through [`Bits::invert`], so
//! that `true` always enables the named behavior.

use crate::asset::kernel::CHARACTERS as CHARACTER_IDENTIFIERS;
use crate::asset::reader::Reader;
use crate::lang::battle_ai::names::STATUS_FLAGS;

use std::fmt::Write;
use toml_edit::{Item, Table, Value};

/// Describes a selector: the named values and the largest value.
pub struct Selector {
    /// Named values; other values up to `max` are written as integers.
    pub names: &'static [(u32, &'static str)],
    /// Largest value of the field.
    pub max: u32,
}

/// Describes a bit field: its width and the bit names.
pub struct Bits {
    /// Bit names by bit number; an empty or missing entry is written `unknown_<n>`.
    pub names: &'static [&'static str],
    /// Number of bits of the field.
    pub width: u32,
}

/// Lists the element names by bit.
pub const ELEMENT_NAMES: [&str; 16] = [
    "fire",
    "ice",
    "lightning",
    "earth",
    "poison",
    "gravity",
    "water",
    "wind",
    "holy",
    "restorative",
    "cut",
    "hit",
    "punch",
    "shoot",
    "shout",
    "hidden",
];

/// Element masks of attacks, items, and equipment.
pub const ELEMENTS: Bits = Bits {
    names: &ELEMENT_NAMES,
    width: 16,
};

/// Status masks.
pub const STATUSES: Bits = Bits {
    names: &STATUS_FLAGS,
    width: 32,
};

/// Equipment character masks.
pub const CHARACTERS: Bits = Bits {
    names: &[
        CHARACTER_IDENTIFIERS[0],
        CHARACTER_IDENTIFIERS[1],
        CHARACTER_IDENTIFIERS[2],
        CHARACTER_IDENTIFIERS[3],
        CHARACTER_IDENTIFIERS[4],
        CHARACTER_IDENTIFIERS[5],
        CHARACTER_IDENTIFIERS[6],
        CHARACTER_IDENTIFIERS[7],
        CHARACTER_IDENTIFIERS[8],
        CHARACTER_IDENTIFIERS[9],
        CHARACTER_IDENTIFIERS[10],
    ],
    width: 16,
};

/// Targeting flags.
pub const TARGETING: Bits = Bits {
    names: &[
        "cursor",
        "start_on_enemies",
        "start_on_group",
        "toggle_group",
        "fixed_side",
        "short_range",
        "all_rows",
        "random",
    ],
    width: 8,
};

/// Action modifiers of the active-low action flags.
pub const ACTION_FLAGS: Bits = Bits {
    names: &[
        "mp",
        "",
        "physical",
        "",
        "drain",
        "drain_hp_mp",
        "",
        "ignore_affinity",
        "dead_only",
        "reflectable",
        "ignore_defense",
        "keep_dead_target",
        "",
        "critical",
    ],
    width: 16,
};

/// Uses of the active-low inventory permissions.
pub const PERMISSIONS: Bits = Bits {
    names: &["sell", "battle", "menu", "throw"],
    width: 16,
};

/// Status bit numbers of weapons and armor; 255 is `"none"`.
pub const STATUS: Selector = Selector {
    names: &[
        (0, STATUS_FLAGS[0]),
        (1, STATUS_FLAGS[1]),
        (2, STATUS_FLAGS[2]),
        (3, STATUS_FLAGS[3]),
        (4, STATUS_FLAGS[4]),
        (5, STATUS_FLAGS[5]),
        (6, STATUS_FLAGS[6]),
        (7, STATUS_FLAGS[7]),
        (8, STATUS_FLAGS[8]),
        (9, STATUS_FLAGS[9]),
        (10, STATUS_FLAGS[10]),
        (11, STATUS_FLAGS[11]),
        (12, STATUS_FLAGS[12]),
        (13, STATUS_FLAGS[13]),
        (14, STATUS_FLAGS[14]),
        (15, STATUS_FLAGS[15]),
        (16, STATUS_FLAGS[16]),
        (17, STATUS_FLAGS[17]),
        (18, STATUS_FLAGS[18]),
        (19, STATUS_FLAGS[19]),
        (20, STATUS_FLAGS[20]),
        (21, STATUS_FLAGS[21]),
        (22, STATUS_FLAGS[22]),
        (23, STATUS_FLAGS[23]),
        (24, STATUS_FLAGS[24]),
        (25, STATUS_FLAGS[25]),
        (26, STATUS_FLAGS[26]),
        (27, STATUS_FLAGS[27]),
        (28, STATUS_FLAGS[28]),
        (29, STATUS_FLAGS[29]),
        (30, STATUS_FLAGS[30]),
        (31, STATUS_FLAGS[31]),
        (255, "none"),
    ],
    max: 255,
};

/// Element indexes of materia; 255 is `"none"`.
pub const ELEMENT: Selector = Selector {
    names: &[
        (0, ELEMENT_NAMES[0]),
        (1, ELEMENT_NAMES[1]),
        (2, ELEMENT_NAMES[2]),
        (3, ELEMENT_NAMES[3]),
        (4, ELEMENT_NAMES[4]),
        (5, ELEMENT_NAMES[5]),
        (6, ELEMENT_NAMES[6]),
        (7, ELEMENT_NAMES[7]),
        (8, ELEMENT_NAMES[8]),
        (9, ELEMENT_NAMES[9]),
        (10, ELEMENT_NAMES[10]),
        (11, ELEMENT_NAMES[11]),
        (12, ELEMENT_NAMES[12]),
        (13, ELEMENT_NAMES[13]),
        (14, ELEMENT_NAMES[14]),
        (15, ELEMENT_NAMES[15]),
        (255, "none"),
    ],
    max: 255,
};

/// Equipment stat IDs; 255 is `"none"`.
pub const STAT: Selector = Selector {
    names: &[
        (0, "strength"),
        (1, "vitality"),
        (2, "magic"),
        (3, "spirit"),
        (4, "dexterity"),
        (5, "luck"),
        (255, "none"),
    ],
    max: 255,
};

/// Character IDs of the party and the save records; 255 is `"empty"`.
pub const CHARACTER: Selector = Selector {
    names: &[
        (0, CHARACTER_IDENTIFIERS[0]),
        (1, CHARACTER_IDENTIFIERS[1]),
        (2, CHARACTER_IDENTIFIERS[2]),
        (3, CHARACTER_IDENTIFIERS[3]),
        (4, CHARACTER_IDENTIFIERS[4]),
        (5, CHARACTER_IDENTIFIERS[5]),
        (6, CHARACTER_IDENTIFIERS[6]),
        (7, CHARACTER_IDENTIFIERS[7]),
        (8, CHARACTER_IDENTIFIERS[8]),
        (9, CHARACTER_IDENTIFIERS[9]),
        (10, CHARACTER_IDENTIFIERS[10]),
        (255, "empty"),
    ],
    max: 255,
};

/// Returns the mask of the field's bits.
fn mask(width: u32) -> u32 {
    match width {
        32 => u32::MAX,
        width => (1 << width) - 1,
    }
}

impl Selector {
    /// Returns the name of a value, or `None` when it has none.
    pub fn name(&self, value: u32) -> Option<&'static str> {
        self.names
            .iter()
            .find(|(named, _)| *named == value)
            .map(|(_, name)| *name)
    }

    /// Returns the TOML text of a value: its quoted name, or the integer when it has none.
    pub fn text(&self, value: u32) -> String {
        match self.name(value) {
            Some(name) => format!("\"{name}\""),
            None => value.to_string(),
        }
    }

    /// Returns the token of a value in a text table: its name, or the integer when it has none.
    pub fn token(&self, value: u32) -> String {
        match self.name(value) {
            Some(name) => name.to_string(),
            None => value.to_string(),
        }
    }

    /// Returns the value of a text table token: a name, or an integer up to `max`.
    pub fn parse(&self, token: &str) -> Option<u32> {
        self.names
            .iter()
            .find(|(_, name)| *name == token)
            .map(|(named, _)| *named)
            .or_else(|| {
                token
                    .parse::<u32>()
                    .ok()
                    .filter(|number| *number <= self.max)
            })
    }

    /// Returns the value of an inline value: a name, or an integer up to `max`.
    pub fn value(
        &self,
        reader: &mut Reader,
        value: Option<&Value>,
        table: &Table,
        key: &str,
    ) -> u32 {
        let found = match value {
            Some(Value::String(text)) => self
                .names
                .iter()
                .find(|(_, name)| *name == text.value())
                .map(|(named, _)| *named),
            Some(Value::Integer(number)) => u32::try_from(*number.value())
                .ok()
                .filter(|number| *number <= self.max),
            _ => None,
        };
        found.unwrap_or_else(|| {
            let names: Vec<String> = self
                .names
                .iter()
                .map(|(_, name)| format!("`{name}`"))
                .collect();
            reader.value_error(
                value,
                table,
                format!(
                    "`{key}` needs {}, or an integer from 0 to {}",
                    names.join(", "),
                    self.max
                ),
            );
            0
        })
    }

    /// Returns key `key` of `table`: a name, or an integer up to `max`.
    pub fn read(&self, reader: &mut Reader, table: &Table, key: &str) -> u32 {
        let value = table.get(key).and_then(Item::as_value);
        self.value(reader, value, table, key)
    }
}

impl Bits {
    /// Returns the name of a bit, or `unknown_<n>` when the table has none.
    fn name(&self, bit: u32) -> String {
        match self.names.get(bit as usize).filter(|name| !name.is_empty()) {
            Some(name) => name.to_string(),
            None => format!("unknown_{bit}"),
        }
    }

    /// Returns the keys of the bits, each `prefix` followed by the bit name, in bit order.
    pub fn keys(&self, prefix: &str) -> Vec<String> {
        (0..self.width)
            .map(|bit| format!("{prefix}{}", self.name(bit)))
            .collect()
    }

    /// Returns the names of the set bits of `value`, for the flag tokens of text tables.
    pub fn set_names(&self, value: u32) -> Vec<String> {
        (0..self.width)
            .filter(|bit| value & (1 << bit) != 0)
            .map(|bit| self.name(bit))
            .collect()
    }

    /// Returns the bit of a flag token, or `None` when the field has no bit of that name.
    pub fn bit(&self, name: &str) -> Option<u32> {
        (0..self.width).find(|bit| self.name(*bit) == name)
    }

    /// Returns `value` with every bit of the field flipped, for active-low fields.
    pub fn invert(&self, value: u32) -> u32 {
        !value & mask(self.width)
    }

    /// Writes a `key = true` or `key = false` line for every bit of `value`.
    pub fn write(&self, out: &mut String, prefix: &str, value: u32) {
        for (bit, key) in (0..self.width).zip(self.keys(prefix)) {
            let _ = writeln!(out, "{key} = {}", value & (1 << bit) != 0);
        }
    }

    /// Writes the sub-table `[header]` with a line for every bit of `value`.
    pub fn write_table(&self, out: &mut String, header: &str, value: u32) {
        let _ = writeln!(out, "\n[{header}]");
        self.write(out, "", value);
    }

    /// Returns the value of the bit keys of `table`; every key is a required boolean.
    pub fn read(&self, reader: &mut Reader, table: &Table, prefix: &str) -> u32 {
        (0..self.width)
            .zip(self.keys(prefix))
            .filter(|(_, key)| reader.boolean(table, key))
            .fold(0, |value, (bit, _)| value | 1 << bit)
    }

    /// Returns the value of sub-table `key` of `table`, which holds a key for every bit.
    pub fn read_table(&self, reader: &mut Reader, table: &Table, key: &str) -> u32 {
        let Some(bits) = reader.optional_table(table, key) else {
            if !table.contains_key(key) {
                reader.error(None, table, format!("`{key}` needs a `[{key}]` table"));
            }
            return 0;
        };
        let keys = self.keys("");
        let known: Vec<&str> = keys.iter().map(String::as_str).collect();
        reader.known_keys(bits, &known);
        self.read(reader, bits, "")
    }
}
