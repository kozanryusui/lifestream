//! Parses attack records and projects their battle action attributes.
//!
//! Kernel and scene owners retain records. Gameplay consumes the projection,
//! which normalizes calculation categories, status controls and sentinels.

use super::types::{
    AdditionalEffectRecord, ConditionMenu, DamageCalculation, ElementFlags, SpecialAttackFlags,
    StatusChange, StatusEffectFlags, TargetFlags,
};
use crate::battle::action::{
    ActionDefinition, AdditionalEffect, Calculation, DamageDefinition, PresentationDefinition,
    StatusDefinition, TargetDefinition,
};

use binrw::{binread, BinRead, BinResult, BinWrite};
use std::io::Cursor;

/// Retains the attack attributes supplied by a kernel or scene record.
#[binread]
#[derive(Debug)]
pub struct Attack {
    /// Record accuracy in percentile units or a level-divisibility divisor.
    accuracy: u8,
    /// Record-selected impact effect.
    impact_effect: u8,
    /// Record-selected recipient hurt reaction.
    target_hurt_action: u8,
    /// Record byte with unknown behavior.
    #[br(temp)]
    unknown_0x3: u8,
    /// Record MP cost in magic points.
    cost: u16,
    /// Record impact sound identifier or 0xffff for no sound.
    impact_sound_id: u16,
    /// Record camera identifier for individual selection or 0xffff to retain selection.
    camera_id_single: u16,
    /// Record camera identifier for group selection or 0xffff to retain selection.
    camera_id_multi: u16,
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

impl Attack {
    /// Parses a record from its 28 raw bytes in the kernel attack layout.
    pub fn from_bytes(bytes: &[u8; 28]) -> BinResult<Self> {
        Self::read_le(&mut Cursor::new(bytes))
    }

    /// Returns the MP cost in magic points.
    pub fn mp_cost(&self) -> u16 {
        self.cost
    }

    /// Returns the action's targeting rules.
    pub fn target_flags(&self) -> &TargetFlags {
        &self.target_flags
    }

    /// Projects calculation, recipient, status and presentation choices for gameplay.
    pub fn action_definition(&self) -> ActionDefinition {
        let calculation = Calculation::from_raw(self.damage_calculation.id);
        let sound = (self.impact_sound_id != u16::MAX).then_some(self.impact_sound_id);
        ActionDefinition {
            action_flags: self.special_flags.raw,
            damage: DamageDefinition {
                accuracy: self.accuracy,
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
                impact: (self.impact_effect != u8::MAX).then_some(self.impact_effect),
                hurt_action: (self.target_hurt_action != u8::MAX)
                    .then_some(self.target_hurt_action),
                cameras: [
                    (self.camera_id_single != u16::MAX).then_some(self.camera_id_single),
                    (self.camera_id_multi != u16::MAX).then_some(self.camera_id_multi),
                ],
                sounds: [sound, sound, sound],
                condition: self.condition_sub_menu.display(),
            },
            mp_cost: self.cost,
        }
    }
}

/// Attack record with every byte, as stored in `KERNEL.BIN` section 1 and in
/// `scene.bin` collections.
///
/// [`Attack`] is the
/// gameplay projection; this record writes back byte for byte.
#[derive(BinRead, BinWrite, Debug, Clone, PartialEq, Eq)]
pub struct AttackRecord {
    /// Accuracy in percent, or a divisor selected by the calculation.
    pub accuracy: u8,
    /// Impact visual ID.
    pub impact_effect: u8,
    /// Hurt action of the target.
    pub hurt_action: u8,
    /// Unused byte; `0xFF` in every stock record.
    pub unused_3: u8,
    /// MP cost in magic points.
    pub mp_cost: u16,
    /// Impact sound ID; `0xFFFF` means no sound.
    pub impact_sound: u16,
    /// Camera ID for a single target.
    pub camera_single: u16,
    /// Camera ID for several targets.
    pub camera_multiple: u16,
    /// Targeting bit mask.
    pub targeting: u8,
    /// Attack visual effect ID.
    pub effect: u8,
    /// Statistic category and damage formula selector.
    pub calculation: u8,
    /// Power, in units that the formula selects.
    pub power: u8,
    /// Menu condition display: HP, MP, status, or `0xFF`.
    pub condition: u8,
    /// Status operation and probability code.
    pub status_operation: u8,
    /// Additional effect selector.
    pub additional_effect: u8,
    /// Additional effect argument.
    pub additional_argument: u8,
    /// Status bit mask.
    pub statuses: u32,
    /// Element bit mask; `0xFFFF` differs from 0.
    pub elements: u16,
    /// Inverted special action flags.
    pub flags: u16,
}
