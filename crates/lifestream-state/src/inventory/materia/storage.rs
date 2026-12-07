//! Savemap materia-table access and mutation live here.
//!
//! [`Savemap`] owns party and stolen materia tables. This module applies stable
//! indexed access, insertion, exact-match removal, and field fill behavior.

use super::MateriaInstance;
use lifestream_formats::{MateriaId, Savemap};

/// Last materia identity inserted by the field fill operation.
const FILL_MATERIA_ID_MAX: u8 = 0x4F;

/// Party and stolen materia operations on the savemap.
pub(crate) trait MateriaStorage {
    /// Iterates party materia positions.
    fn iter_party_materia(&self) -> impl Iterator<Item = &Option<MateriaInstance>>;

    /// Iterates Yuffie-stolen materia positions.
    fn iter_stolen_materia(&self) -> impl Iterator<Item = &Option<MateriaInstance>>;

    /// Adds materia to the first empty party slot.
    fn add_materia(&mut self, materia: MateriaInstance) -> bool;

    /// Removes exact materia matches and returns the removed count.
    fn remove_materia(&mut self, materia: &MateriaInstance, amount: u8) -> u8;

    /// Fills party stock with identities `0x00..=0x4F` at zero AP.
    fn fill_all_materia(&mut self);
}

impl MateriaStorage for Savemap {
    /// Iterates party materia positions.
    fn iter_party_materia(&self) -> impl Iterator<Item = &Option<MateriaInstance>> {
        self.party_materia.iter()
    }

    /// Iterates Yuffie-stolen materia positions.
    fn iter_stolen_materia(&self) -> impl Iterator<Item = &Option<MateriaInstance>> {
        self.yuffie_stolen_materia.iter()
    }

    /// Adds materia to the first empty party slot.
    fn add_materia(&mut self, materia: MateriaInstance) -> bool {
        let Some(slot) = self.party_materia.iter_mut().find(|slot| slot.is_none()) else {
            return false;
        };
        *slot = Some(materia);
        true
    }

    /// Removes exact materia matches and returns the removed count.
    fn remove_materia(&mut self, materia: &MateriaInstance, amount: u8) -> u8 {
        if amount == 0 {
            return 0;
        }
        let mut removed = 0;
        for slot in &mut self.party_materia {
            if slot.as_ref() == Some(materia) {
                *slot = None;
                removed += 1;
                if removed == amount {
                    break;
                }
            }
        }
        removed
    }

    /// Fills party stock with identities `0x00..=0x4F` at zero AP.
    fn fill_all_materia(&mut self) {
        for materia_id in 0..=FILL_MATERIA_ID_MAX {
            let Some(id) = MateriaId::new(materia_id) else {
                continue;
            };
            if !self.add_materia(MateriaInstance::Unmastered { id, ap: 0 }) {
                return;
            }
        }
    }
}
