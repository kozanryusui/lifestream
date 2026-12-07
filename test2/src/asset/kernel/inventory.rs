//! Writes and reads the command, item, weapon, armor, accessory, and materia records with named values.
//!
//! The records use the names of [`crate::asset::named`] and
//! [`crate::asset::battle::action`]. Fields that the generic record macro
//! cannot express are combined:
//!
//! | Key | Native fields |
//! | --- | --- |
//! | `stats` | `stat_ids` and `stat_amounts`: `[{ stat = "magic", amount = 2 }]`; trailing empty slots (`255`, `255`) are left out |
//! | `slots` | Socket codes: `"linked"` (6, 7), `"single"` (5), `"linked_alt"` (2, 3), `"single_alt"` (1), `"none"` (0); trailing empty sockets are left out |
//! | `sounds` | The three 9-bit sound IDs: the byte plus 256 when the matching `sound_flags` bit is set |
//! | `unknown_sound_flag_3` to `unknown_sound_flag_7` | Bits 3 to 7 of `sound_flags` |
//!
//! Bit fields are written as a boolean key per bit, with a prefix per field:
//!
//! | Prefix | Field | `true` means |
//! | --- | --- | --- |
//! | `target_` | Targeting | The targeting bit is set |
//! | `status_` | Statuses of items and materia | The status is in the mask |
//! | `protect_` | Accessory statuses | The accessory protects from the status |
//! | `element_` | Elements | The element is in the mask |
//! | `equip_` | Characters | The character can equip the item |
//! | `action_` | Active-low action flags | The modifier is enabled: the native bit is clear |
//! | `allow_` | Active-low permissions | The use is allowed: the native bit is clear |
//!
//! Command targeting `0xFF` is `inherit_targeting = true`, without `target_` keys.
//!
//! The materia `parameters` name their first byte where the kind gives it a
//! meaning: the support of support materia, the stat of stat materia, and
//! the command of W-command materia.

use crate::asset::battle::action::{
    calculation_text, read_calculation, read_status_operation, status_operation_text,
    ADDITIONAL_EFFECT, CONDITION,
};
use crate::asset::kernel::{note, Field, Record};
use crate::asset::named::{
    Bits, Selector, ACTION_FLAGS, CHARACTERS, ELEMENT, ELEMENTS, PERMISSIONS, STAT, STATUS,
    STATUSES, TARGETING,
};
use crate::asset::names::Names;
use crate::asset::reader::Reader;

use anyhow::{ensure, Result};
use lifestream_formats::kernel::kernel1::raw::{
    AccessoryRecord, ArmorRecord, CommandRecord, ItemRecord, MateriaRecord, WeaponRecord,
};
use std::fmt::Write;
use toml_edit::{Item, Table, Value};

/// Command menu actions; 255 is `"none"`.
pub const COMMAND_ACTION: Selector = Selector {
    names: &[
        (0, "target"),
        (1, "magic"),
        (2, "summon"),
        (3, "item"),
        (4, "abilities"),
        (5, "throw"),
        (6, "limit"),
        (7, "target_reachable"),
        (8, "w_magic"),
        (9, "w_summon"),
        (10, "w_item"),
        (11, "coin"),
        (255, "none"),
    ],
    max: 255,
};

/// Element reductions of armor and accessories; 255 is `"none"`.
pub const ELEMENT_REDUCTION: Selector = Selector {
    names: &[(0, "absorb"), (1, "nullify"), (2, "halve"), (255, "none")],
    max: 255,
};

/// Accessory specials; 255 is `"none"`.
pub const SPECIAL: Selector = Selector {
    names: &[
        (0, "haste"),
        (1, "berserk"),
        (2, "death_sentence"),
        (3, "reflect"),
        (4, "steal_plus"),
        (5, "manipulate_plus"),
        (6, "barriers"),
        (255, "none"),
    ],
    max: 255,
};

