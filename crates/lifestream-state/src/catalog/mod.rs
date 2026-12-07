//! Runtime item and materia catalog construction lives here.
//!
//! Required-resource loading joins KERNEL.BIN gameplay records, KERNEL2.BIN
//! text, and embedded executable prices. The resulting [`ItemCatalog`] is the
//! definition authority used by menus and battle preparation after temporary
//! parser records are dropped.

mod ability;
mod equipment;
mod extended_equipment;
mod extended_materia;
mod extension;
mod growth;
mod item;
mod item_use;
mod limit;
mod limit_records;
mod loader;
mod materia;
mod materia_effects;
mod text;

pub use ability::{AbilityDefinition, AbilityTarget, CommandMechanics, MenuRecovery};
pub use equipment::{EquipmentDefinition, EquipmentStats};
pub use extended_equipment::{ExtendedEquipment, EXTENDED_EQUIPMENT_BASE};
pub use extended_materia::{is_magic_spell, WIND_MATERIA, WIND_SPELLS};
pub use extension::{ExtItemDefinition, ExtItemId, ExtItemKind};
pub use growth::{CharacterGrowthDefinition, GrowthCatalog, GrowthCurve};
pub use item::{ItemDefinition, ItemKind};
pub use item_use::ItemMenuEffect;
pub use lifestream_formats::kernel::kernel1::{JoinLevelRule, MagicMenuPosition, WeaponModel};
pub use lifestream_formats::{ItemId, MateriaId};
pub use materia::MateriaDefinition;
pub use materia_effects::MateriaLevelEffect;
pub use materia_effects::{CharacterMateriaEffect, MateriaSupportEffect};

pub use loader::build_item_catalog;
pub use text::KernelText;

use crate::EquipmentId;
use lifestream_formats::battle::action::ActionDefinition;
use lifestream_formats::common::text::Character;
use lifestream_formats::MateriaCategory;

/// Runtime authority for normal-item and materia definitions.
pub struct ItemCatalog {
    /// Kernel help text for the ten Config rows in display order.
    pub config_help: Vec<Vec<Character>>,
    /// Key-item text in ownership-bit order, separate from consumable inventory.
    pub key_items: Vec<item::KeyItemDefinition>,
    /// Extension items in registration order; their owner adds them, vanilla adds none.
    pub extension_items: Vec<ExtItemDefinition>,
    /// Kernel Magic menu positions of the ability records; `None` leaves an ability out of the menu.
    pub magic_menu_positions: Vec<Option<MagicMenuPosition>>,
    /// Normal-item definitions in unified identifier order.
    items: Vec<ItemDefinition>,
    /// Encoded experience caption supplied by kernel battle text.
    pub experience_label: Vec<Character>,
    /// Encoded next-level caption supplied by kernel battle text.
    pub next_level_label: Vec<Character>,
    /// Equipment projections indexed by unified item identity.
    equipment: Vec<Option<EquipmentDefinition>>,
    /// Extended equipment definitions in data file order.
    extended_equipment: Vec<ExtendedEquipment>,
    /// Materia definitions in identifier order.
    materia: Vec<MateriaDefinition>,
    /// Abilities granted by materia.
    abilities: ability::AbilityCatalog,
    /// Character-specific Limit attack assignments and text.
    limits: limit::LimitCatalog,
}

impl ItemCatalog {
    /// Returns a normal-item definition for a validated identity.
    pub fn item(&self, id: &ItemId) -> Option<&ItemDefinition> {
        self.items.get(usize::from(id.raw()))
    }

    /// Sets the items that the inventory keeps: they cannot be used, thrown
    /// or sold. The other items get their kernel permissions back.
    pub fn keep_items(&mut self, kept: &[ItemId]) {
        for item in &mut self.items {
            item.keep(kept.contains(&item.id));
        }
    }

    /// Sets the materia that the stock keeps: they cannot be sold or
    /// trashed. The other materia can be sold and trashed again.
    pub fn keep_materia(&mut self, kept: &[MateriaId]) {
        for materia in &mut self.materia {
            materia.kept = kept.contains(&materia.id);
        }
    }

