//! Decompiles and compiles the battle data of `scene.bin`: enemies,
//! formations, collections, and attacks.
//!
//! | Path | Module | Content |
//! | --- | --- | --- |
//! | `battle/enemies/<enemy>/enemy.toml` | [`enemy`] | Enemy record |
//! | `battle/formations/formation<M>/formation.toml` | [`formation`] | Setup, cameras, and actor slots of formation `M` |
//! | `battle/collections/collection<N>.toml` | this module | `[[attack]]` slots of collection `N`, next to its `enemies` |
//! | `battle/attacks.toml` | [`attack`] | Attack records by native ID |
//!
//! [`action`] holds the named action fields that attacks, items, and weapons share.
//!
//! The battle AI language owns the enemy folders, the collection enemy
//! lists, and the AI arenas; this module adds the records around them.
//! Formation `M` belongs to collection `M / 4`.

pub mod action;
pub mod attack;
pub mod enemy;
pub mod formation;

use crate::asset::names::{comment, Names};
use crate::asset::reader::{load, parse, Reader};
use crate::diagnostic::{Code, Diagnostic};
use crate::lang::identifier;
use crate::project::CheckedFile;
use crate::source::SourceFile;
use attack::AttackEntry;

use crate::lang::text::decode_battle;

use anyhow::{anyhow, ensure, Context, Result};
use lifestream_formats::kernel::kernel1::raw::KernelFile;
use lifestream_formats::kernel::kernel1::AttackRecord;
use lifestream_formats::kernel::TextArchive;
use lifestream_formats::scene_file::{CollectionRecord, EnemyRecord};
use std::array::from_fn;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::result;

/// Text table of `kernel2.bin` with the skill names, indexed by attack ID.
const SKILL_NAMES: usize = 9;

/// Returns the position of the terminator of an encoded battle text.
///
/// `0xFF` inside the operands of `EA` to `F1`, `F8`, and `F9` is a value,
/// not a terminator; `EA` to `F0` with operand `FFFF` take the next parameter.
fn terminator(bytes: &[u8]) -> Option<usize> {
    let mut position = 0;
    loop {
        let operands = match *bytes.get(position)? {
            0xFF => return Some(position),
            0xEA..=0xF1 => 2,
            0xF8 | 0xF9 => 1,
            _ => 0,
        };
        position += 1 + operands;
    }
}

/// Returns the encoded bytes of entry `index` of a text table, without its terminator.
pub fn table_entry(table: &[u8], index: usize) -> Option<&[u8]> {
    let word = |at: usize| -> Option<usize> {
        let bytes = table.get(at..at + 2)?;
        Some(usize::from(u16::from_le_bytes([
            *bytes.first()?,
            *bytes.get(1)?,
        ])))
    };
    let start = word(2 * index)?;
    let rest = table.get(start..)?;
    rest.get(..terminator(rest)?)
}

/// Returns an identifier for a battle text name without its window color control.
fn name_identifier(bytes: &[u8]) -> String {
    // Skill names start with the red window control `F8 02`, which is not part of the name.
    let bytes = bytes.strip_prefix(&[0xF8, 0x02]).unwrap_or(bytes);
    decode_battle(bytes)
        .map(|text| identifier(&text))
        .unwrap_or_default()
}

/// Returns the attacks of the scenes and the kernel by native ID, with unique identifiers.
///
/// Fails when two records of the same ID differ, because the source holds
/// one record per ID.
pub fn collect_attacks(
    collections: &[CollectionRecord],
    kernel: &KernelFile,
    texts: &TextArchive,
) -> Result<BTreeMap<u16, AttackEntry>> {
    let mut records: BTreeMap<u16, (AttackRecord, Option<[u8; 32]>)> = BTreeMap::new();
    for (index, record) in kernel.attacks.iter().enumerate() {
        records.insert(u16::try_from(index)?, (record.clone(), None));
    }
    for (number, collection) in collections.iter().enumerate() {
        for ((id, record), name) in collection
            .attack_ids
            .iter()
            .zip(&collection.attacks)
            .zip(&collection.attack_names)
        {
            if *id == 0xFFFF {
                continue;
            }
            let entry = records
                .entry(*id)
                .or_insert_with(|| (record.clone(), Some(*name)));
            ensure!(
                entry.0 == *record,
                "attack {id} of collection {number} differs from another record of the ID"
            );
            match &entry.1 {
                Some(existing) => ensure!(
                    existing == name,
                    "attack {id} of collection {number} has another name"
                ),
                None => entry.1 = Some(*name),
            }
        }
    }
    let skills = texts
        .tables
        .get(SKILL_NAMES)
        .context("kernel2.bin has no skill names")?;
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut attacks = BTreeMap::new();
    for (id, (record, scene_name)) in records {
        let from_scene = scene_name.as_ref().and_then(|field| {
            let end = field
                .iter()
                .position(|byte| *byte == 0xFF)
                .unwrap_or(field.len());
            field.get(..end)
        });
        let mut base = from_scene.map(name_identifier).unwrap_or_default();
        if base.is_empty() {
            base = table_entry(skills, usize::from(id))
                .map(name_identifier)
                .unwrap_or_default();
        }
        if base.is_empty() {
            base = format!("attack{id}");
        }
        let name = match used.contains(&base) {
            true => format!("{base}_{id}"),
            false => base,
        };
        used.insert(name.clone());
        attacks.insert(
            id,
            AttackEntry {
                name,
                record,
                scene_name,
            },
        );
    }
    Ok(attacks)
}