/// Materia kinds.
pub const MATERIA_KIND: Selector = Selector {
    names: &[
        (0x00, "independent"),
        (0x08, "master_command"),
        (0x0A, "master_magic"),
        (0x0C, "master_summon"),
        (0x12, "attack_command"),
        (0x16, "command"),
        (0x19, "magic"),
        (0x20, "stat_plus"),
        (0x21, "pre_emptive"),
        (0x25, "support"),
        (0x30, "long_range"),
        (0x33, "w_command"),
        (0x34, "mega_all"),
        (0x35, "support_alt"),
        (0x3B, "summon"),
        (0x40, "exp_plus"),
        (0x41, "reward_plus"),
        (0x57, "enemy_skill"),
        (0xFF, "none"),
    ],
    max: 255,
};

/// First parameter of support materia.
const SUPPORT: Selector = Selector {
    names: &[
        (0x51, "all"),
        (0x54, "command_counter"),
        (0x55, "magic_counter"),
        (0x56, "sneak_attack"),
        (0x57, "final_attack"),
        (0x58, "mp_turbo"),
        (0x59, "mp_absorb"),
        (0x5A, "hp_absorb"),
        (0x5C, "added_cut"),
        (0x5D, "steal_as_well"),
        (0x5E, "elemental"),
        (0x5F, "added_effect"),
        (0x63, "quadra_magic"),
        (0xFF, "none"),
    ],
    max: 255,
};

/// First parameter of stat materia.
const STAT_PLUS: Selector = Selector {
    names: &[
        (2, "magic"),
        (4, "dexterity"),
        (5, "luck"),
        (8, "hp"),
        (9, "mp"),
        (0x0B, "cover"),
    ],
    max: 255,
};

/// First parameter of W-command materia.
const W_COMMAND: Selector = Selector {
    names: &[(0x15, "w_magic"), (0x16, "w_summon"), (0x17, "w_item")],
    max: 255,
};

/// First parameter of independent materia.
const INDEPENDENT: Selector = Selector {
    names: &[(0x0C, "underwater"), (0x62, "hp_mp_swap")],
    max: 255,
};

/// First parameter of reward materia.
const REWARD: Selector = Selector {
    names: &[(0, "gil"), (1, "encounters"), (2, "chocobo_lure")],
    max: 255,
};

/// Socket codes; a linked pair is one entry.
const SOCKETS: [(&str, &[u8]); 5] = [
    ("none", &[0]),
    ("single_alt", &[1]),
    ("linked_alt", &[2, 3]),
    ("single", &[5]),
    ("linked", &[6, 7]),
];

/// Bits 3 to 7 of `sound_flags`, shifted down by 3; they have no known effect.
const UNKNOWN_SOUND_FLAGS: Bits = Bits {
    names: &[
        "unknown_sound_flag_3",
        "unknown_sound_flag_4",
        "unknown_sound_flag_5",
        "unknown_sound_flag_6",
        "unknown_sound_flag_7",
    ],
    width: 5,
};

/// Key prefix of the targeting bits.
const TARGET: &str = "target_";
/// Key prefix of the status bits of items and materia.
const STATUS_BIT: &str = "status_";
/// Key prefix of the statuses that an accessory protects from.
const PROTECT: &str = "protect_";
/// Key prefix of the element bits.
const ELEMENT_BIT: &str = "element_";
/// Key prefix of the characters that can equip an item.
const EQUIP: &str = "equip_";
/// Key prefix of the enabled action modifiers.
const ACTION: &str = "action_";
/// Key prefix of the allowed uses.
const ALLOW: &str = "allow_";

/// Empty stat slot: stat ID and amount.
const EMPTY_STAT: u8 = 0xFF;

/// Returns the selector that names the first materia parameter of a kind, if any.
fn parameter_names(kind: u8) -> Option<&'static Selector> {
    match kind {
        0x25 | 0x35 => Some(&SUPPORT),
        0x20 => Some(&STAT_PLUS),
        0x33 => Some(&W_COMMAND),
        0x00 => Some(&INDEPENDENT),
        0x41 => Some(&REWARD),
        _ => None,
    }
}

/// Writes `key = text` with the camera comment of camera keys.
fn line(out: &mut String, key: &str, text: String, value: Option<u32>) {
    let _ = writeln!(out, "{key} = {text}{}", note(key, value));
}

/// Writes a plain field.
fn field<T: Field>(out: &mut String, key: &str, value: &T) {
    line(out, key, value.text(), value.number());
}

