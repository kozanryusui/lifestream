//! Writes and reads the named action fields that attacks, items, and weapons share.
//!
//! | Field | Text |
//! | --- | --- |
//! | `calculation` | `{ category = "magic", formula = "healing" }`: the hit roll category (high nibble) and the formula (low nibble) |
//! | `status_operation` | `{ operation = "add", chance = 20 }`: the operation (bits 6 and 7) and the chance scale (bits 0 to 5) |
//! | `condition` | [`CONDITION`] name |
//! | `additional_effect` | [`ADDITIONAL_EFFECT`] name |
//!
//! Categories 6 and 7 use the extended formulas (`0x10` on), and category
//! `0xA` the weapon modifiers, so the formula names depend on the category.
//! Values without a name stay integers.

use crate::asset::named::Selector;
use crate::asset::reader::Reader;

use toml_edit::{InlineTable, Item, Table, Value};

/// Target window selectors; 255 is `"none"`.
pub const CONDITION: Selector = Selector {
    names: &[(0, "hp"), (1, "mp"), (2, "statuses"), (255, "none")],
    max: 255,
};

/// Additional effect selectors; 255 is `"none"`.
pub const ADDITIONAL_EFFECT: Selector = Selector {
    names: &[
        (0x00, "hit_count"),
        (0x01, "odin"),
        (0x02, "fat_chocobo"),
        (0x03, "transform"),
        (0x04, "back_damage_by_facing"),
        (0x05, "escape"),
        (0x06, "steal_gil"),
        (0x07, "steal_item"),
        (0x08, "toy_box"),
        (0x09, "same_level"),
        (0x0A, "status_count"),
        (0x0B, "low_hp"),
        (0x0C, "dead_allies"),
        (0x0D, "enemy_level"),
        (0x0E, "revive_party"),
        (0x0F, "slots"),
        (0x10, "combine_party"),
        (0x11, "remove_party"),
        (0x12, "remove_escaped"),
        (0x13, "tifa_reels"),
        (0x14, "fill_limits"),
        (0x15, "attack_defense_percent"),
        (0x16, "evade_percent"),
        (0x17, "attack_percent"),
        (0x18, "follow_up_survivors"),
        (0x19, "swap_row"),
        (0x1A, "follow_up_others"),
        (0x1B, "remove_enemy_escaped"),
        (0x1C, "defense_percent"),
        (0x1D, "target_dead"),
        (0x1E, "hp_power"),
        (0x1F, "mp_power"),
        (0x20, "materia_ap_power"),
        (0x21, "kills_power"),
        (0x22, "limit_power"),
        (0x23, "remove_enemy"),
        (0xFF, "none"),
    ],
    max: 255,
};

/// Calculation categories, the high nibble.
const CATEGORY: Selector = Selector {
    names: &[
        (0x0, "unblockable_physical"),
        (0x1, "physical"),
        (0x2, "magic"),
        (0x3, "unblockable_physical_3"),
        (0x4, "unblockable"),
        (0x5, "unblockable_5"),
        (0x6, "physical_extended"),
        (0x7, "magic_extended"),
        (0x8, "level_divisor"),
        (0x9, "manipulate"),
        (0xA, "weapon"),
        (0xB, "physical_no_critical"),
    ],
    max: 15,
};

/// Formulas of the ordinary categories, the low nibble.
const FORMULA: Selector = Selector {
    names: &[
        (0x0, "none"),
        (0x1, "physical"),
        (0x2, "magical"),
        (0x3, "current_percent"),
        (0x4, "max_percent"),
        (0x5, "healing"),
        (0x6, "fixed"),
        (0x7, "defense_fixed"),
        (0x8, "death"),
        (0x9, "throw"),
        (0xA, "split"),
    ],
    max: 15,
};

