//! Writes and reads `enemy.toml`, the enemy record of a scene enemy.
//!
//! | Key | Value |
//! | --- | --- |
//! | `id` | Native enemy ID, 0 to 369; the battle loads model package `id` of `battle.lgp` |
//! | `name` | Display name, battle text |
//! | `level`, `speed`, `luck`, `evade`, `strength`, `defense`, `magic`, `magic_defense` | Statistics, 0 to 255 |
//! | `resistances` | Up to eight `{ selector, rate }` pairs: selectors 0 to 31 are elements, higher selectors statuses |
//! | `action[]` | Action slots: `slot` (0 to 15), `stream` (actor animation stream), `attack` (native attack ID), optional `camera` |
//! | `item[]` | Item slots: `slot` (0 to 3), `rate` (drop rate; bit 7 selects steal), `item` (native inventory ID) |
//! | `manipulate` | Native attack IDs available through Manipulate, up to three |
//! | `silenced_main_script` | Whether the main script runs while the enemy is silenced |
//! | `mp`, `ap`, `hp`, `exp`, `gil` | Maximum MP, AP reward, maximum HP, EXP and gil rewards |
//! | `morph` | Morph reward inventory ID; absent when the enemy has none |
//! | `back_damage` | Back-damage multiplier in eighths |
//! | `immune_<status>` | A key per status bit; `true` makes the enemy immune to the status |
//!
//! Absent slots have no record. The compiler writes the unused words with
//! their stock fill: `0xFF` name fill and padding bytes, `0xFFFF` for the
//! upper AI flag bits, and `0xFFFFFFFF` for the last word.

use crate::asset::field::models::quoted;
use crate::asset::named::{Selector, ELEMENT_NAMES, STATUSES};
use crate::asset::names::{camera_program, comment, list_comment, Names};
use crate::asset::reader::{parse, Reader};
use crate::lang::text::{decode_battle, encode_battle};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{bail, ensure, Context, Result};
use lifestream_formats::scene_file::EnemyRecord;
use std::fmt::Write;
use toml_edit::{Item, Table, Value};

/// Names of the eight statistics, in record order.
const STATS: [&str; 8] = [
    "level",
    "speed",
    "luck",
    "evade",
    "strength",
    "defense",
    "magic",
    "magic_defense",
];

/// Key prefix of the status immunities.
const IMMUNE_PREFIX: &str = "immune_";

/// Returns the battle text body of a fixed text field, and checks its `0xFF` fill.
pub fn field_text(field: &[u8]) -> Result<String> {
    let end = field
        .iter()
        .position(|byte| *byte == 0xFF)
        .context("the text field has no terminator")?;
    let (text, fill) = field.split_at(end);
    ensure!(
        fill.iter().all(|byte| *byte == 0xFF),
        "the text field has bytes after its terminator"
    );
    decode_battle(text).context("the text has bytes without a source form")
}

/// Returns a fixed text field of `N` bytes for a battle text body.
pub fn text_field<const N: usize>(body: &str) -> Result<[u8; N], String> {
    let span = 0..body.len();
    let bytes = encode_battle(body, &span).map_err(|diagnostics| {
        diagnostics
            .first()
            .map_or_else(String::new, |diagnostic| diagnostic.message.clone())
    })?;
    if bytes.len() >= N {
        return Err(format!(
            "the text has {} bytes; the field holds {}",
            bytes.len(),
            N - 1
        ));
    }
    let mut field = [0xFFu8; N];
    field[..bytes.len()].copy_from_slice(&bytes);
    Ok(field)
}

/// Resistance responses.
const RATE: Selector = Selector {
    names: &[
        (0, "death"),
        (1, "always_hit"),
        (2, "double"),
        (3, "normal"),
        (4, "half"),
        (5, "nullify"),
        (6, "absorb"),
        (7, "full_cure"),
    ],
    max: 0xFE,
};

/// Item slot classes, bits 6 and 7 of the rate byte.
const ITEM_KIND: Selector = Selector {
    names: &[(0, "drop"), (2, "steal")],
    max: 3,
};