/// Returns the `[[attack]]` slot records of a collection file, with `names` in ID comments.
pub fn render_collection_attacks(collection: &CollectionRecord, names: &Names) -> Result<String> {
    let mut out = String::new();
    for (slot, ((id, record), name)) in collection
        .attack_ids
        .iter()
        .zip(&collection.attacks)
        .zip(&collection.attack_names)
        .enumerate()
    {
        if *id == 0xFFFF {
            let empty = vacant_attack();
            ensure!(
                *record == empty && name.iter().all(|byte| *byte == 0xFF),
                "vacant attack slot {slot} is not all 0xFF"
            );
            continue;
        }
        let _ = write!(
            out,
            "\n[[attack]]\nslot = {slot}\nid = {id}{}\n",
            comment(names.attack(*id))
        );
    }
    Ok(out)
}

/// Returns the attack slots of a collection file: slot and native attack ID.
pub fn read_collection_attacks(source: &SourceFile) -> Result<Vec<(usize, u16)>, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    let mut slots = Vec::new();
    for table in reader.tables(root, "attack") {
        reader.known_keys(table, &["slot", "id"]);
        slots.push((
            reader.integer(table, "slot", 0, 31) as usize,
            reader.integer(table, "id", 0, 0xFFFE) as u16,
        ));
    }
    match reader.finish(source) {
        None => Ok(slots),
        Some(file) => Err(file),
    }
}

/// Returns a vacant attack record: every byte `0xFF`.
pub fn vacant_attack() -> AttackRecord {
    AttackRecord {
        accuracy: 0xFF,
        impact_effect: 0xFF,
        hurt_action: 0xFF,
        unused_3: 0xFF,
        mp_cost: 0xFFFF,
        impact_sound: 0xFFFF,
        camera_single: 0xFFFF,
        camera_multiple: 0xFFFF,
        targeting: 0xFF,
        effect: 0xFF,
        calculation: 0xFF,
        power: 0xFF,
        condition: 0xFF,
        status_operation: 0xFF,
        additional_effect: 0xFF,
        additional_argument: 0xFF,
        statuses: u32::MAX,
        elements: 0xFFFF,
        flags: 0xFFFF,
    }
}

/// Returns an absent enemy record: every byte `0xFF`.
pub fn absent_enemy() -> EnemyRecord {
    EnemyRecord {
        name: [0xFF; 32],
        stats: [0xFF; 8],
        resistance_selectors: [0xFF; 8],
        resistance_rates: [0xFF; 8],
        action_streams: [0xFF; 16],
        action_attacks: [0xFFFF; 16],
        action_cameras: [0xFFFF; 16],
        item_rates: [0xFF; 4],
        item_ids: [0xFFFF; 4],
        manipulate_attacks: [0xFFFF; 3],
        ai_flags: 0xFFFF,
        mp: 0xFFFF,
        ap: 0xFFFF,
        morph_item: 0xFFFF,
        back_damage: 0xFF,
        unused_a3: 0xFF,
        hp: u32::MAX,
        exp: u32::MAX,
        gil: u32::MAX,
        allowed_statuses: u32::MAX,
        unused_b4: u32::MAX,
    }
}

/// Number of inventory IDs: 128 items, 128 weapons, 32 armor, 32 accessories.
const INVENTORY_IDS: u16 = 320;

/// Returns a checked file of `path` with an error for each problem.
fn problem_file(path: &Path, problems: Vec<String>) -> CheckedFile {
    let text = fs::read_to_string(path).unwrap_or_default();
    CheckedFile {
        source: SourceFile::new(path.to_path_buf(), text),
        diagnostics: problems
            .into_iter()
            .map(|message| Diagnostic::error(Code::Name, 0..0, message))
            .collect(),
    }
}

/// Sources of a collection that the battle AI compiler supplies.
pub struct CollectionParts<'a> {
    /// Enemy folders of the collection, in slot order.
    pub enemy_folders: &'a [PathBuf],
    /// Collection file.
    pub collection: &'a SourceFile,
    /// Formation folders of the four formations.
    pub formation_folders: [PathBuf; 4],
    /// Compiled enemy AI arena.
    pub enemy_ai: Vec<u8>,
    /// Compiled formation AI arena.
    pub formation_ai: Vec<u8>,
}

