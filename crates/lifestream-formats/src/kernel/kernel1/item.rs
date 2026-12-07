//! Parses item records and projects their battle action attributes.
//!
//! Kernel owners retain records and usage permissions. Gameplay consumes the
//! battle projection separately from field-menu effects.

use super::types::{
    AdditionalEffectRecord, ConditionMenu, DamageCalculation, ElementFlags, RestrictionFlags,
    SpecialAttackFlags, StatusChange, StatusEffectFlags, TargetFlags,
};
use crate::battle::action::{
    ActionDefinition, AdditionalEffect, Calculation, DamageDefinition, PresentationDefinition,
    StatusDefinition, TargetDefinition,
};

use binrw::binread;

/// Retains item attributes and usage permissions supplied by a kernel record.
#[binread]
#[derive(Debug)]
pub struct Item {
    /// Record camera identifier, or 0xffff to retain caller selection.
    #[br(magic = b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF")]
    camera_id: u16,
    /// Record permissions for sale, field use, battle use and Throw.
    pub restrictions: RestrictionFlags,
    /// Record targeting controls consumed by recipient-policy projection.
    target_flags: TargetFlags,
    /// Record visual effect identifier or 0xff for no effect.
    attack_effect_id: u8,
    /// Record calculation category and formula selection.
    damage_calculation: DamageCalculation,
    /// Record power in units selected by the calculation.
    power: u8,
    /// Record menu display category.
    condition_sub_menu: ConditionMenu,
    /// Record status operation and probability controls.
    status_change: StatusChange,
    /// Record additional mechanical effect selector.
    additional_effect: AdditionalEffectRecord,
    /// Record argument interpreted by the additional mechanical effect.
    additional_effect_modifier: u8,
    /// Record-requested combat statuses.
    status_effects: StatusEffectFlags,
    /// Record-requested elements; the complete 0xffff mask denotes no elements.
    elements: ElementFlags,
    /// Record modifiers selected by cleared action flag bits.
    special_flags: SpecialAttackFlags,
}

impl Item {
    /// Returns whether the sellable restriction is present.
    pub fn is_sellable(&self) -> bool {
        self.restrictions.is_sellable()
    }

    /// Projects battle calculation, recipient, status and presentation choices.
    pub fn action_definition(&self) -> ActionDefinition {
        let calculation = Calculation::from_raw(self.damage_calculation.id);
        let camera = (self.camera_id != u16::MAX).then_some(self.camera_id);
        ActionDefinition {
            action_flags: self.special_flags.raw,
            damage: DamageDefinition {
                accuracy: u8::MAX,
                calculation: calculation.clone(),
                power: self.power,
                elements: if self.elements.iter().count() == 16 {
                    Vec::new()
                } else {
                    self.elements.iter().cloned().collect()
                },
                modifiers: self.special_flags.flags.clone(),
            },
            targets: TargetDefinition::from(&self.target_flags),
            statuses: StatusDefinition::from_parts(
                self.status_change.flags,
                &self.status_effects.flags,
            ),
            additional: AdditionalEffect::effective(
                &calculation,
                (self.additional_effect.id, self.additional_effect_modifier),
            ),
            presentation: PresentationDefinition {
                effect: (self.attack_effect_id != u8::MAX).then_some(self.attack_effect_id),
                impact: None,
                hurt_action: None,
                cameras: [camera, camera],
                sounds: [None, None, None],
                condition: self.condition_sub_menu.display(),
            },
            mp_cost: 0,
        }
    }
}