/// Returns the text of a resistance: `{ element = name, rate = name }`, `{ status = name, rate = name }`,
/// or `{ selector = n, rate = name }` for selectors without a name.
fn resistance_text(selector: u8, rate: u8) -> String {
    // Bits 5 and up select the domain: 0 elements, 1 statuses.
    let bit = (selector & 31) as usize;
    let target = match (
        selector >> 5,
        ELEMENT_NAMES.get(bit),
        STATUSES.names.get(bit),
    ) {
        (0, Some(name), _) => format!("element = \"{name}\""),
        (1, _, Some(name)) => format!("status = \"{name}\""),
        _ => format!("selector = {selector}"),
    };
    format!("{{ {target}, rate = {} }}", RATE.text(u32::from(rate)))
}

/// Returns the selector and rate of a resistance value.
fn read_resistance(reader: &mut Reader, value: &Value, root: &Table) -> (u8, u8) {
    let Some(pair) = value.as_inline_table() else {
        reader.value_error(
            Some(value),
            root,
            "a resistance needs `{ element = name, rate = name }`, `{ status = name, rate = name }`, or `{ selector = n, rate = name }`",
        );
        return (0xFF, 0xFF);
    };
    let pair = pair.clone().into_table();
    reader.known_keys(&pair, &["element", "status", "selector", "rate"]);
    let rate = RATE.read(reader, &pair, "rate") as u8;
    let name = |key: &str| pair.get(key).and_then(Item::as_str).map(str::to_string);
    let selector = match (
        name("element"),
        name("status"),
        pair.contains_key("selector"),
    ) {
        (Some(element), None, false) => ELEMENT_NAMES.iter().position(|known| *known == element),
        (None, Some(status), false) => STATUSES
            .names
            .iter()
            .position(|known| *known == status)
            .map(|bit| bit + 32),
        (None, None, true) => Some(reader.integer(&pair, "selector", 0, 0xFE) as usize),
        _ => None,
    };
    match selector {
        Some(selector) => (selector as u8, rate),
        None => {
            reader.value_error(
                Some(value),
                root,
                "a resistance needs one known `element`, `status`, or `selector`",
            );
            (0xFF, 0xFF)
        }
    }
}

/// Returns the text of an item rate: `{ kind = name, chance = 0..63 }`.
fn item_rate_text(rate: u8) -> String {
    format!(
        "{{ kind = {}, chance = {} }}",
        ITEM_KIND.text(u32::from(rate >> 6)),
        rate & 0x3F
    )
}

/// Returns the rate byte of key `rate` of an item table.
fn read_item_rate(reader: &mut Reader, table: &Table) -> u8 {
    let value = table.get("rate").and_then(Item::as_value);
    let Some(inline) = value.and_then(Value::as_inline_table) else {
        reader.value_error(
            value,
            table,
            "`rate` needs `{ kind = name, chance = 0..63 }`",
        );
        return 0;
    };
    let parts = inline.clone().into_table();
    reader.known_keys(&parts, &["kind", "chance"]);
    let kind = ITEM_KIND.read(reader, &parts, "kind") as u8;
    let chance = reader.integer(&parts, "chance", 0, 63) as u8;
    (kind << 6) | chance
}