/// Returns the text of the stat list; fails when a used slot follows an empty one.
fn stats_text(ids: &[u8], amounts: &[u8]) -> Result<String> {
    let used = ids
        .iter()
        .zip(amounts)
        .rposition(|(id, amount)| *id != EMPTY_STAT || *amount != EMPTY_STAT)
        .map_or(0, |last| last + 1);
    let entries: Vec<String> = ids
        .iter()
        .zip(amounts)
        .take(used)
        .map(|(id, amount)| {
            format!(
                "{{ stat = {}, amount = {amount} }}",
                STAT.text(u32::from(*id))
            )
        })
        .collect();
    ensure!(
        ids.iter()
            .zip(amounts)
            .skip(used)
            .all(|(id, amount)| *id == EMPTY_STAT && *amount == EMPTY_STAT),
        "the stat slots have a gap"
    );
    Ok(format!("[{}]", entries.join(", ")))
}

/// Returns the stat IDs and amounts of key `stats`, with empty slots after the listed ones.
fn read_stats<const N: usize>(reader: &mut Reader, table: &Table) -> ([u8; N], [u8; N]) {
    let mut ids = [EMPTY_STAT; N];
    let mut amounts = [EMPTY_STAT; N];
    let value = table.get("stats").and_then(Item::as_value);
    match value.and_then(Value::as_array) {
        Some(array) if array.len() <= N => {
            for (index, entry) in array.iter().enumerate() {
                let Some(inline) = entry.as_inline_table() else {
                    reader.value_error(
                        Some(entry),
                        table,
                        "a stat needs `{ stat = name, amount = 0..255 }`",
                    );
                    continue;
                };
                let parts = inline.clone().into_table();
                reader.known_keys(&parts, &["stat", "amount"]);
                if let (Some(id), Some(amount)) = (ids.get_mut(index), amounts.get_mut(index)) {
                    *id = STAT.read(reader, &parts, "stat") as u8;
                    *amount = reader.integer(&parts, "amount", 0, 255) as u8;
                }
            }
        }
        _ => reader.value_error(
            value,
            table,
            format!("`stats` needs up to {N} `{{ stat = name, amount = 0..255 }}` entries"),
        ),
    }
    (ids, amounts)
}

/// Returns the text of the socket list; trailing empty sockets are left out.
fn sockets_text(slots: &[u8; 8]) -> String {
    let used = slots
        .iter()
        .rposition(|code| *code != 0)
        .map_or(0, |last| last + 1);
    let mut entries = Vec::new();
    let mut index = 0;
    while index < used {
        let rest = slots.get(index..used).unwrap_or_default();
        match SOCKETS.iter().find(|(_, codes)| rest.starts_with(codes)) {
            Some((name, codes)) => {
                entries.push(format!("\"{name}\""));
                index += codes.len();
            }
            None => {
                entries.push(rest.first().map_or(0, |code| *code).to_string());
                index += 1;
            }
        }
    }
    format!("[{}]", entries.join(", "))
}

/// Returns the socket codes of key `slots`; integers stand for single codes.
fn read_sockets(reader: &mut Reader, table: &Table) -> [u8; 8] {
    let mut codes = Vec::new();
    let value = table.get("slots").and_then(Item::as_value);
    let mut valid = true;
    match value.and_then(Value::as_array) {
        Some(array) => {
            for entry in array.iter() {
                match (entry.as_str(), entry.as_integer()) {
                    (Some(name), _) => match SOCKETS.iter().find(|(socket, _)| *socket == name) {
                        Some((_, socket)) => codes.extend_from_slice(socket),
                        None => valid = false,
                    },
                    (_, Some(code)) => match u8::try_from(code) {
                        Ok(code) => codes.push(code),
                        Err(_) => valid = false,
                    },
                    _ => valid = false,
                }
            }
        }
        None => valid = false,
    }
    if !valid || codes.len() > 8 {
        reader.value_error(
            value,
            table,
            "`slots` needs up to 8 sockets: `linked`, `single`, `linked_alt`, `single_alt`, `none`, or a code from 0 to 255",
        );
    }
    let mut slots = [0; 8];
    for (slot, code) in slots.iter_mut().zip(codes) {
        *slot = code;
    }
    slots
}