/// Extended formulas of categories 6 and 7, the low nibble (formula `0x10` plus the nibble).
const EXTENDED_FORMULA: Selector = Selector {
    names: &[
        (0x0, "attacker_hp"),
        (0x1, "attacker_hp_missing"),
        (0x8, "dice"),
        (0x9, "escapes"),
        (0xA, "target_hp_minus_one"),
        (0xB, "play_time"),
        (0xC, "kills"),
        (0xD, "materia_count"),
    ],
    max: 15,
};

/// Weapon modifiers of category `0xA`, the low nibble.
const WEAPON_MODIFIER: Selector = Selector {
    names: &[
        (0x0, "status_count"),
        (0x1, "low_hp"),
        (0x2, "dead_allies"),
        (0x3, "enemy_level"),
        (0x4, "hp_power"),
        (0x5, "mp_power"),
        (0x6, "materia_ap_power"),
        (0x7, "kills_power"),
        (0x8, "limit_power"),
    ],
    max: 15,
};

/// Status operations, bits 6 and 7.
const OPERATION: Selector = Selector {
    names: &[(0, "add"), (1, "remove"), (2, "toggle"), (3, "none")],
    max: 3,
};

/// Chance scale that makes a status operation always succeed, and the stock chance of `"none"`.
const FULL_CHANCE: u8 = 63;

/// Returns the formula names of a category.
fn formulas(category: u8) -> &'static Selector {
    match category {
        0x6 | 0x7 => &EXTENDED_FORMULA,
        0xA => &WEAPON_MODIFIER,
        _ => &FORMULA,
    }
}

/// Returns the TOML text of a calculation byte.
pub fn calculation_text(value: u8) -> String {
    let category = value >> 4;
    format!(
        "{{ category = {}, formula = {} }}",
        CATEGORY.text(u32::from(category)),
        formulas(category).text(u32::from(value & 0x0F))
    )
}

/// Returns the inline table of key `key`, recording an error when it is missing or another type.
fn inline<'a>(
    reader: &mut Reader,
    table: &'a Table,
    key: &str,
    shape: &str,
) -> Option<&'a InlineTable> {
    let value = table.get(key).and_then(Item::as_value);
    let inline = value.and_then(Value::as_inline_table);
    if inline.is_none() {
        reader.value_error(value, table, format!("`{key}` needs `{shape}`"));
    }
    inline
}

/// Returns calculation key `key` of `table`.
pub fn read_calculation(reader: &mut Reader, table: &Table, key: &str) -> u8 {
    let Some(inline) = inline(reader, table, key, "{ category = name, formula = name }") else {
        return 0;
    };
    let parts = inline.clone().into_table();
    reader.known_keys(&parts, &["category", "formula"]);
    let category = CATEGORY.read(reader, &parts, "category") as u8;
    let formula = formulas(category).read(reader, &parts, "formula") as u8;
    (category << 4) | formula
}

/// Returns the TOML text of a status operation byte; `"none"` leaves out the stock chance.
pub fn status_operation_text(value: u8) -> String {
    let operation = value >> 6;
    let chance = value & 0x3F;
    match (operation, chance) {
        (3, FULL_CHANCE) => "{ operation = \"none\" }".to_string(),
        _ => format!(
            "{{ operation = {}, chance = {chance} }}",
            OPERATION.text(u32::from(operation))
        ),
    }
}

/// Returns status operation key `key` of `table`; `"none"` without a chance has chance 63.
pub fn read_status_operation(reader: &mut Reader, table: &Table, key: &str) -> u8 {
    let Some(inline) = inline(reader, table, key, "{ operation = name, chance = 0..63 }") else {
        return 0;
    };
    let parts = inline.clone().into_table();
    reader.known_keys(&parts, &["operation", "chance"]);
    let operation = OPERATION.read(reader, &parts, "operation") as u8;
    let chance = match (operation, parts.contains_key("chance")) {
        (3, false) => i64::from(FULL_CHANCE),
        _ => reader.integer(&parts, "chance", 0, i64::from(FULL_CHANCE)),
    } as u8;
    (operation << 6) | chance
}
