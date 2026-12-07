//! Normal-item catalog definitions live here.
//!
//! Definitions use unified item identifiers across consumables, weapons,
//! armor, and accessories. Family-specific equipment lookups retain the
//! authoritative records from `lifestream-formats`.

use super::ItemMenuEffect;
use lifestream_formats::battle::action::ActionDefinition;
use lifestream_formats::common::text::Character;
use lifestream_formats::kernel::kernel1::types::Restrictions;
use lifestream_formats::{Accessory, Armor, Item, ItemId, Weapon};

/// Gameplay family represented by a unified item definition.
#[derive(Debug)]
pub enum ItemKind {
    /// Consumable item table entry.
    Item(Item),
    /// Weapon table entry with materia growth and sockets.
    Weapon(Weapon),
    /// Armor table entry with materia growth and sockets.
    Armor(Armor),
    /// Accessory table entry.
    Accessory(Accessory),
}

impl ItemKind {
    /// Returns whether the kernel permits an item operation.
    pub(super) fn permits(&self, operation: &Restrictions) -> bool {
        match self {
            Self::Item(value) => value.restrictions.permits(operation),
            Self::Weapon(value) => value.restrictions.permits(operation),
            Self::Armor(value) => value.restrictions.permits(operation),
            Self::Accessory(value) => value.restrictions.permits(operation),
        }
    }
}

/// Normal-item catalog entry.
#[derive(Debug)]
pub struct ItemDefinition {
    /// Battle action supplied by a consumable kernel record; absent for equipment.
    pub battle_action: Option<ActionDefinition>,
    /// Explicit field-menu effect, absent for items without supported field use.
    pub menu_effect: Option<ItemMenuEffect>,
    /// Kernel permission for field-menu use before context checks.
    pub usable_field: bool,
    /// Kernel permission for battle item use.
    pub usable_battle: bool,
    /// Kernel permission for the Throw command.
    pub throwable: bool,
    /// Kernel permission for shop sale.
    pub sellable: bool,
    /// Executable name-sort rank, retained when mods rename items.
    pub name_rank: u16,
    /// Shared unified item identity.
    pub id: ItemId,
    /// Kernel item-name character stream.
    pub name: Vec<Character>,
    /// Kernel item-description character stream.
    pub description: Vec<Character>,
    /// Kernel record selected by unified item family.
    pub kind: ItemKind,
    /// Shop buy price in gil.
    pub price: u32,
    /// Whether the inventory keeps the item: it cannot be used, thrown, sold
    /// or stolen by enemies. [`ItemCatalog::keep_items`](crate::catalog::ItemCatalog::keep_items)
    /// sets it; the kernel data leaves it off.
    pub kept: bool,
}

impl ItemDefinition {
    /// Sets whether the inventory keeps the item.
    ///
    /// A kept item cannot be used in the field menu or in battle, thrown,
    /// sold or stolen by enemies. Without `kept`, the kernel permissions
    /// apply again.
    pub(super) fn keep(&mut self, kept: bool) {
        self.kept = kept;
        let permits = |operation| !kept && self.kind.permits(&operation);
        let (usable_field, usable_battle, throwable, sellable) = (
            permits(Restrictions::UsableWorld),
            permits(Restrictions::UsableBattle),
            permits(Restrictions::Throwable),
            permits(Restrictions::Sellable),
        );
        self.usable_field = usable_field;
        self.usable_battle = usable_battle;
        self.throwable = throwable;
        self.sellable = sellable;
    }
}

/// Supplies text for an owned key item.
pub struct KeyItemDefinition {
    /// Kernel name indexed by key-item ownership identity.
    pub name: Vec<Character>,
    /// Kernel description indexed by key-item ownership identity.
    pub description: Vec<Character>,
}
