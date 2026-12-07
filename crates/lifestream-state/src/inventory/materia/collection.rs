//! Ownership queries and removals over the materia of the whole party live here.
//!
//! Field scripts ask whether the party owns a set of materia and exchange a
//! set for a reward. The party covers the weapon and armor sockets of every
//! PHS-available character and the party stock.

use super::theft::record_characters;
use super::MateriaInstance;
use crate::FF7Memory;
use lifestream_formats::MateriaId;

impl FF7Memory {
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