/// Returns the text of `enemy.toml` for an enemy record, with `names` in ID comments.
///
/// Fails when the record does not follow the stock rules, because the source
/// could not rebuild it.
pub fn render(id: u16, enemy: &EnemyRecord, names: &Names) -> Result<String> {
    ensure!(
        enemy.unused_a3 == 0xFF && enemy.unused_b4 == u32::MAX && enemy.ai_flags | 1 == 0xFFFF,
        "an unused enemy word differs from its stock fill"
    );
    let mut out = String::from("schema_version = 1\n");
    let _ = writeln!(out, "id = {id}");
    let _ = writeln!(out, "name = {}", quoted(&field_text(&enemy.name)?));
    for (name, value) in STATS.iter().zip(enemy.stats) {
        let _ = writeln!(out, "{name} = {value}");
    }
    let mut pairs = Vec::new();
    for (selector, rate) in enemy
        .resistance_selectors
        .iter()
        .zip(enemy.resistance_rates)
    {
        match (*selector, rate) {
            (0xFF, 0xFF) => {}
            (selector, rate) if pairs.len() < 8 => pairs.push(resistance_text(selector, rate)),
            _ => bail!("a resistance slot is half absent"),
        }
    }
    let present = pairs.len();
    ensure!(
        enemy.resistance_selectors[present..]
            .iter()
            .all(|value| *value == 0xFF),
        "the resistance slots have a gap"
    );
    let _ = writeln!(out, "resistances = [{}]", pairs.join(", "));
    let manipulate: Vec<u16> = enemy
        .manipulate_attacks
        .iter()
        .take_while(|attack| **attack != 0xFFFF)
        .copied()
        .collect();
    let attacks: Vec<String> = manipulate.iter().map(u16::to_string).collect();
    ensure!(
        enemy.manipulate_attacks[attacks.len()..]
            .iter()
            .all(|value| *value == 0xFFFF),
        "the Manipulate slots have a gap"
    );
    let _ = writeln!(
        out,
        "manipulate = [{}]{}",
        attacks.join(", "),
        list_comment(manipulate.iter().map(|attack| names.attack(*attack)))
    );
    let _ = writeln!(out, "silenced_main_script = {}", enemy.ai_flags & 1 != 0);
    let _ = writeln!(out, "mp = {}", enemy.mp);
    let _ = writeln!(out, "ap = {}", enemy.ap);
    let _ = writeln!(out, "hp = {}", enemy.hp);
    let _ = writeln!(out, "exp = {}", enemy.exp);
    let _ = writeln!(out, "gil = {}", enemy.gil);
    if enemy.morph_item != 0xFFFF {
        let _ = writeln!(
            out,
            "morph = {}{}",
            enemy.morph_item,
            comment(names.item(enemy.morph_item))
        );
    }
    let _ = writeln!(out, "back_damage = {}", enemy.back_damage);
    // The native mask lists the allowed statuses; the source names the immunities.
    STATUSES.write(
        &mut out,
        IMMUNE_PREFIX,
        STATUSES.invert(enemy.allowed_statuses),
    );
    for slot in 0..16 {
        let (stream, attack, camera) = (
            enemy.action_streams[slot],
            enemy.action_attacks[slot],
            enemy.action_cameras[slot],
        );
        match (stream, attack) {
            (0xFF, 0xFFFF) => ensure!(camera == 0xFFFF, "an absent action has a camera"),
            (0xFF, _) | (_, 0xFFFF) => bail!("action slot {slot} is half absent"),
            _ => {
                let _ = write!(
                    out,
                    "\n[[action]]\nslot = {slot}\nstream = {stream}\nattack = {attack}{}\n",
                    comment(names.attack(attack))
                );
                if camera != 0xFFFF {
                    let program = camera_program(u32::from(camera));
                    let _ = writeln!(out, "camera = {camera}{}", comment(program.as_deref()));
                }
            }
        }
    }
    for slot in 0..4 {
        let (rate, item) = (enemy.item_rates[slot], enemy.item_ids[slot]);
        match (rate, item) {
            (0xFF, 0xFFFF) => {}
            _ => {
                let _ = write!(
                    out,
                    "\n[[item]]\nslot = {slot}\nrate = {}\nitem = {item}{}\n",
                    item_rate_text(rate),
                    comment(names.item(item))
                );
            }
        }
    }
    Ok(out)
}