impl Record for CommandRecord {
    const KEYS: &'static [&'static str] = &[
        "action",
        "inherit_targeting",
        "camera_single",
        "camera_multiple",
    ];
    const BITS: &'static [(&'static Bits, &'static str)] = &[(&TARGETING, TARGET)];

    fn render(&self, out: &mut String, _names: &Names) -> Result<()> {
        ensure!(
            self.unused_2 == 0xFFFF,
            "`unused_2` differs from its stock fill"
        );
        line(
            out,
            "action",
            COMMAND_ACTION.text(u32::from(self.action)),
            None,
        );
        // Targeting 0xFF takes the targeting of the weapon or attack.
        let inherit = self.targeting == 0xFF;
        line(out, "inherit_targeting", inherit.to_string(), None);
        if !inherit {
            TARGETING.write(out, TARGET, u32::from(self.targeting));
        }
        field(out, "camera_single", &self.camera_single);
        field(out, "camera_multiple", &self.camera_multiple);
        Ok(())
    }

    fn read(reader: &mut Reader, table: &Table) -> Self {
        let inherit = reader.boolean(table, "inherit_targeting");
        let targeting = match inherit {
            true => {
                for key in TARGETING.keys(TARGET) {
                    if let Some(item) = table.get(&key) {
                        reader.error(
                            Some(item),
                            table,
                            format!("`{key}` needs `inherit_targeting = false`"),
                        );
                    }
                }
                0xFF
            }
            false => TARGETING.read(reader, table, TARGET) as u8,
        };
        Self {
            action: COMMAND_ACTION.read(reader, table, "action") as u8,
            targeting,
            unused_2: 0xFFFF,
            camera_single: Field::read(reader, table, "camera_single"),
            camera_multiple: Field::read(reader, table, "camera_multiple"),
        }
    }
}

impl Record for ItemRecord {
    const KEYS: &'static [&'static str] = &[
        "camera",
        "effect",
        "calculation",
        "power",
        "condition",
        "status_operation",
        "additional_effect",
        "additional_argument",
    ];
    const BITS: &'static [(&'static Bits, &'static str)] = &[
        (&PERMISSIONS, ALLOW),
        (&TARGETING, TARGET),
        (&STATUSES, STATUS_BIT),
        (&ELEMENTS, ELEMENT_BIT),
        (&ACTION_FLAGS, ACTION),
    ];

    fn render(&self, out: &mut String, _names: &Names) -> Result<()> {
        ensure!(
            self.unused_0 == [0xFF; 8],
            "`unused_0` differs from its stock fill"
        );
        field(out, "camera", &self.camera);
        field(out, "effect", &self.effect);
        line(out, "calculation", calculation_text(self.calculation), None);
        field(out, "power", &self.power);
        line(
            out,
            "condition",
            CONDITION.text(u32::from(self.condition)),
            None,
        );
        line(
            out,
            "status_operation",
            status_operation_text(self.status_operation),
            None,
        );
        line(
            out,
            "additional_effect",
            ADDITIONAL_EFFECT.text(u32::from(self.additional_effect)),
            None,
        );
        field(out, "additional_argument", &self.additional_argument);
        PERMISSIONS.write(out, ALLOW, PERMISSIONS.invert(u32::from(self.permissions)));
        TARGETING.write(out, TARGET, u32::from(self.targeting));
        STATUSES.write(out, STATUS_BIT, self.statuses);
        ELEMENTS.write(out, ELEMENT_BIT, u32::from(self.elements));
        ACTION_FLAGS.write(out, ACTION, ACTION_FLAGS.invert(u32::from(self.flags)));
        Ok(())
    }

    fn read(reader: &mut Reader, table: &Table) -> Self {
        Self {
            unused_0: [0xFF; 8],
            camera: Field::read(reader, table, "camera"),
            permissions: PERMISSIONS.invert(PERMISSIONS.read(reader, table, ALLOW)) as u16,
            targeting: TARGETING.read(reader, table, TARGET) as u8,
            effect: Field::read(reader, table, "effect"),
            calculation: read_calculation(reader, table, "calculation"),
            power: Field::read(reader, table, "power"),
            condition: CONDITION.read(reader, table, "condition") as u8,
            status_operation: read_status_operation(reader, table, "status_operation"),
            additional_effect: ADDITIONAL_EFFECT.read(reader, table, "additional_effect") as u8,
            additional_argument: Field::read(reader, table, "additional_argument"),
            statuses: STATUSES.read(reader, table, STATUS_BIT),
            elements: ELEMENTS.read(reader, table, ELEMENT_BIT) as u16,
            flags: ACTION_FLAGS.invert(ACTION_FLAGS.read(reader, table, ACTION)) as u16,
        }
    }
}

