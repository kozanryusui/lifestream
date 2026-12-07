//! Materia stock access and mutation live here.
//!
//! [`FF7Memory`] exposes party and stolen stock through this module. It also
//! owns insertion, replacement, removal, sorting, and discard policy.

use super::storage::MateriaStorage;
use super::{MateriaInstance, MateriaStockIndex};
use crate::FF7Memory;
use lifestream_formats::MateriaId;

/// Replacement priority used when party materia stock or Yuffie's theft pool is full.
///
/// Indexed by raw materia id. A higher rank marks more valuable materia.
pub(super) const MATERIA_REPLACEMENT_RANKS: [u8; 96] = [
    29, 30, 33, 34, 35, 69, 43, 36, 32, 38, 39, 40, 84, 42, 70, 71, 28, 4, 63, 85, 86, 65, 9, 31,
    83, 78, 48, 50, 51, 54, 56, 57, 59, 60, 61, 80, 15, 16, 5, 53, 62, 45, 58, 79, 72, 1, 2, 3, 89,
    10, 11, 18, 12, 13, 14, 19, 20, 21, 22, 23, 17, 26, 24, 8, 55, 25, 6, 7, 27, 64, 75, 76, 77,
    88, 37, 41, 44, 46, 47, 49, 52, 66, 67, 68, 73, 74, 81, 82, 87, 90, 91, 0, 0, 0, 0, 0,
];

impl FF7Memory {
    /// Adds returned equipment materia or replaces the first lowest-rank stock entry.
    /// Insertion into empty stock permanently unlocks its Magic-menu category.
    /// Full stock with no identity in the replacement table returns `false` unchanged.
    pub(crate) fn add_or_replace_materia(&mut self, materia: MateriaInstance) -> bool {
        if self.savemap.add_materia(materia.clone()) {
            self.unlock_magic_categories(&materia);
            return true;
        }
        let mut replacement = None;
        let mut lowest_rank = u8::MAX;
        for (index, slot) in self.savemap.party_materia.iter().enumerate() {
            let Some(instance) = slot else {
                continue;
            };
            let Some(rank) = MATERIA_REPLACEMENT_RANKS.get(usize::from(instance.id().raw())) else {
                continue;
            };
            if *rank < lowest_rank {
                lowest_rank = *rank;
                replacement = Some(index);
            }
        }
        if let Some(index) = replacement {
            if let Some(slot) = self.savemap.party_materia.get_mut(index) {
                *slot = Some(materia);
                return true;
            }
        }
        false
    }

    /// Iterates over party materia positions.
    pub fn iter_party_materia(&self) -> impl Iterator<Item = &Option<MateriaInstance>> {
        self.savemap.iter_party_materia()
    }

    /// Iterates over Yuffie-stolen materia positions.
    pub fn iter_stolen_materia(&self) -> impl Iterator<Item = &Option<MateriaInstance>> {
        self.savemap.iter_stolen_materia()
    }

    /// Borrows the materia at a validated party-stock position.
    pub fn party_materia(&self, index: &MateriaStockIndex) -> Option<&MateriaInstance> {
        self.savemap.party_materia[index.index()].as_ref()
    }

    /// Removes and returns the materia at a validated party-stock position.
    pub fn take_party_materia(&mut self, index: &MateriaStockIndex) -> Option<MateriaInstance> {
        self.savemap.party_materia[index.index()].take()
    }

    /// Adds `materia` to the first empty party materia stock slot.
    /// Successful insertion permanently unlocks its Magic-menu category.
    pub fn add_materia(&mut self, materia: MateriaInstance) -> bool {
        if !self.savemap.add_materia(materia.clone()) {
            return false;
        }
        self.unlock_magic_categories(&materia);
        true
    }

    /// Removes up to `amount` exact materia matches from party materia stock.
    pub fn remove_materia(&mut self, materia: &MateriaInstance, amount: u8) -> u8 {
        self.savemap.remove_materia(materia, amount)
    }

    /// Fills party materia stock with one materia for each id from `0x00..=0x4F`.
    /// Acquired materia permanently unlocks the corresponding Magic-menu categories.
    pub fn fill_all_materia(&mut self) {
        self.savemap.fill_all_materia();
        let stock = self.savemap.party_materia.clone();
        for materia in stock.iter().flatten() {
            self.unlock_magic_categories(materia);
        }
    }

    /// Removes an occupied party materia stock position.
    pub fn discard_materia(&mut self, stock: &MateriaStockIndex) -> bool {
        !self.is_materia_locked() && self.savemap.party_materia[stock.index()].take().is_some()
    }

    /// Sorts occupied stock positions by the supplied materia identity order and AP.
    pub fn arrange_materia_stock(&mut self, order: &[MateriaId]) {
        self.savemap
            .party_materia
            .sort_by_key(|value| sort_key(value, order));
    }
}

/// Returns the stable empty-last stock ordering key.
fn sort_key(value: &Option<MateriaInstance>, order: &[MateriaId]) -> (usize, u32) {
    let Some(value) = value else {
        return (usize::MAX, u32::MAX);
    };
    let rank = order
        .iter()
        .position(|id| id == value.id())
        .unwrap_or(order.len());
    let ap = match value {
        MateriaInstance::Unmastered { ap, .. } => *ap,
        MateriaInstance::Mastered { .. } => u32::MAX,
        MateriaInstance::EnemySkill { learned, .. } => learned.to_raw(),
    };
    (rank, ap)
}