/// Returns the native enemy ID and the enemy record of `enemy.toml`.
pub fn read(source: &SourceFile) -> Result<(u16, EnemyRecord), CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    let mut known = vec![
        "schema_version",
        "id",
        "name",
        "resistances",
        "manipulate",
        "silenced_main_script",
        "mp",
        "ap",
        "hp",
        "exp",
        "gil",
        "morph",
        "back_damage",
        "action",
        "item",
    ];
    known.extend(STATS);
    let immunities = STATUSES.keys(IMMUNE_PREFIX);
    known.extend(immunities.iter().map(String::as_str));
    reader.known_keys(root, &known);
    // Packages 0 to 369 of `battle.lgp` are the enemy models.
    let id = reader.integer(root, "id", 0, 369) as u16;
    let name = reader.string(root, "name");
    let name = match text_field::<32>(&name) {
        Ok(field) => field,
        Err(message) => {
            reader.error(root.get("name"), root, message);
            [0xFF; 32]
        }
    };
    let mut stats = [0u8; 8];
    for (value, key) in stats.iter_mut().zip(STATS) {
        *value = reader.integer(root, key, 0, 255) as u8;
    }
    let mut selectors = [0xFFu8; 8];
    let mut rates = [0xFFu8; 8];
    match root.get("resistances").and_then(|item| item.as_array()) {
        Some(array) if array.len() <= 8 => {
            for (index, value) in array.iter().enumerate() {
                let (selector, rate) = read_resistance(&mut reader, value, root);
                if let (Some(slot), Some(slot_rate)) =
                    (selectors.get_mut(index), rates.get_mut(index))
                {
                    *slot = selector;
                    *slot_rate = rate;
                }
            }
        }
        _ => reader.error(
            root.get("resistances"),
            root,
            "`resistances` needs up to eight pairs",
        ),
    }
    let mut manipulate = [0xFFFFu16; 3];
    match reader.optional_list(root, "manipulate", 0, 0xFFFE) {
        Some(list) if list.len() <= 3 => {
            for (slot, attack) in manipulate.iter_mut().zip(list) {
                *slot = attack as u16;
            }
        }
        Some(_) => reader.error(
            root.get("manipulate"),
            root,
            "`manipulate` holds up to three attacks",
        ),
        None => reader.error(None, root, "an enemy needs `manipulate`"),
    }
    let mut action_streams = [0xFFu8; 16];
    let mut action_attacks = [0xFFFFu16; 16];
    let mut action_cameras = [0xFFFFu16; 16];
    for table in reader.tables(root, "action") {
        reader.known_keys(table, &["slot", "stream", "attack", "camera"]);
        let slot = reader.integer(table, "slot", 0, 15) as usize;
        action_streams[slot] = reader.integer(table, "stream", 0, 254) as u8;
        action_attacks[slot] = reader.integer(table, "attack", 0, 0xFFFE) as u16;
        action_cameras[slot] = reader.optional_integer(table, "camera", 0, 0xFFFE, 0xFFFF) as u16;
    }
    let mut item_rates = [0xFFu8; 4];
    let mut item_ids = [0xFFFFu16; 4];
    for table in reader.tables(root, "item") {
        reader.known_keys(table, &["slot", "rate", "item"]);
        let slot = reader.integer(table, "slot", 0, 3) as usize;
        item_rates[slot] = read_item_rate(&mut reader, table);
        item_ids[slot] = reader.integer(table, "item", 0, 0xFFFF) as u16;
    }
    let silenced = reader.boolean(root, "silenced_main_script");
    let enemy = EnemyRecord {
        name,
        stats,
        resistance_selectors: selectors,
        resistance_rates: rates,
        action_streams,
        action_attacks,
        action_cameras,
        item_rates,
        item_ids,
        manipulate_attacks: manipulate,
        ai_flags: 0xFFFE | u16::from(silenced),
        mp: reader.integer(root, "mp", 0, 0xFFFF) as u16,
        ap: reader.integer(root, "ap", 0, 0xFFFF) as u16,
        morph_item: reader.optional_integer(root, "morph", 0, 0xFFFE, 0xFFFF) as u16,
        back_damage: reader.integer(root, "back_damage", 0, 255) as u8,
        unused_a3: 0xFF,
        hp: reader.integer(root, "hp", 0, i64::from(u32::MAX)) as u32,
        exp: reader.integer(root, "exp", 0, i64::from(u32::MAX)) as u32,
        gil: reader.integer(root, "gil", 0, i64::from(u32::MAX)) as u32,
        allowed_statuses: STATUSES.invert(STATUSES.read(&mut reader, root, IMMUNE_PREFIX)),
        unused_b4: u32::MAX,
    };
    match reader.finish(source) {
        None => Ok((id, enemy)),
        Some(file) => Err(file),
    }
}
