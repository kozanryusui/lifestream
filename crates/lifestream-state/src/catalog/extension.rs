//! Defines the items that extend the vanilla item space.
//!
//! Extension items are items that the vanilla inventory cannot hold, such as
//! randomizer area keys, vehicles and goal items. The vanilla item ids end at
//! `0x13F` and the savemap stores item ids in 9 bits, so these items have
//! their own id space, and their owner keeps their ownership, for example in
//! a save extension section. The vanilla game registers none.

pub use lifestream_formats::ExtItemId;

use lifestream_formats::common::text::Character;

/// Lists the extension item kinds; menus and the spoils screen show each kind differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtItemKind {
    /// Listed with the key items.
    KeyItem,
    /// Battle check item; its credit reports a location instead of entering the inventory.
    Check,
    /// Makes a character available.
    Character,
    /// Gives a vehicle.
    Vehicle,
    /// Unlocks limits.
    Limit,
    /// Counts towards a goal.
    Goal,
}

/// Describes an extension item.
#[derive(Clone, Debug)]
pub struct ExtItemDefinition {
    /// Item id.
    pub id: ExtItemId,
    /// Display name.
    pub name: Vec<Character>,
    /// Help text.
    pub description: Vec<Character>,
    /// Item kind.
    pub kind: ExtItemKind,
}