    /// Returns the extension item with the id, or `None` when none is registered.
    pub fn extension_item(&self, id: &ExtItemId) -> Option<&ExtItemDefinition> {
        self.extension_items.iter().find(|item| item.id == *id)
    }

    /// Returns a materia definition for a validated identity.
    pub fn materia(&self, id: &MateriaId) -> Option<&MateriaDefinition> {
        self.materia.get(usize::from(id.raw()))
    }

    /// Returns materia identities in Arrange category and identity order.
    pub fn materia_sort_order(&self) -> Vec<MateriaId> {
        let mut definitions: Vec<_> = self.materia.iter().collect();
        definitions.sort_by_key(|definition| {
            let category = match definition.category {
                MateriaCategory::Magic => 0_u8,
                MateriaCategory::Support => 1,
                MateriaCategory::Command => 2,
                MateriaCategory::Independent => 3,
                MateriaCategory::Summon => 4,
            };
            (category, definition.id.raw())
        });
        definitions
            .into_iter()
            .map(|definition| definition.id.clone())
            .collect()
    }

    /// Returns an equipment definition for a validated equipment identity.
    pub fn equipment(&self, id: &EquipmentId) -> Option<&EquipmentDefinition> {
        match id.inventory_item() {
            Some(item) => self.equipment.get(usize::from(item.raw()))?.as_ref(),
            None => self
                .extended_equipment
                .iter()
                .map(|equipment| &equipment.definition)
                .find(|definition| definition.id == *id),
        }
    }

    /// Iterates the extended equipment definitions in data file order.
    pub fn extended_equipment(&self) -> impl Iterator<Item = &EquipmentDefinition> {
        self.extended_equipment
            .iter()
            .map(|equipment| &equipment.definition)
    }

    /// Returns the extended equipment with a data file key, such as `black_materia`.
    pub fn extended_equipment_by_key(&self, key: &str) -> Option<&EquipmentDefinition> {
        self.extended_equipment
            .iter()
            .find(|equipment| equipment.key == key)
            .map(|equipment| &equipment.definition)
    }

    /// Returns an equipment definition for a unified inventory identity.
    pub fn equipment_for_item(&self, id: &ItemId) -> Option<&EquipmentDefinition> {
        let equipment = EquipmentId::from_inventory_item(id)?;
        self.equipment(&equipment)
    }

    /// Returns the encoded name for a materia-granted ability.
    pub fn materia_ability(
        &self,
        ability: &lifestream_formats::MateriaAbility,
    ) -> Option<&AbilityDefinition> {
        self.abilities.get(ability)
    }

    /// Returns the encoded name for a materia-granted ability.
    pub fn materia_ability_name(
        &self,
        ability: &lifestream_formats::MateriaAbility,
    ) -> Option<&[Character]> {
        Some(&self.materia_ability(ability)?.name)
    }

    /// Resolves battle mechanics by kernel attack identity, including Enemy Skills and Limits.
    pub fn kernel_action(&self, id: u16) -> Option<&ActionDefinition> {
        self.abilities.attacks.get(usize::from(id))
    }

    /// Returns an encoded magic or Enemy Skill name by skill-table index.
    pub fn magic_name(&self, index: usize) -> Option<&[Character]> {
        self.abilities.magic_name(index)
    }

    /// Resolves an encoded battle command name by its kernel command byte.
    pub fn command_name(&self, command: u8) -> Option<&[Character]> {
        self.abilities.command_name(command)
    }

    /// Resolves a battle command's text and targeting by its kernel command byte.
    pub fn command(&self, command: u8) -> Option<&AbilityDefinition> {
        self.abilities.command(command)
    }

    /// Resolves a battle command's targeting and camera overrides by its kernel command byte.
    pub fn command_mechanics(&self, command: u8) -> Option<&CommandMechanics> {
        self.abilities.command_mechanics(command)
    }
}
