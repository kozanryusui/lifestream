//! Typed equipment identities and mutation contracts live here.
//!
//! These types separate unified inventory encoding, equipment families,
//! materia capacity, and derived-vital values from savemap transaction
//! execution.

use lifestream_formats::{
    kernel::kernel1::MateriaSlotType, AccessoryId, ArmorId, Equipped, ExtItemId, ItemId, WeaponId,
};
use serde::{Deserialize, Serialize};

/// Identifies an equipment inventory family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EquipmentCategory {
    /// Weapon table and unified inventory range `0x080..=0x0FF`.
    Weapon,
    /// Armor table and unified inventory range `0x100..=0x11F`.
    Armor,
    /// Accessory table and unified inventory range `0x120..=0x13F`.
    Accessory,
}

/// Identifies a validated equipment object independent of its inventory encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EquipmentId {
    /// Weapon-table identity.
    Weapon(WeaponId),
    /// Armor-table identity.
    Armor(ArmorId),
    /// Accessory-table identity.
    Accessory(AccessoryId),
    /// Lifestream extended equipment; the native inventory cannot hold it.
    Extended {
        /// Equipment family of the item.
        category: EquipmentCategory,
        /// Extended item identity.
        id: ExtItemId,
    },
}

impl EquipmentId {
    /// Identifies the weapon in a character's weapon slot.
    pub fn weapon(item: &Equipped<WeaponId>) -> Self {
        match item {
            Equipped::Kernel(id) => Self::Weapon(id.clone()),
            Equipped::Extended { id, .. } => Self::Extended {
                category: EquipmentCategory::Weapon,
                id: *id,
            },
        }
    }

    /// Identifies the armor in a character's armor slot.
    pub fn armor(item: &Equipped<ArmorId>) -> Self {
        match item {
            Equipped::Kernel(id) => Self::Armor(id.clone()),
            Equipped::Extended { id, .. } => Self::Extended {
                category: EquipmentCategory::Armor,
                id: *id,
            },
        }
    }

    /// Identifies the accessory in a character's accessory slot.
    pub fn accessory(item: &Equipped<AccessoryId>) -> Self {
        match item {
            Equipped::Kernel(id) => Self::Accessory(id.clone()),
            Equipped::Extended { id, .. } => Self::Extended {
                category: EquipmentCategory::Accessory,
                id: *id,
            },
        }
    }

    /// Converts a unified inventory identity into its equipment family.
    pub fn from_inventory_item(item: &ItemId) -> Option<Self> {
        match item.raw() {
            0x080..=0x0FF => WeaponId::new((item.raw() - 0x080) as u8).map(Self::Weapon),
            0x100..=0x11F => ArmorId::new((item.raw() - 0x100) as u8).map(Self::Armor),
            0x120..=0x13F => AccessoryId::new((item.raw() - 0x120) as u8).map(Self::Accessory),
            _ => None,
        }
    }

    /// Returns the unified inventory identity, or [`None`] for extended
    /// equipment, which the save extension holds.
    pub fn inventory_item(&self) -> Option<ItemId> {
        match self {
            Self::Weapon(id) => Some(ItemId::from(id)),
            Self::Armor(id) => Some(ItemId::from(id)),
            Self::Accessory(id) => Some(ItemId::from(id)),
            Self::Extended { .. } => None,
        }
    }

    /// Returns the equipment family selected by this identity.
    pub fn category(&self) -> EquipmentCategory {
        match self {
            Self::Weapon(_) => EquipmentCategory::Weapon,
            Self::Armor(_) => EquipmentCategory::Armor,
            Self::Accessory(_) => EquipmentCategory::Accessory,
            Self::Extended { category, .. } => *category,
        }
    }
}

/// Stores which serialized weapon or armor positions retain equipped materia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EquipmentMateriaCapacity {
    /// Availability for the eight serialized equipment positions.
    slots: [bool; 8],
}

impl EquipmentMateriaCapacity {
    /// Derives materia retention from an eight-position equipment slot layout.
    pub fn from_slots(slots: &[MateriaSlotType; 8]) -> Self {
        Self {
            slots: std::array::from_fn(|index| {
                slots
                    .get(index)
                    .is_some_and(|slot| !matches!(slot, MateriaSlotType::None))
            }),
        }
    }

    /// Returns whether the zero-based serialized position retains materia.
    pub fn retains(&self, index: usize) -> bool {
        self.slots.get(index).is_some_and(|available| *available)
    }
}

/// Stores recalculated savemap-backed HP and MP maxima.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterDerivedVitals {
    /// Maximum HP in hit points before the menu display cap.
    pub maximum_hp: u16,
    /// Maximum MP in magic points before the menu display cap.
    pub maximum_mp: u16,
}