impl Record for WeaponRecord {
    const KEYS: &'static [&'static str] = &[
        "effect",
        "calculation",
        "power",
        "status",
        "growth",
        "critical",
        "accuracy",
        "model",
        "camera",
        "stats",
        "slots",
        "sounds",
        "impact_effect",
    ];
    const BITS: &'static [(&'static Bits, &'static str)] = &[
        (&TARGETING, TARGET),
        (&CHARACTERS, EQUIP),
        (&ELEMENTS, ELEMENT_BIT),
        (&UNKNOWN_SOUND_FLAGS, ""),
        (&ACTION_FLAGS, ACTION),
        (&PERMISSIONS, ALLOW),
    ];

    fn render(&self, out: &mut String, _names: &Names) -> Result<()> {
        ensure!(
            self.unused_3 == 0xFF && self.unused_a == 0xFF && self.unused_12 == 0xFFFF,
            "an unused weapon field differs from its stock fill"
        );
        field(out, "effect", &self.effect);
        line(out, "calculation", calculation_text(self.calculation), None);
        field(out, "power", &self.power);
        line(out, "status", STATUS.text(u32::from(self.status)), None);
        field(out, "growth", &self.growth);
        field(out, "critical", &self.critical);
        field(out, "accuracy", &self.accuracy);
        field(out, "model", &self.model);
        field(out, "camera", &self.camera);
        line(
            out,
            "stats",
            stats_text(&self.stat_ids, &self.stat_amounts)?,
            None,
        );
        line(out, "slots", sockets_text(&self.slots), None);
        let sounds: Vec<String> = self
            .sounds
            .iter()
            .enumerate()
            .map(|(index, sound)| {
                let high = u16::from((self.sound_flags >> index) & 1) << 8;
                (u16::from(*sound) | high).to_string()
            })
            .collect();
        line(out, "sounds", format!("[{}]", sounds.join(", ")), None);
        field(out, "impact_effect", &self.impact_effect);
        TARGETING.write(out, TARGET, u32::from(self.targeting));
        CHARACTERS.write(out, EQUIP, u32::from(self.characters));
        ELEMENTS.write(out, ELEMENT_BIT, u32::from(self.elements));
        UNKNOWN_SOUND_FLAGS.write(out, "", u32::from(self.sound_flags >> 3));
        ACTION_FLAGS.write(out, ACTION, ACTION_FLAGS.invert(u32::from(self.flags)));
        PERMISSIONS.write(out, ALLOW, PERMISSIONS.invert(u32::from(self.permissions)));
        Ok(())
    }

    fn read(reader: &mut Reader, table: &Table) -> Self {
        let (stat_ids, stat_amounts) = read_stats::<4>(reader, table);
        let ids: [i64; 3] = reader.integers::<3>(table, "sounds", 0, 511);
        let mut sound_flags = (UNKNOWN_SOUND_FLAGS.read(reader, table, "") << 3) as u8;
        let mut sounds = [0u8; 3];
        for (index, (sound, id)) in sounds.iter_mut().zip(ids).enumerate() {
            *sound = (id & 0xFF) as u8;
            if id > 0xFF {
                sound_flags |= 1 << index;
            }
        }
        Self {
            targeting: TARGETING.read(reader, table, TARGET) as u8,
            effect: Field::read(reader, table, "effect"),
            calculation: read_calculation(reader, table, "calculation"),
            unused_3: 0xFF,
            power: Field::read(reader, table, "power"),
            status: STATUS.read(reader, table, "status") as u8,
            growth: Field::read(reader, table, "growth"),
            critical: Field::read(reader, table, "critical"),
            accuracy: Field::read(reader, table, "accuracy"),
            model: Field::read(reader, table, "model"),
            unused_a: 0xFF,
            sound_flags,
            camera: Field::read(reader, table, "camera"),
            characters: CHARACTERS.read(reader, table, EQUIP) as u16,
            elements: ELEMENTS.read(reader, table, ELEMENT_BIT) as u16,
            unused_12: 0xFFFF,
            stat_ids,
            stat_amounts,
            slots: read_sockets(reader, table),
            sounds,
            impact_effect: Field::read(reader, table, "impact_effect"),
            flags: ACTION_FLAGS.invert(ACTION_FLAGS.read(reader, table, ACTION)) as u16,
            permissions: PERMISSIONS.invert(PERMISSIONS.read(reader, table, ALLOW)) as u16,
        }
    }
}

