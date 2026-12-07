//! Loads the extended equipment of `data/equipment.toml` into catalog definitions.
//!
//! Extended equipment is equipment that the game data does not have. Each
//! entry either copies a kernel item of its category (`base`) and changes the
//! listed values, or starts empty. Loading checks every entry and fails with
//! its key; the catalog then holds the entries next to the kernel equipment.

use super::{EquipmentDefinition, EquipmentStats};
use crate::{EquipmentCategory, EquipmentId};
use lifestream_formats::common::text::{Field, Text};
use lifestream_formats::kernel::kernel1::{GrowthRate, MateriaSlotType};
use lifestream_formats::{
    AccessoryId, ArmorId, CharacterId, Element, ElementalDefense, EquipmentEffects, ExtItemId,
    Stat, StatChange, StatusEffect, WeaponId,
};

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

/// Extended equipment data in the crate's data folder.
const EQUIPMENT_FILE: &str = include_str!("../../data/equipment.toml");

/// First extended item id of extended equipment; an entry's id is added to it.
///
/// Randomizer key items use their item ids (below `0x0100_0000`) and battle
/// checks start at `0x0100_0000`.
pub const EXTENDED_EQUIPMENT_BASE: u32 = 0x0200_0000;

/// Lists the entries of the data file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    equipment: Vec<Entry>,
}

/// Describes an extended equipment entry as written in the data file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    key: String,
    id: u32,
    category: String,
    base: Option<u8>,
    stand_in: Option<u8>,
    name: String,
    description: String,
    equip: Option<Vec<String>>,
    defense: Option<u16>,
    magic_defense: Option<u16>,
    defense_percent: Option<u16>,
    magic_defense_percent: Option<u16>,
    #[serde(default)]
    stats: BTreeMap<String, i16>,
    #[serde(default)]
    status_immunities: Vec<String>,
    #[serde(default)]
    nullify: Vec<Element>,
    materia_groups: Option<Vec<Vec<usize>>>,
    growth: Option<String>,
}

/// Holds an extended equipment definition with its data file key.
pub struct ExtendedEquipment {
    /// Stable name of the entry, such as `black_materia`.
    pub key: String,
    /// Catalog definition of the entry.
    pub definition: EquipmentDefinition,
}

/// Loads the extended equipment of the data file.
///
/// `kernel` returns the kernel definition of an equipment identity; entries
/// with a `base` copy it.
pub(super) fn load<'a>(
    kernel: impl Fn(&EquipmentId) -> Option<&'a EquipmentDefinition>,
) -> Result<Vec<ExtendedEquipment>> {
    let file: File = toml_edit::de::from_str(EQUIPMENT_FILE).context("extended equipment file")?;
    let mut loaded: Vec<ExtendedEquipment> = Vec::with_capacity(file.equipment.len());
    for entry in &file.equipment {
        let definition = definition(entry, &kernel)
            .with_context(|| format!("extended equipment {}", entry.key))?;
        ensure!(
            loaded
                .iter()
                .all(|other| other.key != entry.key && other.definition.id != definition.id),
            "extended equipment {} repeats a key or an id",
            entry.key
        );
        loaded.push(ExtendedEquipment {
            key: entry.key.clone(),
            definition,
        });
    }
    Ok(loaded)
}

