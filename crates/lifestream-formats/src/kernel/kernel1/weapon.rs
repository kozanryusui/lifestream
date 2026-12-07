//! Parses weapon equipment and projects its battle attack attributes.
//!
//! Kernel owners retain equipment records. Equipment projection supplies stat
//! changes and materia layout; attack projection supplies calculation, targeting,
//! status, camera and sound choices used during battle.

use super::equipment_effects::value_changes;
use super::types::{
    ElementFlags, EquipFlags, GrowthRate, MateriaSlotType, RestrictionFlags, SpecialAttackFlags,
    TargetFlags,
};
use crate::battle::action::{
    ActionDefinition, AdditionalEffect, Calculation, DamageDefinition, PresentationDefinition,
    StatusDefinition, TargetDefinition, WeaponAttack,
};
use crate::{CharacterId, EquipmentEffects, Stat, StatusEffect};

use binrw::BinRead;

/// Selects the body variant and weapon mesh of an equipped weapon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponModel {
    /// Body variant, from zero through fifteen; the record's high nibble.
    pub body_variant: u8,
    /// Weapon mesh, from zero through fifteen; the record's low nibble.
    pub mesh: u8,
}

/// Retains weapon attributes and equipment permissions supplied by a kernel record.
#[derive(BinRead, Debug)]
pub struct Weapon {
    /// Record targeting controls consumed by recipient-policy projection.
    target_flags: TargetFlags,
    /// Record visual effect identifier or 0xff for no effect.
    attack_effect_id: u8,
    /// Record accuracy/statistic category and amount formula selector.
    damage_formula_id: u8,
    /// Record attack-stat contribution in points.
    #[br(magic = 0xFFu8)]
    power: u8,
    /// Record status inflicted by ordinary attacks, or none.
    status_effect: StatusEffect,
    /// Record materia AP growth category.
    growth_rate: GrowthRate,
    /// Record critical chance bonus in percentage points.
    crit_chance: u8,
    /// Record hit accuracy in percentage points.
    hit_chance: u8,
    /// Body variant and weapon mesh that the weapon shows.
    #[br(map = |raw: u8| WeaponModel { body_variant: raw >> 4, mesh: raw & 0x0f })]
    pub model: WeaponModel,
    /// Record bits zero through two supply the 0x100 sound-ID bit for hit, critical and miss.
    #[br(magic = 0xFFu8)]
    sound_id_high: u8,
    /// Record camera identifier or 0xffff to retain caller selection.
    camera_id: u16,
    /// Record character-equipment eligibility.
    equippable_by: EquipFlags,
    /// Record elements contributed by weapon attacks.
    attack_element: ElementFlags,
    /// Record statistics receiving the equipment bonuses.
    #[br(magic = 0xFFFFu16)]
    #[br(map = |values: [u8; 4]| values.map(Stat::from_raw))]
    stat_increase_type: [Option<Stat>; 4],
    /// Record bonus values in the units selected by each statistic.
    stat_increase_amount: [u8; 4],
    /// Record materia socket layout in equipment position order.
    materia_slots: [MateriaSlotType; 8],
    /// Record low byte of the hit sound identifier.
    sound_effect_id_hit: u8,
    /// Record low byte of the critical sound identifier.
    sound_effect_id_crit: u8,
    /// Record low byte of the miss sound identifier.
    sound_effect_id_miss: u8,
    /// Record impact visual identifier.
    impact_effect_id: u8,
    /// Record attack modifiers selected by cleared bits.
    action_flags: SpecialAttackFlags,
    /// Record permissions for sale, field use, battle use and Throw.
    pub restrictions: RestrictionFlags,
}

impl Weapon {
    /// Returns the weapon power.
    pub fn power(&self) -> u8 {
        self.power
    }

    /// Returns the weapon hit chance in percentage points.
    pub fn hit_chance(&self) -> u8 {
        self.hit_chance
    }

    /// Returns whether the character is eligible to equip the weapon.
    pub fn can_equip(&self, character: &CharacterId) -> bool {
        self.equippable_by.contains(character)
    }

    /// Returns whether the sellable restriction is present.
    pub fn is_sellable(&self) -> bool {
        self.restrictions.is_sellable()
    }

    /// Returns the materia growth rate.
    pub fn growth(&self) -> &GrowthRate {
        &self.growth_rate
    }

    /// Returns the weapon's materia slots.
    pub fn materia_slots(&self) -> &[MateriaSlotType] {
        &self.materia_slots
    }

    /// Returns the effects contributed while the weapon is equipped.
    pub fn effects(&self) -> EquipmentEffects {
        let inflicted_statuses = match &self.status_effect {
            StatusEffect::None => Vec::new(),
            status => vec![*status],
        };
        EquipmentEffects {
            stat_changes: value_changes(&self.stat_increase_type, &self.stat_increase_amount),
            attack_elements: self.attack_element.iter().cloned().collect(),
            inflicted_statuses,
            ..EquipmentEffects::default()
        }
    }

    /// Projects ordinary weapon attack choices with formula power 0x10.
    pub fn attack_definition(&self) -> WeaponAttack {
        let statuses = match &self.status_effect {
            StatusEffect::None => Vec::new(),
            effect => vec![*effect],
        };
        let camera = (self.camera_id != u16::MAX).then_some(self.camera_id);
        let low_sounds = [
            self.sound_effect_id_hit,
            self.sound_effect_id_crit,
            self.sound_effect_id_miss,
        ];
        let mut sounds = [None, None, None];
        for (index, (destination, low)) in sounds.iter_mut().zip(low_sounds).enumerate() {
            // Each selected high bit contributes 0x100 to its corresponding low-byte ID.
            let high = (u16::from(self.sound_id_high) >> index) & 1;
            *destination = Some(u16::from(low) | (high << 8));
        }
        let calculation = Calculation::from_raw(self.damage_formula_id);
        WeaponAttack {
            action: ActionDefinition {
                action_flags: self.action_flags.raw,
                damage: DamageDefinition {
                    accuracy: self.hit_chance,
                    calculation: calculation.clone(),
                    power: 0x10,
                    elements: self.attack_element.iter().cloned().collect(),
                    modifiers: self.action_flags.flags.clone(),
                },
                targets: TargetDefinition::from(&self.target_flags),
                statuses: StatusDefinition::from_parts(5, &statuses),
                additional: AdditionalEffect::effective(&calculation, (u8::MAX, 0)),
                presentation: PresentationDefinition {
                    effect: (self.attack_effect_id != u8::MAX).then_some(self.attack_effect_id),
                    impact: (self.impact_effect_id != u8::MAX).then_some(self.impact_effect_id),
                    hurt_action: None,
                    cameras: [camera, camera],
                    sounds,
                    condition: None,
                },
                mp_cost: 0,
            },
            critical_bonus: self.crit_chance,
        }
    }
}
