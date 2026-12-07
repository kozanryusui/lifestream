//! Validated materia stock and equipment locations live here.

use lifestream_formats::{CharacterId, PARTY_MATERIA_SLOT_COUNT};

/// Identifies a validated party materia stock position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MateriaStockIndex(usize);

impl MateriaStockIndex {
    /// Validates a zero-based position in the 200-position party materia stock.
    pub fn new(index: usize) -> Option<Self> {
        (index < PARTY_MATERIA_SLOT_COUNT).then_some(Self(index))
    }

    /// Returns the zero-based party materia stock position.
    pub fn index(&self) -> usize {
        self.0
    }
}

/// Identifies a validated serialized equipment materia position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MateriaSocketIndex(usize);

impl MateriaSocketIndex {
    /// Validates a zero-based position in an eight-position equipment row.
    pub fn new(index: usize) -> Option<Self> {
        (index < 8).then_some(Self(index))
    }

    /// Returns the zero-based serialized equipment materia position.
    pub fn index(&self) -> usize {
        self.0
    }
}

/// Identifies the equipment row containing materia positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipmentMateriaRow {
    /// Selects weapon materia positions.
    Weapon,
    /// Selects armor materia positions.
    Armor,
}

/// Identifies an equipment materia position within a character record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentMateriaSlot {
    /// Equipment row containing the position.
    pub row: EquipmentMateriaRow,
    /// Position in the eight-entry equipment materia array.
    pub index: MateriaSocketIndex,
}

/// Identifies an equipment materia position for a playable character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterMateriaSlot {
    /// Playable character owning the equipment row.
    pub character: CharacterId,
    /// Equipment materia position within the character record.
    pub slot: EquipmentMateriaSlot,
}

/// Identifies a weapon or armor materia row for a playable character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterMateriaRow {
    /// Playable character owning the equipment row.
    pub character: CharacterId,
    /// Equipment row addressed by the location.
    pub row: EquipmentMateriaRow,
}