impl Record for ArmorRecord {
    const KEYS: &'static [&'static str] = &[
        "unused_0",
        "element_reduction",
        "defense",
        "status",
        "unused_8",
        "slots",
        "growth",
        "stats",
    ];
    const BITS: &'static [(&'static Bits, &'static str)] = &[
        (&CHARACTERS, EQUIP),
        (&ELEMENTS, ELEMENT_BIT),
        (&PERMISSIONS, ALLOW),
    ];

    fn render(&self, out: &mut String, _names: &Names) -> Result<()> {
        ensure!(
            self.unused_7 == 0xFF && self.unused_16 == 0xFF00 && self.unused_22 == 0xFFFF,
            "an unused armor field differs from its stock fill"
        );
        field(out, "unused_0", &self.unused_0);
        line(
            out,
            "element_reduction",
            ELEMENT_REDUCTION.text(u32::from(self.element_reduction)),
            None,
        );
        field(out, "defense", &self.defense);
        line(out, "status", STATUS.text(u32::from(self.status)), None);
        field(out, "unused_8", &self.unused_8);
        line(out, "slots", sockets_text(&self.slots), None);
        field(out, "growth", &self.growth);
        line(
            out,
            "stats",
            stats_text(&self.stat_ids, &self.stat_amounts)?,
            None,
        );
        CHARACTERS.write(out, EQUIP, u32::from(self.characters));
        ELEMENTS.write(out, ELEMENT_BIT, u32::from(self.elements));
        PERMISSIONS.write(out, ALLOW, PERMISSIONS.invert(u32::from(self.permissions)));
        Ok(())
    }

    fn read(reader: &mut Reader, table: &Table) -> Self {
        let (stat_ids, stat_amounts) = read_stats::<4>(reader, table);
        Self {
            unused_0: Field::read(reader, table, "unused_0"),
            element_reduction: ELEMENT_REDUCTION.read(reader, table, "element_reduction") as u8,
            defense: Field::read(reader, table, "defense"),
            status: STATUS.read(reader, table, "status") as u8,
            unused_7: 0xFF,
            unused_8: Field::read(reader, table, "unused_8"),
            slots: read_sockets(reader, table),
            growth: Field::read(reader, table, "growth"),
            characters: CHARACTERS.read(reader, table, EQUIP) as u16,
            elements: ELEMENTS.read(reader, table, ELEMENT_BIT) as u16,
            unused_16: 0xFF00,
            stat_ids,
            stat_amounts,
            permissions: PERMISSIONS.invert(PERMISSIONS.read(reader, table, ALLOW)) as u16,
            unused_22: 0xFFFF,
        }
    }
}

