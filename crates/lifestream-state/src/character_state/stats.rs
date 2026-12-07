//! Equipment and materia statistic calculation lives here.
//!
//! Reads and explicit HP/MP commits use these formulas. Cached maxima in the
//! save do not override values resolved from base statistics and the loadout.

use super::CharacterStats;
use crate::catalog::{
    CharacterMateriaEffect, EquipmentDefinition, ItemCatalog, MateriaLevelEffect,
};

use crate::CharacterDerivedVitals;
use lifestream_formats::{
    kernel::kernel1::init::CharacterRecord, EquipmentSpecialEffect, Stat, StatChange,
};
use std::mem;

/// Resolves effective combat statistics from a validated equipment loadout.
pub(super) fn resolve(
    record: &CharacterRecord,
    catalog: &ItemCatalog,
    equipment: &[&EquipmentDefinition],
) -> CharacterStats {
    let curse = equipment.iter().any(|item| {
        item.effects
            .special_effects
            .contains(&EquipmentSpecialEffect::CurseRing)
    });
    let attribute = |stat: Stat, base: u8, bonus: u8| {
        let mut value = i32::from(base) + i32::from(bonus);
        for change in equipment.iter().flat_map(|item| &item.effects.stat_changes) {
            if let StatChange::Value {
                stat: changed,
                amount,
            } = change
            {
                if changed == &stat {
                    value += i32::from(*amount);
                }
            }
        }
        if curse {
            value += if stat == Stat::Luck { 10 } else { 15 };
        }
        modified(value.clamp(0, 255), &stat, record, catalog, 255)
    };
    let strength = attribute(Stat::Strength, record.strength, record.strength_bonus);
    let vitality = attribute(Stat::Vitality, record.vitality, record.vitality_bonus);
    let magic = attribute(Stat::Magic, record.magic, record.magic_bonus);
    let spirit = attribute(Stat::Spirit, record.spirit, record.spirit_bonus);
    let dexterity = attribute(Stat::Dexterity, record.dexterity, record.dexterity_bonus);
    let weapon = equipment.first().map(|item| &item.comparison);
    let armor = equipment.get(1).map(|item| &item.comparison);
    let attack = weapon.map_or(0, |item| {
        modified(i32::from(item.attack), &Stat::Attack, record, catalog, 255)
    });
    let defense = armor.map_or(0, |item| {
        modified(
            i32::from(item.defense),
            &Stat::Defense,
            record,
            catalog,
            255,
        )
    });
    CharacterStats {
        strength,
        vitality,
        magic,
        spirit,
        dexterity,
        luck: attribute(Stat::Luck, record.luck, record.luck_bonus),
        attack: (strength + attack).min(255),
        attack_percent: weapon.map_or(0, |item| item.attack_percent),
        defense: (vitality + defense).min(255),
        defense_percent: dexterity / 4 + armor.map_or(0, |item| item.defense_percent),
        magic_attack: magic,
        // The PC original leaves the armor magic defense out of the combat
        // statistic, so armor MDef only changed the Equip comparison; it
        // counts here, as Defense counts the armor defense.
        magic_defense: (spirit + armor.map_or(0, |item| item.magic_defense)).min(255),
        magic_defense_percent: armor.map_or(0, |item| item.magic_defense_percent),
    }
}

/// Calculates HP/MP maxima for reads and explicit persistent transactions.
///
/// Percentage totals are capped at 100 before signed integer division. HP/MP
/// exchange runs after the 9999/999 caps and both results have a minimum of 10.
pub fn character_derived_vitals(
    catalog: &ItemCatalog,
    record: &CharacterRecord,
) -> CharacterDerivedVitals {
    let mut hp = modified(
        i32::from(record.hp_base),
        &Stat::MaxHp,
        record,
        catalog,
        9999,
    );
    let mut mp = modified(
        i32::from(record.mp_base),
        &Stat::MaxMp,
        record,
        catalog,
        999,
    );
    let swap = record
        .materia_weapon
        .iter()
        .chain(&record.materia_armor)
        .flatten()
        .any(|instance| {
            catalog.materia(instance.id()).is_some_and(|definition| {
                definition.learned_effects(instance).any(|effect| {
                    matches!(
                        effect,
                        MateriaLevelEffect::Character(CharacterMateriaEffect::HpMpSwap)
                    )
                })
            })
        });
    if swap {
        mem::swap(&mut hp, &mut mp);
    }
    CharacterDerivedVitals {
        maximum_hp: hp.max(10),
        maximum_mp: mp.max(10),
    }
}

/// Applies flat materia changes and the current level's percentage contribution.
fn modified(
    base: i32,
    stat: &Stat,
    record: &CharacterRecord,
    catalog: &ItemCatalog,
    maximum: i32,
) -> u16 {
    let mut flat = 0;
    let mut percent = 0;
    for instance in record
        .materia_weapon
        .iter()
        .chain(&record.materia_armor)
        .flatten()
    {
        let Some(definition) = catalog.materia(instance.id()) else {
            continue;
        };
        let level = definition
            .learned_effects(instance)
            .filter_map(|effect| match effect {
                MateriaLevelEffect::Stat(change) => Some(change),
                _ => None,
            })
            .last();
        for change in definition.stat_changes.iter().chain(level) {
            match change {
                StatChange::Value {
                    stat: changed,
                    amount,
                } if changed == stat => flat += i32::from(*amount),
                StatChange::Percentage {
                    stat: changed,
                    percentage,
                } if changed == stat => percent += i32::from(*percentage),
                _ => {}
            }
        }
    }
    let base = i64::from(base);
    (base + base * i64::from(percent.min(100)) / 100 + i64::from(flat)).clamp(0, i64::from(maximum))
        as u16
}
