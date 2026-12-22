//! Commits settled battle character state and inventory to persistent memory.
//!
//! Battle hosts calculate party updates and retain the entry inventory snapshot.
//! Memory checks every snapshot and bound before publishing character records,
//! item stock and the source-facing result together.

use crate::{BankId, BattleResult, CharacterDerivedVitals, FF7Memory, ItemSlotIndex};
use lifestream_formats::{
    kernel::kernel1::init::CharacterRecord, kernel::kernel1::LimitThresholds, CharacterId,
    CharacterRow, CharacterStatusEffects, EnemySkillSet, ItemInventorySlot, MateriaInstance,
    ITEM_SLOT_COUNT, ITEM_STACK_LIMIT,
};

/// Byte address of the saved 16-bit battle count in field bank 1.
const BATTLE_COUNT: u8 = 0x18;

/// Byte address of the saved 16-bit battle outcome count in field bank 1.
const BATTLE_ESCAPE_COUNT: u8 = 0x1a;

/// Byte address of the saved battle display flags in field bank 1.
const BATTLE_DISPLAY_FLAGS: u8 = 0x7a;

/// Bit of [`BATTLE_DISPLAY_FLAGS`] that shows target labels above targetable enemies.
const TARGET_LABELS: u8 = 0x40;

/// Bit of [`BATTLE_DISPLAY_FLAGS`] that reports Underwater materia in the active party.
///
/// World script `wm2` tests it (world bit `0x3d7`) to start the Emerald Weapon
/// battle without its time limit.
const UNDERWATER_PARTY: u8 = 0x80;

/// Supplies settled party state guarded by the persistent character snapshot.
pub struct BattleCharacterUpdate {
    /// Persistent character identity selecting the destination record.
    pub character: CharacterId,
    /// Source record that must still equal memory when the batch commits.
    pub expected: CharacterRecord,
    /// Current HP points, bounded by the supplied derived maximum.
    pub hp: u16,
    /// Current MP points, bounded by the supplied derived maximum.
    pub mp: u16,
    /// Equipment-derived HP/MP maxima in points, each at least ten.
    pub maximum: CharacterDerivedVitals,
    /// Host-selected persistent statuses; ordinary ending supplies Sadness and Fury.
    pub statuses: CharacterStatusEffects,
    /// Settled Limit gauge units, bounded by the byte domain from zero through 255.
    pub limit: u8,
    /// Settled front/back row supplied by the battle host.
    pub row: CharacterRow,
    /// Enemy Skills learned during battle; every equipped Enemy Skill materia gains them.
    pub enemy_skills: EnemySkillSet,
    /// Enemies the character killed during battle, added to its saved kill total.
    pub kills: u16,
    /// Limit attacks the character used during battle, added to its selected level's use total.
    pub limit_uses: u16,
    /// Kill and use totals that unlock Limit attacks; absent for characters without Limit learning.
    pub limit_thresholds: Option<LimitThresholds>,
}

/// Supplies settled item stock guarded by the inventory captured at battle entry.
pub struct BattleInventoryUpdate {
    /// Entry-time item slots in persistent position order, with exactly [`ITEM_SLOT_COUNT`] entries.
    pub expected: Vec<ItemInventorySlot>,
    /// Settled slots in persistent position order, with exactly [`ITEM_SLOT_COUNT`] entries.
    /// Occupied quantities range from 1 through [`ITEM_STACK_LIMIT`].
    pub slots: Vec<ItemInventorySlot>,
}

impl FF7Memory {
    /// Reads the saved count of field and world battles; it wraps at 16 bits.
    pub fn battle_count(&self) -> u16 {
        self.read_u16(&BankId::Bank1U16, u16::from(BATTLE_COUNT))
    }

    /// Reads the saved escape/removal outcome count used by Chocobuckle.
    pub fn battle_escape_count(&self) -> u16 {
        self.read_u16(&BankId::Bank1U16, u16::from(BATTLE_ESCAPE_COUNT))
    }

    /// Replaces the saved escape/removal outcome count.
    pub fn set_battle_escape_count(&mut self, count: u16) {
        self.write_u16(&BankId::Bank1U16, BATTLE_ESCAPE_COUNT, count);
    }

    /// Reports whether battles show target labels above targetable enemies.
    ///
    /// The setting persists in the save; a new game starts with it off.
    pub fn battle_target_labels(&self) -> bool {
        self.read_u8(&BankId::Bank1U8, BATTLE_DISPLAY_FLAGS) & TARGET_LABELS != 0
    }

