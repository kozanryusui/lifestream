//! Ownership queries and changes over the materia of the whole party live here.
//!
//! Field scripts ask whether the party owns a set of materia and exchange a
//! set for a reward. The party covers the weapon and armor sockets of every
//! PHS-available character and the party stock. The AP drain of the
//! randomizer covers every materia that the game holds.

use super::theft::record_characters;
use super::{EnemySkillSet, MateriaInstance};
use crate::catalog::ItemCatalog;
use crate::FF7Memory;
use lifestream_formats::MateriaId;

impl FF7Memory {
    /// Applies the skills unlocked by items to equipped, stored and stolen Enemy Skill materia.
    pub fn teach_enemy_skills(&mut self, skills: EnemySkillSet) {
        let teach = |socket: &mut Option<MateriaInstance>| {
            if let Some(MateriaInstance::EnemySkill { learned, .. }) = socket {
                *learned = EnemySkillSet::from_raw(learned.to_raw() | skills.to_raw());
            }
        };
        for (slot, _) in record_characters(self) {
            if let Some(record) = self.record_at_mut(slot) {
                record
                    .materia_weapon
                    .iter_mut()
                    .chain(record.materia_armor.iter_mut())
                    .for_each(teach);
            }
        }
        self.savemap
            .party_materia
            .iter_mut()
            .chain(self.savemap.yuffie_stolen_materia.iter_mut())
            .for_each(teach);
    }

    /// Returns whether the party owns materia of every id in `ids`.
    ///
    /// With `mastered` set, only mastered materia counts; otherwise materia at
    /// any AP counts.
    pub fn owns_all_materia(&self, ids: &[MateriaId], mastered: bool) -> bool {
        let owned: Vec<&MateriaInstance> = self.owned_materia().collect();
        ids.iter().all(|id| {
            owned.iter().any(|materia| {
                materia.id() == id
                    && (!mastered || matches!(materia, MateriaInstance::Mastered { .. }))
            })
        })
    }

    /// Removes the first mastered materia with `id` from the party.
    ///
    /// Searches the weapon and then armor sockets of PHS-available characters
    /// in record order, then the party stock. The caller refreshes
    /// catalog-derived HP/MP maxima afterward.
    pub fn remove_mastered_materia(&mut self, id: &MateriaId) {
        let target = MateriaInstance::Mastered { id: id.clone() };
        for (slot, character) in record_characters(self) {
            if !self.is_character_available(&character) {
                continue;
            }
            let Some(record) = self.record_at_mut(slot) else {
                continue;
            };
            if let Some(socket) = record
                .materia_weapon
                .iter_mut()
                .chain(record.materia_armor.iter_mut())
                .find(|socket| socket.as_ref() == Some(&target))
            {
                *socket = None;
                return;
            }
        }
        if let Some(slot) = self
            .savemap
            .party_materia
            .iter_mut()
            .find(|slot| slot.as_ref() == Some(&target))
        {
            *slot = None;
        }
    }

    /// Removes a share of the AP span of each materia's current level.
    ///
    /// Covers the sockets of every character record, the party stock and the
    /// materia that Yuffie stole. Each materia loses `percent` of the AP from
    /// the start of its current level to the next level, but never drops
    /// below the start of the level, so no ability goes. Mastered materia and
    /// materia without a next level stay unchanged.
    pub fn drain_materia_ap(&mut self, catalog: &ItemCatalog, percent: u32) {
        let drain = |socket: &mut Option<MateriaInstance>| {
            let Some(MateriaInstance::Unmastered { id, ap }) = socket else {
                return;
            };
            let Some(definition) = catalog.materia(id) else {
                return;
            };
            let current = u64::from(*ap);
            let thresholds = definition.ap_thresholds.iter().copied();
            let level_start = thresholds
                .clone()
                .filter(|threshold| current >= *threshold)
                .max()
                .unwrap_or(0);
            let Some(next_level) = thresholds.filter(|threshold| current < *threshold).min() else {
                return;
            };
            let cut = (next_level - level_start) * u64::from(percent.min(100)) / 100;
            let drained = current.saturating_sub(cut).max(level_start);
            *ap = u32::try_from(drained).unwrap_or(*ap);
        };
        for record in &mut self.savemap.character_records {
            record
                .materia_weapon
                .iter_mut()
                .chain(record.materia_armor.iter_mut())
                .for_each(drain);
        }
        self.savemap
            .party_materia
            .iter_mut()
            .chain(self.savemap.yuffie_stolen_materia.iter_mut())
            .for_each(drain);
    }

    /// Iterates the socketed materia of PHS-available characters and the party stock.
    fn owned_materia(&self) -> impl Iterator<Item = &MateriaInstance> {
        record_characters(self)
            .into_iter()
            .filter(|(_, character)| self.is_character_available(character))
            .filter_map(|(slot, _)| self.record_at(slot))
            .flat_map(|record| {
                record
                    .materia_weapon
                    .iter()
                    .chain(record.materia_armor.iter())
            })
            .chain(self.savemap.party_materia.iter())
            .flatten()
    }
}
