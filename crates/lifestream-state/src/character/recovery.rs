//! Checked menu-effect writeback owns persistent character changes and resource charges.
//!
//! Callers calculate effects from owned snapshots. Validation precedes every
//! write, and a rejected transaction leaves characters and inventory unchanged.

use crate::{CharacterItemEffect, FF7Memory, ItemSlotIndex};
use lifestream_formats::{
    kernel::kernel1::init::CharacterRecord, CharacterId, CharacterStatusEffects, ItemId,
    ItemInventorySlot, StatusEffect,
};
use std::num::NonZeroU16;

/// Describes a change of a character's condition outside battle.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConditionChange {
    /// Persistent status to add; Sadness and Fury cancel each other.
    pub add_status: Option<StatusEffect>,
    /// Divides the current HP, keeping at least 1 HP; `None` keeps it.
    pub hp_divisor: Option<NonZeroU16>,
    /// Whether the limit gauge empties.
    pub empty_limit_gauge: bool,
    /// Whether HP and MP rise to their maxima; a dead character stays dead.
    pub restore: bool,
    /// Whether the limit gauge of a living character fills.
    pub fill_limit_gauge: bool,
}

/// Describes calculated vitals and an optional item effect guarded by a character snapshot.
pub struct CharacterRecovery {
    /// Optional persistent item effect applied before the transaction commits.
    pub effect: Option<CharacterItemEffect>,
    /// Persistent owner of the expected snapshot and resulting vitals.
    pub character: CharacterId,
    /// Source snapshot that must still equal the authoritative record.
    pub expected: CharacterRecord,
    /// Resulting HP points before resource charges, bounded by the maximum.
    pub hp: u16,
    /// Resulting MP points before resource charges, bounded by the maximum.
    pub mp: u16,
    /// Engine-resolved maximum HP points, at least ten.
    pub maximum_hp: u16,
    /// Engine-resolved maximum MP points, at least ten.
    pub maximum_mp: u16,
}

/// Identifies the resource charged after a validated recovery calculation.
pub enum RecoveryCost {
    /// Consumes an item from a validated inventory position after recovery.
    Item {
        /// Inventory position selected by the caller.
        slot: ItemSlotIndex,
        /// Item identity that must still occupy the selected position.
        expected: ItemId,
    },
    /// Charges the caster once, including when the caster also receives recovery.
    Magic {
        /// Persistent caster identity, present in the recovery updates.
        caster: CharacterId,
        /// MP points required before recovery, even when deduction is exempt.
        points: u16,
        /// Whether the caller permits the character's free-casting rule.
        exempt: bool,
    },
}

impl FF7Memory {
    /// Adds signed amounts to a character's current HP and MP.
    ///
    /// The results stay within `0..=maximum` of the record's stored maxima.
    /// Callers rebuild the maxima first. Returns `false` and changes nothing
    /// for characters without a record.
    pub fn adjust_character_vitals(&mut self, character: &CharacterId, hp: i32, mp: i32) -> bool {
        let Some(record) = self.character_record_mut(character) else {
            return false;
        };
        // The clamp keeps both values within u16, so the casts are lossless.
        record.hp_current =
            (i32::from(record.hp_current) + hp).clamp(0, i32::from(record.hp_max)) as u16;
        record.mp_current =
            (i32::from(record.mp_current) + mp).clamp(0, i32::from(record.mp_max)) as u16;
        true
    }

    /// Changes the condition of a character outside battle.
    ///
    /// Sadness and Fury exclude each other: adding one while the other is
    /// active only removes the other, as in battle. The HP divisor keeps at
    /// least 1 HP. A restore uses the stored maxima. Returns `false` and
    /// changes nothing for characters without a record.
    pub fn change_character_condition(
        &mut self,
        character: &CharacterId,
        change: &ConditionChange,
    ) -> bool {
        let Some(record) = self.character_record_mut(character) else {
            return false;
        };
        if let Some(status) = &change.add_status {
            let opposite = match status {
                StatusEffect::Sadness => Some(StatusEffect::Fury),
                StatusEffect::Fury => Some(StatusEffect::Sadness),
                _ => None,
            };
            match opposite {
                Some(opposite) if record.status_effects.contains(&opposite) => {
                    record.status_effects.remove(&opposite);
                }
                _ => record.status_effects.insert(status),
            }
        }
        if let Some(divisor) = change.hp_divisor {
            record.hp_current = (record.hp_current / divisor.get())
                .max(1)
                .min(record.hp_current);
        }
        if change.empty_limit_gauge {
            record.limit_bar_status = 0;
        }
        if record.hp_current > 0 {
            if change.restore {
                record.hp_current = record.hp_max;
                record.mp_current = record.mp_max;
            }
            if change.fill_limit_gauge {
                record.limit_bar_status = u8::MAX;
            }
        }
        true
    }

    /// Clears the persisted status effects of a character.
    ///
    /// Returns `false` and changes nothing for characters without a record.
    pub fn clear_character_status(&mut self, character: &CharacterId) -> bool {
        let Some(record) = self.character_record_mut(character) else {
            return false;
        };
        record.status_effects = CharacterStatusEffects::default();
        true
    }

    /// Commits calculated recovery, item effects, and cost after validating every snapshot.
    /// Duplicate characters, stale records, invalid vitals, ineffective item
    /// effects, and unaffordable costs return `false` without changing persistent state.
    pub fn apply_recovery(&mut self, updates: Vec<CharacterRecovery>, cost: RecoveryCost) -> bool {
        // Records change in a copy that replaces memory after every check passed.
        let mut staged = self.clone();
        let mut seen = Vec::new();
        for update in &updates {
            let Some(slot) = self.record_slot(&update.character) else {
                return false;
            };
            if seen.contains(&slot)
                || self.character_record(&update.character) != Some(&update.expected)
                || update.maximum_hp < 10
                || update.maximum_mp < 10
                || update.hp > update.maximum_hp
                || update.mp > update.maximum_mp
            {
                return false;
            }
            seen.push(slot);
            let Some(record) = staged.record_at_mut(slot) else {
                return false;
            };
            record.hp_current = update.hp;
            record.mp_current = update.mp;
            record.hp_max = update.maximum_hp;
            record.mp_max = update.maximum_mp;
            if update
                .effect
                .as_ref()
                .is_some_and(|effect| !effect.apply(record))
            {
                return false;
            }
        }
        let mut inventory_update = None;
        match cost {
            RecoveryCost::Item { slot, expected } => {
                let ItemInventorySlot::Occupied(mut stack) = self.item_inventory_slot(&slot) else {
                    return false;
                };
                if stack.item_id != expected || stack.quantity == 0 {
                    return false;
                }
                stack.quantity -= 1;
                inventory_update = Some((
                    slot,
                    if stack.quantity == 0 {
                        ItemInventorySlot::Empty
                    } else {
                        ItemInventorySlot::Occupied(stack)
                    },
                ));
            }
            RecoveryCost::Magic {
                caster,
                points,
                exempt,
            } => {
                let Some(update) = updates.iter().find(|update| update.character == caster) else {
                    return false;
                };
                if update.expected.mp_current.min(update.maximum_mp) < points {
                    return false;
                }
                let Some(record) = staged.character_record_mut(&caster) else {
                    return false;
                };
                if !exempt {
                    let Some(remaining) = record.mp_current.checked_sub(points) else {
                        return false;
                    };
                    record.mp_current = remaining;
                }
            }
        }
        if let Some((slot, value)) = inventory_update {
            staged.set_item_inventory_slot(&slot, value);
        }
        *self = staged;
        true
    }
}