/// Returns the collection record that the source files describe, or the files with problems.
pub fn collection_record(
    parts: CollectionParts,
    attacks: &BTreeMap<u16, AttackEntry>,
) -> Result<result::Result<CollectionRecord, Vec<CheckedFile>>> {
    let mut failed = Vec::new();
    let mut enemy_ids = [0xFFFFu16; 3];
    let mut enemies: [EnemyRecord; 3] = from_fn(|_| absent_enemy());
    for (slot, folder) in parts.enemy_folders.iter().enumerate() {
        match load(folder, "enemy.toml").and_then(|source| enemy::read(&source)) {
            Ok((id, record)) => {
                if let (Some(target_id), Some(target)) =
                    (enemy_ids.get_mut(slot), enemies.get_mut(slot))
                {
                    *target_id = id;
                    *target = record;
                }
            }
            Err(file) => failed.push(file),
        }
    }
    let mut attack_ids = [0xFFFFu16; 32];
    let mut records: [AttackRecord; 32] = from_fn(|_| vacant_attack());
    let mut names = [[0xFFu8; 32]; 32];
    match read_collection_attacks(parts.collection) {
        Ok(slots) => {
            for (slot, id) in slots {
                match attacks.get(&id) {
                    Some(entry) => {
                        attack_ids[slot] = id;
                        records[slot] = entry.record.clone();
                        names[slot] = entry.scene_name.unwrap_or([0xFF; 32]);
                    }
                    None => failed.push(CheckedFile {
                        source: SourceFile::new(parts.collection.path.clone(), parts.collection.text.clone()),
                        diagnostics: vec![Diagnostic::error(
                            Code::Name,
                            0..0,
                            format!("attack slot {slot} uses attack {id}, which `battle/attacks.toml` does not have"),
                        )],
                    }),
                }
            }
        }
        Err(file) => failed.push(file),
    }
    for (folder, enemy) in parts.enemy_folders.iter().zip(&enemies) {
        let attacks_of = enemy
            .action_attacks
            .iter()
            .chain(&enemy.manipulate_attacks)
            .filter(|id| **id != 0xFFFF);
        let mut problems: Vec<String> = attacks_of
            .filter(|id| !attacks.contains_key(id))
            .map(|id| format!("attack {id} is not in `battle/attacks.toml`"))
            .collect();
        for item in enemy.item_ids.iter().chain([&enemy.morph_item]) {
            if *item != 0xFFFF && *item >= INVENTORY_IDS {
                problems.push(format!(
                    "item {item} is no inventory ID; they range from 0 to {}",
                    INVENTORY_IDS - 1
                ));
            }
        }
        if !problems.is_empty() {
            failed.push(problem_file(&folder.join("enemy.toml"), problems));
        }
    }
    let mut setups = Vec::with_capacity(4);
    let mut cameras = Vec::with_capacity(4);
    let mut formations = Vec::with_capacity(4);
    for folder in &parts.formation_folders {
        match load(folder, "formation.toml").and_then(|source| formation::read(&source)) {
            Ok((setup, camera, slots)) => {
                let problems: Vec<String> = slots
                    .iter()
                    .enumerate()
                    .filter(|(_, slot)| {
                        slot.enemy_id != 0xFFFF && !enemy_ids.contains(&slot.enemy_id)
                    })
                    .map(|(index, slot)| {
                        format!(
                            "slot {index} places enemy {}, which the collection does not have",
                            slot.enemy_id
                        )
                    })
                    .collect();
                if !problems.is_empty() {
                    failed.push(problem_file(&folder.join("formation.toml"), problems));
                }
                setups.push(setup);
                cameras.push(camera);
                formations.push(slots);
            }
            Err(file) => failed.push(file),
        }
    }
    if !failed.is_empty() {
        return Ok(Err(failed));
    }
    let formation_ai: [u8; 512] = parts
        .formation_ai
        .try_into()
        .map_err(|_| anyhow!("the formation AI arena does not have 512 bytes"))?;
    let enemy_ai: [u8; 4096] = parts
        .enemy_ai
        .try_into()
        .map_err(|_| anyhow!("the enemy AI arena does not have 4096 bytes"))?;
    Ok(Ok(CollectionRecord {
        enemy_ids,
        unused_6: 0xFFFF,
        setups: setups
            .try_into()
            .map_err(|_| anyhow!("a collection needs four setups"))?,
        cameras: cameras
            .try_into()
            .map_err(|_| anyhow!("a collection needs four camera sets"))?,
        formations: formations
            .try_into()
            .map_err(|_| anyhow!("a collection needs four formations"))?,
        enemies,
        attacks: records,
        attack_ids,
        attack_names: names,
        formation_ai,
        enemy_ai,
    }))
}
