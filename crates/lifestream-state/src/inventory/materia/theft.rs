//! Yuffie's materia theft and its return live here.
//!
//! Field scripts move the most valuable materia of the PHS-available
//! characters and the party stock into the stolen-materia table of the
//! savemap, and later give it back. Ranks come from
//! [`MATERIA_REPLACEMENT_RANKS`].

use super::stock::MATERIA_REPLACEMENT_RANKS;
use super::MateriaInstance;
use crate::character::RecordSlot;
use crate::{EquipmentId, EquipmentMateriaCapacity, FF7Memory};
use lifestream_formats::{CharacterId, CHARACTER_RECORD_COUNT, STOLEN_MATERIA_SLOT_COUNT};

use std::array;

/// Returns the replacement rank of `materia`; ids outside the table rank 0.
fn rank(materia: &MateriaInstance) -> u8 {
    MATERIA_REPLACEMENT_RANKS
        .get(usize::from(materia.id().raw()))
        .copied()
        .unwrap_or(0)
}

/// Returns the characters whose records take part in theft and return, in record order.
///
/// The playable Sephiroth follows the savemap records.
pub(super) fn record_characters(memory: &FF7Memory) -> Vec<(RecordSlot, CharacterId)> {
    (0..CHARACTER_RECORD_COUNT)
        .filter_map(|index| {
            let character = CharacterId::from_raw(u8::try_from(index).ok()?)?;
            Some((RecordSlot::Savemap(index), character))
        })
        .chain(
            memory
                .has_playable_sephiroth()
                .then_some((RecordSlot::Sephiroth, CharacterId::Sephiroth)),
        )
        .collect()
}

/// Puts `materia` into the theft pool.
///
/// The first empty entry takes it. In a full pool it replaces the first entry
/// with the lowest rank when that rank is not above the rank of `materia`.
fn pool_insert(pool: &mut [Option<MateriaInstance>], materia: MateriaInstance) {
    if let Some(empty) = pool.iter_mut().find(|entry| entry.is_none()) {
        *empty = Some(materia);
        return;
    }
    let Some(lowest) = pool.iter().flatten().map(rank).min() else {
        return;
    };
    if lowest > rank(&materia) {
        return;
    }
    if let Some(entry) = pool
        .iter_mut()
        .find(|entry| entry.as_ref().is_some_and(|held| rank(held) == lowest))
    {
        *entry = Some(materia);
    }
}

impl FF7Memory {
    /// Moves up to 48 materia into the stolen-materia table.
    ///
    /// Candidates are the weapon and then armor sockets of every PHS-available
    /// character in record order, then the party stock. When more than 48
    /// candidates exist, higher-ranked materia replaces lower-ranked materia.
    /// Each kept materia leaves the first socket or stock position that holds
    /// an equal materia. The previous table content is lost. The caller
    /// refreshes catalog-derived HP/MP maxima afterward.
    pub fn steal_materia_for_yuffie(&mut self) {
        let mut candidates = Vec::new();
        for (slot, character) in record_characters(self) {
            if !self.is_character_available(&character) {
                continue;
            }
            if let Some(record) = self.record_at(slot) {
                candidates.extend(
                    record
                        .materia_weapon
                        .iter()
                        .chain(record.materia_armor.iter())
                        .flatten()
                        .cloned(),
                );
            }
        }
        candidates.extend(self.savemap.party_materia.iter().flatten().cloned());

        let mut pool: [Option<MateriaInstance>; STOLEN_MATERIA_SLOT_COUNT] =
            array::from_fn(|_| None);
        for materia in candidates {
            pool_insert(&mut pool, materia);
        }
        for materia in pool.iter().flatten() {
            self.remove_owned_materia(materia);
        }
        self.savemap.yuffie_stolen_materia = pool;
    }

    /// Clears the first socket or stock position that holds `materia`.
    ///
    /// Searches the weapon and armor sockets of PHS-available characters in
    /// record order, then the party stock.
    fn remove_owned_materia(&mut self, materia: &MateriaInstance) {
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
                .find(|socket| socket.as_ref() == Some(materia))
            {
                *socket = None;
                return;
            }
        }
        if let Some(slot) = self
            .savemap
            .party_materia
            .iter_mut()
            .find(|slot| slot.as_ref() == Some(materia))
        {
            *slot = None;
        }
    }

    /// Gives the stolen materia back to the PHS-available characters or the stock.
    ///
    /// Each stolen materia goes into the first empty socket that its equipment
    /// provides: characters in reverse record order (Cid first), weapon
    /// sockets before armor sockets. Materia without a free socket goes to the
    /// party stock and is lost when the stock is full. The stolen-materia table
    /// keeps its content. `capacity` returns the materia sockets of a weapon or
    /// armor. The caller refreshes catalog-derived HP/MP maxima afterward.
    pub fn return_stolen_materia(
        &mut self,
        capacity: impl Fn(&EquipmentId) -> Option<EquipmentMateriaCapacity>,
    ) {
        let stolen: Vec<MateriaInstance> = self
            .savemap
            .yuffie_stolen_materia
            .iter()
            .flatten()
            .cloned()
            .collect();
        for materia in stolen {
            if !self.socket_stolen_materia(&materia, &capacity) {
                self.add_materia(materia);
            }
        }
    }

    /// Puts `materia` into the first free equipment socket; returns `false` when none exists.
    fn socket_stolen_materia(
        &mut self,
        materia: &MateriaInstance,
        capacity: &impl Fn(&EquipmentId) -> Option<EquipmentMateriaCapacity>,
    ) -> bool {
        for (slot, character) in record_characters(self).into_iter().rev() {
            if !self.is_character_available(&character) {
                continue;
            }
            let Some(record) = self.record_at_mut(slot) else {
                continue;
            };
            let rows = [
                (
                    capacity(&EquipmentId::weapon(&record.weapon)),
                    &mut record.materia_weapon,
                ),
                (
                    capacity(&EquipmentId::armor(&record.armor)),
                    &mut record.materia_armor,
                ),
            ];
            for (row_capacity, sockets) in rows {
                let Some(row_capacity) = row_capacity else {
                    continue;
                };
                if let Some(socket) = sockets
                    .iter_mut()
                    .enumerate()
                    .find(|(socket, held)| held.is_none() && row_capacity.retains(*socket))
                    .map(|(_, held)| held)
                {
                    *socket = Some(materia.clone());
                    return true;
                }
            }
        }
        false
    }
}
