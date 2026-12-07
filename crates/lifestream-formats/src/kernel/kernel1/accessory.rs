//! Accessory section parsing for KERNEL.BIN.
use super::equipment_effects::{elemental_defenses, value_changes};
use super::types::{ElementFlags, EquipFlags, ReductionType, RestrictionFlags, StatusEffectFlags};
use crate::{EquipmentEffects, EquipmentSpecialEffect, Stat};

use binrw::{parser, BinRead, BinResult};

#[derive(BinRead, Debug)]
/// Accessory data record.
pub struct Accessory {
    #[br(map = |values: [u8; 2]| values.map(Stat::from_raw))]
    stat_increase_type: [Option<Stat>; 2],
    stat_increase_amount: [u8; 2],
    reduction_type: ReductionType,
    #[br(parse_with = parse_special_effect)]
    special_effect: Option<EquipmentSpecialEffect>,
    defense_elements: ElementFlags,
    defense_status: StatusEffectFlags,
    equippable_by: EquipFlags,
    pub restrictions: RestrictionFlags,
}

impl Accessory {
    /// Returns whether the character is eligible to equip the accessory.
    pub fn can_equip(&self, character: &crate::CharacterId) -> bool {
        self.equippable_by.contains(character)
    }

    /// Returns whether the sellable restriction is present.
    pub fn is_sellable(&self) -> bool {
        self.restrictions.is_sellable()
    }

    /// Returns the effects contributed while the accessory is equipped.
    pub fn effects(&self) -> EquipmentEffects {
        EquipmentEffects {
            stat_changes: value_changes(&self.stat_increase_type, &self.stat_increase_amount),
            elemental_defenses: elemental_defenses(
                &self.reduction_type,
                self.defense_elements.iter().cloned().collect(),
            ),
            status_immunities: self.defense_status.iter().cloned().collect(),
            special_effects: self.special_effect.iter().cloned().collect(),
            ..EquipmentEffects::default()
        }
    }
}

/// Parses the accessory effect byte into an optional semantic effect.
#[parser(reader)]
fn parse_special_effect() -> BinResult<Option<EquipmentSpecialEffect>> {
    let position = reader.stream_position()?;
    let raw = u8::read_le(reader)?;
    let effect = match raw {
        0 => Some(EquipmentSpecialEffect::Haste),
        1 => Some(EquipmentSpecialEffect::Berserk),
        2 => Some(EquipmentSpecialEffect::CurseRing),
        3 => Some(EquipmentSpecialEffect::Reflect),
        4 => Some(EquipmentSpecialEffect::StealingRateIncrease),
        5 => Some(EquipmentSpecialEffect::ManipulationRateIncrease),
        6 => Some(EquipmentSpecialEffect::Barriers),
        0xFF => None,
        _ => {
            return Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid equipment special effect: {raw:#04x}"),
            });
        }
    };
    Ok(effect)
}
