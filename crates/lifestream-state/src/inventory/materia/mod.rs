//! Materia storage, identities, and transactions live here.
//!
//! [`Savemap`](lifestream_formats::Savemap) owns fixed materia tables. [`FF7Memory`] exposes
//! stock and equipped-materia operations without exposing that storage layout.

mod collection;
mod equipment;
mod stock;
pub(super) mod storage;
mod theft;
mod transfer;
mod types;

use crate::FF7Memory;

pub use lifestream_formats::{EnemySkillSet, MateriaInstance};
pub use types::{
    CharacterMateriaRow, CharacterMateriaSlot, EquipmentMateriaRow, EquipmentMateriaSlot,
    MateriaSocketIndex, MateriaStockIndex,
};

impl FF7Memory {
    /// Returns whether field policy blocks materia mutations.
    pub fn is_materia_locked(&self) -> bool {
        self.flashback_restriction_active()
    }
}