    /// Switches the saved target-label setting on or off and keeps the other display flags.
    pub fn toggle_battle_target_labels(&mut self) {
        let flags = self.read_u8(&BankId::Bank1U8, BATTLE_DISPLAY_FLAGS);
        self.write_u8(
            &BankId::Bank1U8,
            BATTLE_DISPLAY_FLAGS,
            flags ^ TARGET_LABELS,
        );
    }

    /// Sets or clears the Underwater party flag and keeps the other display flags.
    pub fn set_underwater_party(&mut self, underwater: bool) {
        let flags = self.read_u8(&BankId::Bank1U8, BATTLE_DISPLAY_FLAGS) & !UNDERWATER_PARTY;
        let bit = if underwater { UNDERWATER_PARTY } else { 0 };
        self.write_u8(&BankId::Bank1U8, BATTLE_DISPLAY_FLAGS, flags | bit);
    }

    /// Counts a field or world battle when its swirl starts, wrapping at 16 bits.
    pub fn count_battle(&mut self) {
        let next = self
            .read_u16(&BankId::Bank1U16, u16::from(BATTLE_COUNT))
            .wrapping_add(1);
        self.write_u16(&BankId::Bank1U16, BATTLE_COUNT, next);
    }

    /// Commits settled battle state after checking party and inventory snapshots.
    ///
    /// Duplicate characters, stale snapshots, invalid vitals or invalid item
    /// tables reject the batch without writes. Equipped Enemy Skill materia gain the
    /// supplied skills. Kill and Limit use totals grow and can learn Limit attacks.
    /// Character growth, equipment, other materia progress and the selected Limit
    /// level retain their preceding values. The result stays
    /// authoritative until the next accepted battle writeback or save load.
    /// An [`BattleResult::Escape`] result advances the saved 16-bit escape counter
    /// with wrapping arithmetic. Hosts submit the settled batch once per accepted battle.
    pub fn apply_battle_state(
        &mut self,
        characters: Vec<BattleCharacterUpdate>,
        inventory: BattleInventoryUpdate,
        result: BattleResult,
    ) -> bool {
        if inventory.expected.len() != ITEM_SLOT_COUNT || inventory.slots.len() != ITEM_SLOT_COUNT {
            return false;
        }
        if !self
            .iter_items()
            .map(|slot| slot.to_inventory_slot())
            .eq(inventory.expected.iter().cloned())
        {
            return false;
        }
        for slot in &inventory.slots {
            if let ItemInventorySlot::Occupied(stack) = slot {
                if stack.quantity == 0 || stack.quantity > ITEM_STACK_LIMIT {
                    return false;
                }
            }
        }
        let mut staged = self.clone();
        let mut seen = Vec::with_capacity(characters.len());
        for update in characters {
            let Some(slot) = self.record_slot(&update.character) else {
                return false;
            };
            if seen.contains(&slot)
                || self.character_record(&update.character) != Some(&update.expected)
                || update.maximum.maximum_hp < 10
                || update.maximum.maximum_mp < 10
                || update.hp > update.maximum.maximum_hp
                || update.mp > update.maximum.maximum_mp
            {
                return false;
            }
            seen.push(slot);
            let Some(record) = staged.record_at_mut(slot) else {
                return false;
            };
            record.hp_current = update.hp;
            record.mp_current = update.mp;
            record.hp_max = update.maximum.maximum_hp;
            record.mp_max = update.maximum.maximum_mp;
            record.status_effects = update.statuses;
            record.limit_bar_status = update.limit;
            record.row = update.row;
            record.record_limit_progress(
                update.kills,
                update.limit_uses,
                update.limit_thresholds.as_ref(),
            );
            for materia in record
                .materia_weapon
                .iter_mut()
                .chain(record.materia_armor.iter_mut())
                .flatten()
            {
                if let MateriaInstance::EnemySkill { learned, .. } = materia {
                    *learned =
                        EnemySkillSet::from_raw(learned.to_raw() | update.enemy_skills.to_raw());
                }
            }
        }
        for (index, slot) in inventory.slots.into_iter().enumerate() {
            let Some(index) = ItemSlotIndex::new(index) else {
                return false;
            };
            staged.set_item_inventory_slot(&index, slot);
        }
        if matches!(result, BattleResult::Escape) {
            let next = staged.battle_escape_count().wrapping_add(1);
            staged.write_u16(&BankId::Bank1U16, BATTLE_ESCAPE_COUNT, next);
        }
        staged.last_battle_result = result;
        *self = staged;
        true
    }
}
