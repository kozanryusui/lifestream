//! Engine-owned equipment projections live here.
//!
//! Catalog loading converts weapon, armor, and accessory parser records into
//! stable identities, comparison values, effects, eligibility, materia layout,
//! growth data and weapon attack definitions. Menus resolve equipment choices;
//! battle preparation resolves weapon mechanics and presentation choices.

use super::{ItemKind, WeaponModel};

use crate::{EquipmentCategory, EquipmentId};
use lifestream_formats::battle::action::WeaponAttack;
use lifestream_formats::common::text::Character;
use lifestream_formats::kernel::kernel1::{GrowthRate, MateriaSlotType};
use lifestream_formats::{
    AccessoryId, ArmorId, CharacterId, EquipmentEffects, Equipped, ItemId, WeaponId,
};
use std::array;

/// Stores the seven comparison values displayed by Equip.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EquipmentStats {
    /// Weapon attack power in statistic points.
    pub attack: u16,
    /// Weapon hit chance in percentage points.
    pub attack_percent: u16,
    /// Armor physical defense in statistic points.
    pub defense: u16,
    /// Armor physical dodge in percentage points.
    pub defense_percent: u16,
    /// Equip's constant magic-attack preview value.
    pub magic_attack: u16,
    /// Armor magic defense in statistic points.
    pub magic_defense: u16,
    /// Armor magic dodge in percentage points.
    pub magic_defense_percent: u16,
}

/// Stores an equipment-facing catalog entry.
#[derive(Debug, Clone)]
pub struct EquipmentDefinition {
    /// Validated equipment identity.
    pub id: EquipmentId,
    /// Kernel equipment-name character stream.
    pub name: Vec<Character>,
    /// Kernel equipment-description character stream.
    pub description: Vec<Character>,
    /// Values used by the seven-row comparison panel.
    pub comparison: EquipmentStats,
    /// Effects contributed while this equipment is worn.
    pub effects: EquipmentEffects,
    /// Visual selectors supplied by a weapon definition; absent for armor and accessories.
    pub weapon_model: Option<WeaponModel>,
    /// Ordinary attack supplied by a weapon kernel record; absent for armor and accessories.
    pub weapon_attack: Option<WeaponAttack>,
    /// Materia AP growth multiplier category.
    pub growth: GrowthRate,
    /// Eight serialized materia positions for weapons and armor.
    pub materia_slots: Option<[MateriaSlotType; 8]>,
    /// Linked groups of materia slot positions. A support materia applies to
    /// every other materia of its group. Kernel items link slots in pairs.
    pub materia_groups: Vec<Vec<usize>>,
    /// Kernel item that native saves hold in place of an extended item;
    /// [`None`] for kernel items and for extended accessories that leave the
    /// native slot empty.
    pub stand_in: Option<EquipmentId>,
    /// Characters permitted by the kernel equipment mask; Sephiroth also takes
    /// Cloud's armor and accessory permissions.
    pub(super) equippable_by: Vec<CharacterId>,
}

impl EquipmentDefinition {
    /// Builds an equipment projection or returns [`None`] for a normal item.
    pub(super) fn from_item(
        id: &ItemId,
        name: &[Character],
        description: &[Character],
        kind: &ItemKind,
    ) -> Option<Self> {
        let equipment_id = EquipmentId::from_inventory_item(id)?;
        let characters = playable_characters();
        let (comparison, effects, growth, materia_slots, equippable_by) = match kind {
            ItemKind::Weapon(weapon) => (
                EquipmentStats {
                    attack: u16::from(weapon.power()),
                    attack_percent: u16::from(weapon.hit_chance()),
                    ..EquipmentStats::default()
                },
                weapon.effects(),
                *weapon.growth(),
                Some(slot_array(weapon.materia_slots())),
                characters
                    .into_iter()
                    .filter(|character| weapon.can_equip(character))
                    .collect(),
            ),
            ItemKind::Armor(armor) => (
                EquipmentStats {
                    defense: u16::from(armor.physical_defense()),
                    defense_percent: u16::from(armor.physical_dodge()),
                    magic_defense: u16::from(armor.magic_defense()),
                    magic_defense_percent: u16::from(armor.magic_dodge()),
                    ..EquipmentStats::default()
                },
                armor.effects(),
                *armor.growth(),
                Some(slot_array(armor.materia_slots())),
                characters
                    .into_iter()
                    .filter(|character| armor.can_equip(guest_equipment_owner(character)))
                    .collect(),
            ),
            ItemKind::Accessory(accessory) => (
                EquipmentStats::default(),
                accessory.effects(),
                GrowthRate::None,
                None,
                characters
                    .into_iter()
                    .filter(|character| accessory.can_equip(guest_equipment_owner(character)))
                    .collect(),
            ),
            ItemKind::Item(_) => return None,
        };
        let materia_groups = materia_slots.as_ref().map(linked_pairs).unwrap_or_default();
        Some(Self {
            id: equipment_id,
            name: name.to_vec(),
            description: description.to_vec(),
            comparison,
            effects,
            weapon_model: match kind {
                ItemKind::Weapon(weapon) => Some(weapon.model),
                _ => None,
            },
            weapon_attack: match kind {
                ItemKind::Weapon(weapon) => Some(weapon.attack_definition()),
                _ => None,
            },
            growth,
            materia_slots,
            materia_groups,
            stand_in: None,
            equippable_by,
        })
    }