impl Record for AccessoryRecord {
    const KEYS: &'static [&'static str] = &["stats", "element_reduction", "special"];
    const BITS: &'static [(&'static Bits, &'static str)] = &[
        (&ELEMENTS, ELEMENT_BIT),
        (&STATUSES, PROTECT),
        (&CHARACTERS, EQUIP),
        (&PERMISSIONS, ALLOW),
    ];

    fn render(&self, out: &mut String, _names: &Names) -> Result<()> {
        line(
            out,
            "stats",
            stats_text(&self.stat_ids, &self.stat_amounts)?,
            None,
        );
        line(
            out,
            "element_reduction",
            ELEMENT_REDUCTION.text(u32::from(self.element_reduction)),
            None,
        );
        line(out, "special", SPECIAL.text(u32::from(self.special)), None);
        ELEMENTS.write(out, ELEMENT_BIT, u32::from(self.elements));
        STATUSES.write(out, PROTECT, self.statuses);
        CHARACTERS.write(out, EQUIP, u32::from(self.characters));
        PERMISSIONS.write(out, ALLOW, PERMISSIONS.invert(u32::from(self.permissions)));
        Ok(())
    }

    fn read(reader: &mut Reader, table: &Table) -> Self {
        let (stat_ids, stat_amounts) = read_stats::<2>(reader, table);
        Self {
            stat_ids,
            stat_amounts,
            element_reduction: ELEMENT_REDUCTION.read(reader, table, "element_reduction") as u8,
            special: SPECIAL.read(reader, table, "special") as u8,
            elements: ELEMENTS.read(reader, table, ELEMENT_BIT) as u16,
            statuses: STATUSES.read(reader, table, PROTECT),
            characters: CHARACTERS.read(reader, table, EQUIP) as u16,
            permissions: PERMISSIONS.invert(PERMISSIONS.read(reader, table, ALLOW)) as u16,
        }
    }
}

/// Added Effect statuses of materia: three bytes, status bits 0 to 23.
const MATERIA_STATUSES: Bits = Bits {
    names: STATUSES.names,
    width: 24,
};

impl Record for MateriaRecord {
    const KEYS: &'static [&'static str] = &[
        "ap_thresholds",
        "stat_preset",
        "element",
        "kind",
        "parameters",
    ];
    const BITS: &'static [(&'static Bits, &'static str)] = &[(&MATERIA_STATUSES, STATUS_BIT)];

    fn render(&self, out: &mut String, _names: &Names) -> Result<()> {
        field(out, "ap_thresholds", &self.ap_thresholds);
        field(out, "stat_preset", &self.stat_preset);
        let [b0, b1, b2] = self.statuses;
        let statuses = u32::from(b0) | u32::from(b1) << 8 | u32::from(b2) << 16;
        line(out, "element", ELEMENT.text(u32::from(self.element)), None);
        line(out, "kind", MATERIA_KIND.text(u32::from(self.kind)), None);
        let mut parameters: Vec<String> = self.parameters.iter().map(u8::to_string).collect();
        if let (Some(names), Some(first)) = (parameter_names(self.kind), parameters.first_mut()) {
            *first = names.text(u32::from(self.parameters[0]));
        }
        line(
            out,
            "parameters",
            format!("[{}]", parameters.join(", ")),
            None,
        );
        MATERIA_STATUSES.write(out, STATUS_BIT, statuses);
        Ok(())
    }

    fn read(reader: &mut Reader, table: &Table) -> Self {
        let kind = MATERIA_KIND.read(reader, table, "kind") as u8;
        let statuses = MATERIA_STATUSES.read(reader, table, STATUS_BIT);
        let mut parameters = [0u8; 6];
        let value = table.get("parameters").and_then(Item::as_value);
        match value.and_then(Value::as_array) {
            Some(array) if array.len() == 6 => {
                for (index, (parameter, entry)) in
                    parameters.iter_mut().zip(array.iter()).enumerate()
                {
                    *parameter = match (index, parameter_names(kind)) {
                        (0, Some(names)) => {
                            names.value(reader, Some(entry), table, "parameters") as u8
                        }
                        _ => match entry
                            .as_integer()
                            .and_then(|number| u8::try_from(number).ok())
                        {
                            Some(number) => number,
                            None => {
                                reader.value_error(
                                    Some(entry),
                                    table,
                                    "`parameters` needs bytes from 0 to 255",
                                );
                                0
                            }
                        },
                    };
                }
            }
            _ => reader.value_error(value, table, "`parameters` needs 6 values"),
        }
        Self {
            ap_thresholds: Field::read(reader, table, "ap_thresholds"),
            stat_preset: Field::read(reader, table, "stat_preset"),
            statuses: [
                (statuses & 0xFF) as u8,
                (statuses >> 8 & 0xFF) as u8,
                (statuses >> 16 & 0xFF) as u8,
            ],
            element: ELEMENT.read(reader, table, "element") as u8,
            kind,
            parameters,
        }
    }
}
