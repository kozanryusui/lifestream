//! Armor section parsing for KERNEL.BIN.
use super::equipment_effects::{elemental_defenses, value_changes};
use super::types::{
    ElementFlags, EquipFlags, GrowthRate, MateriaSlotType, ReductionType, RestrictionFlags,
};

use crate::{EquipmentEffects, Stat, StatusEffect};
use binrw::binread;

#[binread]
#[derive(Debug)]
/// Armor data record.
pub struct Armor {
    #[br(temp)]
    unknown_0x0: u8,
    reduction_type: ReductionType,
    defense_physical: u8,
    defense_magic: u8,
    dodge_physical: u8,
    dodge_magic: u8,
    defense_status: StatusEffect,
    #[br(temp)]
    unknown_0x7: u16,
    materia_slots: [MateriaSlotType; 8],
    materia_growth_rate: GrowthRate,
    equippable_by: EquipFlags,
    defense_element: ElementFlags,
    #[br(magic = 0xFF00u16)]
    #[br(map = |values: [u8; 4]| values.map(Stat::from_raw))]
    stat_increase_type: [Option<Stat>; 4],
    stat_increase_amount: [u8; 4],
    pub restrictions: RestrictionFlags,
    #[br(magic = 0xFFFFu16)]
    _unknown_0x22: (),
}

impl Armor {
    /// Returns the physical defense.
    pub fn physical_defense(&self) -> u8 {
        self.defense_physical
    }

    /// Returns the armor magic defense in statistic points.
    pub fn magic_defense(&self) -> u8 {
        self.defense_magic
    }

    /// Returns the armor physical dodge chance in percentage points.
    pub fn physical_dodge(&self) -> u8 {
        self.dodge_physical
    }

    /// Returns the armor magic dodge chance in percentage points.
    pub fn magic_dodge(&self) -> u8 {
        self.dodge_magic
    }

    /// Returns whether the character is eligible to equip the armor.
    pub fn can_equip(&self, character: &crate::CharacterId) -> bool {
        self.equippable_by.contains(character)
    }

    /// Returns whether the sellable restriction is present.
    pub fn is_sellable(&self) -> bool {
        self.restrictions.is_sellable()
    }

    /// Returns the materia growth rate.
    pub fn growth(&self) -> &GrowthRate {
        &self.materia_growth_rate
    }

    /// Returns the armor's materia slots.
    pub fn materia_slots(&self) -> &[MateriaSlotType] {
        &self.materia_slots
    }

    /// Returns the effects contributed while the armor is equipped.
    pub fn effects(&self) -> EquipmentEffects {
        let status_immunities = match &self.defense_status {
            StatusEffect::None => Vec::new(),
            status => vec![*status],
        };
        EquipmentEffects {
            stat_changes: value_changes(&self.stat_increase_type, &self.stat_increase_amount),
            elemental_defenses: elemental_defenses(
                &self.reduction_type,
                self.defense_element.iter().cloned().collect(),
            ),
            status_immunities,
            ..EquipmentEffects::default()
        }
    }
}