    /// Returns whether the character may equip this definition.
    pub fn can_equip(&self, character: &CharacterId) -> bool {
        self.equippable_by
            .iter()
            .any(|candidate| candidate == character)
    }

    /// Returns this definition's equipment family.
    pub fn category(&self) -> EquipmentCategory {
        self.id.category()
    }

    /// Returns the item for a weapon slot, or [`None`] for other families.
    pub fn as_weapon(&self) -> Option<Equipped<WeaponId>> {
        match (&self.id, &self.stand_in) {
            (EquipmentId::Weapon(id), _) => Some(Equipped::Kernel(id.clone())),
            (
                EquipmentId::Extended {
                    category: EquipmentCategory::Weapon,
                    id,
                },
                stand_in,
            ) => Some(Equipped::Extended {
                id: *id,
                stand_in: match stand_in {
                    Some(EquipmentId::Weapon(stand_in)) => Some(stand_in.clone()),
                    _ => None,
                },
            }),
            _ => None,
        }
    }

    /// Returns the item for an armor slot, or [`None`] for other families.
    pub fn as_armor(&self) -> Option<Equipped<ArmorId>> {
        match (&self.id, &self.stand_in) {
            (EquipmentId::Armor(id), _) => Some(Equipped::Kernel(id.clone())),
            (
                EquipmentId::Extended {
                    category: EquipmentCategory::Armor,
                    id,
                },
                stand_in,
            ) => Some(Equipped::Extended {
                id: *id,
                stand_in: match stand_in {
                    Some(EquipmentId::Armor(stand_in)) => Some(stand_in.clone()),
                    _ => None,
                },
            }),
            _ => None,
        }
    }

    /// Returns the item for an accessory slot, or [`None`] for other families.
    pub fn as_accessory(&self) -> Option<Equipped<AccessoryId>> {
        match (&self.id, &self.stand_in) {
            (EquipmentId::Accessory(id), _) => Some(Equipped::Kernel(id.clone())),
            (
                EquipmentId::Extended {
                    category: EquipmentCategory::Accessory,
                    id,
                },
                stand_in,
            ) => Some(Equipped::Extended {
                id: *id,
                stand_in: match stand_in {
                    Some(EquipmentId::Accessory(stand_in)) => Some(stand_in.clone()),
                    _ => None,
                },
            }),
            _ => None,
        }
    }
}

/// Returns the character whose kernel armor and accessory permissions apply to `character`.
///
/// The kernel lists Sephiroth for the Masamune only. He wears the armor and
/// accessories that Cloud can wear; his weapon stays the Masamune.
fn guest_equipment_owner(character: &CharacterId) -> &CharacterId {
    match character {
        CharacterId::Sephiroth => &CharacterId::Cloud,
        character => character,
    }
}

/// Returns the linked pairs of a kernel slot layout as groups of two positions.
fn linked_pairs(slots: &[MateriaSlotType; 8]) -> Vec<Vec<usize>> {
    (0..8)
        .step_by(2)
        .filter(|start| {
            matches!(
                (slots[*start], slots[*start + 1]),
                (MateriaSlotType::LeftLinked, MateriaSlotType::RightLinked)
                    | (
                        MateriaSlotType::EmptyLeftLinked,
                        MateriaSlotType::EmptyRightLinked
                    )
            )
        })
        .map(|start| vec![start, start + 1])
        .collect()
}

/// Copies the first eight materia positions and pads missing positions with [`MateriaSlotType::None`].
fn slot_array(slots: &[MateriaSlotType]) -> [MateriaSlotType; 8] {
    let mut result = array::from_fn(|_| MateriaSlotType::None);
    for (destination, source) in result.iter_mut().zip(slots) {
        *destination = *source;
    }
    result
}

/// Returns character identities represented by equipment eligibility masks.
fn playable_characters() -> Vec<CharacterId> {
    vec![
        CharacterId::Cloud,
        CharacterId::Barret,
        CharacterId::Tifa,
        CharacterId::Aeris,
        CharacterId::RedXIII,
        CharacterId::Yuffie,
        CharacterId::CaitSith,
        CharacterId::Vincent,
        CharacterId::Cid,
        CharacterId::YoungCloud,
        CharacterId::Sephiroth,
    ]
}
