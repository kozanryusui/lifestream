//! Persistent Magic category unlocks live here.
//!
//! Materia acquisition latches category visibility. Removing the materia does
//! not hide a category that has already been unlocked.
//! Kernel initialization and explicit gameplay preparation reconcile owned
//! materia with persistent unlocks. Save restoration preserves the saved flags.
//! Gameplay preparation also repairs duplicated field-party membership before
//! scripts resolve party slots to entities.

use crate::{BankId, FF7Memory, MateriaInstance};
use lifestream_formats::{CharacterId, MateriaCategory};

use anyhow::{ensure, Result};

impl FF7Memory {
    /// Repairs duplicated field membership and reconciles materia unlocks before gameplay.
    /// Rejects inspection-only memory without changing it. Saved bytes remain
    /// exact until the host explicitly requests this preparation.
    pub fn prepare_for_gameplay(&mut self) -> Result<()> {
        ensure!(
            !self.materia_categories.is_empty(),
            "gameplay requires kernel-initialized memory"
        );
        let members = self.field_party_members();
        // Duplicate field IDs address the same entity during SPLIT and can stall
        // choreography. Valid field ordering remains authoritative after loading.
        if members.iter().enumerate().any(|(index, member)| {
            !matches!(member, CharacterId::None)
                && members.iter().take(index).any(|earlier| earlier == member)
        }) {
            self.reconcile_field_party_from_menu();
        }
        self.reconcile_magic_category_unlocks();
        Ok(())
    }

    /// Latches missing category unlocks from stock and playable characters' materia.
    /// Stolen stock remains owned. Unavailable character templates do not unlock
    /// categories unless their identities occupy the active party.
    pub(crate) fn reconcile_magic_category_unlocks(&mut self) {
        let equipped = self
            .available_characters()
            .chain(self.party_members())
            .filter_map(|character| self.character_record(&character))
            .flat_map(|record| record.materia_weapon.iter().chain(&record.materia_armor));
        // Collect before mutation so category writes cannot retain record borrows.
        let owned = self
            .iter_party_materia()
            .chain(self.iter_stolen_materia())
            .chain(equipped)
            .flatten()
            .cloned()
            .collect::<Vec<_>>();
        for materia in owned {
            self.unlock_magic_categories(&materia);
        }
    }

    /// Returns the persistent Summon and Enemy Skill category unlocks.
    pub fn magic_category_unlocks(&self) -> (bool, bool) {
        let flags = self.read_u8(&BankId::Bank1U8, 0x4b);
        (flags & 1 != 0, flags & 2 != 0)
    }

    /// Latches category visibility after acquiring the corresponding materia.
    pub(crate) fn unlock_magic_categories(&mut self, materia: &MateriaInstance) {
        let summon = self.materia_categories.get(usize::from(materia.id().raw()))
            == Some(&MateriaCategory::Summon);
        let enemy_skill = matches!(materia, MateriaInstance::EnemySkill { .. });
        let flags = self.read_u8(&BankId::Bank1U8, 0x4b);
        self.write_u8(
            &BankId::Bank1U8,
            0x4b,
            flags | u8::from(summon) | (u8::from(enemy_skill) << 1),
        );
    }
}