/// Builds the catalog definition of a data file entry.
fn definition<'a>(
    entry: &Entry,
    kernel: &impl Fn(&EquipmentId) -> Option<&'a EquipmentDefinition>,
) -> Result<EquipmentDefinition> {
    let category = match entry.category.as_str() {
        "weapon" => EquipmentCategory::Weapon,
        "armor" => EquipmentCategory::Armor,
        "accessory" => EquipmentCategory::Accessory,
        other => bail!("unknown category {other}"),
    };
    let id = EquipmentId::Extended {
        category,
        id: ExtItemId(
            EXTENDED_EQUIPMENT_BASE
                .checked_add(entry.id)
                .context("id is too large")?,
        ),
    };
    let mut definition = match entry.base {
        Some(raw) => {
            let base = kernel_item(category, raw)?;
            kernel(&base)
                .context("base item has no kernel definition")?
                .clone()
        }
        None => EquipmentDefinition {
            id: id.clone(),
            name: Vec::new(),
            description: Vec::new(),
            comparison: EquipmentStats::default(),
            effects: EquipmentEffects::default(),
            weapon_model: None,
            weapon_attack: None,
            growth: GrowthRate::None,
            materia_slots: None,
            materia_groups: Vec::new(),
            stand_in: None,
            equippable_by: Vec::new(),
        },
    };
    definition.id = id;
    definition.name = Text::<Field>::from_str_lossy(&entry.name).text;
    definition.description = Text::<Field>::from_str_lossy(&entry.description).text;
    definition.stand_in = entry
        .stand_in
        .map(|raw| kernel_item(category, raw))
        .transpose()?;
    ensure!(
        definition.stand_in.is_some() || category == EquipmentCategory::Accessory,
        "a weapon or armor needs a stand-in"
    );
    ensure!(
        category != EquipmentCategory::Weapon || definition.weapon_attack.is_some(),
        "a weapon needs a base weapon for its attack"
    );
    if let Some(equip) = &entry.equip {
        definition.equippable_by = equip
            .iter()
            .map(|name| character(name))
            .collect::<Result<_>>()?;
    }
    let comparison = &mut definition.comparison;
    for (value, target) in [
        (entry.defense, &mut comparison.defense),
        (entry.magic_defense, &mut comparison.magic_defense),
        (entry.defense_percent, &mut comparison.defense_percent),
        (
            entry.magic_defense_percent,
            &mut comparison.magic_defense_percent,
        ),
    ] {
        if let Some(value) = value {
            *target = value;
        }
    }
    for (name, amount) in &entry.stats {
        definition.effects.stat_changes.push(StatChange::Value {
            stat: stat(name)?,
            amount: *amount,
        });
    }
    for name in &entry.status_immunities {
        definition.effects.status_immunities.push(status(name)?);
    }
    if !entry.nullify.is_empty() {
        definition
            .effects
            .elemental_defenses
            .push(ElementalDefense::Nullify {
                elements: entry.nullify.clone(),
            });
    }
    if let Some(growth) = &entry.growth {
        definition.growth = match growth.as_str() {
            "none" => GrowthRate::None,
            "normal" => GrowthRate::Normal,
            "double" => GrowthRate::Double,
            "triple" => GrowthRate::Triple,
            "quadruple" => GrowthRate::Quadruple,
            other => bail!("unknown materia growth {other}"),
        };
    }
    if let Some(groups) = &entry.materia_groups {
        let slots = definition
            .materia_slots
            .as_ref()
            .context("materia groups need materia slots")?;
        for group in groups {
            ensure!(group.len() >= 2, "a materia group needs two slots");
            for position in group {
                ensure!(
                    slots
                        .get(*position)
                        .is_some_and(|slot| *slot != MateriaSlotType::None),
                    "materia group position {position} has no slot"
                );
            }
        }
        definition.materia_groups = groups.clone();
    }
    Ok(definition)
}

/// Returns the kernel item of a category with a raw table index.
fn kernel_item(category: EquipmentCategory, raw: u8) -> Result<EquipmentId> {
    let id = match category {
        EquipmentCategory::Weapon => WeaponId::new(raw).map(EquipmentId::Weapon),
        EquipmentCategory::Armor => ArmorId::new(raw).map(EquipmentId::Armor),
        EquipmentCategory::Accessory => AccessoryId::new(raw).map(EquipmentId::Accessory),
    };
    id.with_context(|| format!("kernel item {raw} is out of range"))
}

/// Returns the character with a data file name.
fn character(name: &str) -> Result<CharacterId> {
    Ok(match name {
        "cloud" => CharacterId::Cloud,
        "barret" => CharacterId::Barret,
        "tifa" => CharacterId::Tifa,
        "aerith" => CharacterId::Aeris,
        "red_xiii" => CharacterId::RedXIII,
        "yuffie" => CharacterId::Yuffie,
        "cait_sith" => CharacterId::CaitSith,
        "vincent" => CharacterId::Vincent,
        "cid" => CharacterId::Cid,
        "sephiroth" => CharacterId::Sephiroth,
        other => bail!("unknown character {other}"),
    })
}

/// Returns the stat with a data file name.
fn stat(name: &str) -> Result<Stat> {
    Ok(match name {
        "strength" => Stat::Strength,
        "vitality" => Stat::Vitality,
        "magic" => Stat::Magic,
        "spirit" => Stat::Spirit,
        "dexterity" => Stat::Dexterity,
        "luck" => Stat::Luck,
        other => bail!("unknown stat {other}"),
    })
}

/// Returns the status with a data file name.
fn status(name: &str) -> Result<StatusEffect> {
    Ok(match name {
        "death" => StatusEffect::Death,
        "sleep" => StatusEffect::Sleep,
        "poison" => StatusEffect::Poison,
        "sadness" => StatusEffect::Sadness,
        "fury" => StatusEffect::Fury,
        "confusion" => StatusEffect::Confusion,
        "silence" => StatusEffect::Silence,
        "slow" => StatusEffect::Slow,
        "stop" => StatusEffect::Stop,
        "frog" => StatusEffect::Frog,
        "small" => StatusEffect::Small,
        "slow_numb" => StatusEffect::Numb,
        "petrify" => StatusEffect::Petrify,
        "death_sentence" => StatusEffect::DeathSentence,
        "berserk" => StatusEffect::Berserk,
        "paralysis" => StatusEffect::Paralysis,
        "darkness" => StatusEffect::Darkness,
        other => bail!("unknown status {other}"),
    })
}
