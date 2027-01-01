//! Holds the randomizer state that a save keeps.
//!
//! The state is the source of truth of a randomizer game: a memory with this
//! section is a randomizer game.
//!
//! The state lives in the [`SAVE_SECTION`] section of the save extension, so
//! native saves and autosaves keep it next to the game memory. The session
//! (R4) reads it when a save loads and writes it when the game saves.
//! Archipelago games also keep their slot in [`RemoteGame`].

use crate::definition::{Character, Definition, OptionKind, Trap};
use crate::rule::OptionValue;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Name of the save extension section that holds [`SaveState`].
pub const SAVE_SECTION: &str = "randomizer";

/// Returns the checks that `percent` of `total` locations needs, rounded up.
pub fn checks_needed(total: u32, percent: u32) -> u32 {
    (u64::from(total) * u64::from(percent))
        .div_ceil(100)
        .try_into()
        .unwrap_or(u32::MAX)
}

/// Lists the randomizer placement and progress of a save.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveState {
    /// Seed of the placement.
    #[serde(default)]
    pub seed: u64,
    /// Option values of the game by key; toggles are 0 or 1. Options without
    /// an entry have their default value.
    #[serde(default)]
    pub options: BTreeMap<String, OptionValue>,
    /// Item id placed at each location, by location id: items that this game
    /// grants when it checks the location. Locations without an entry give
    /// nothing in this game.
    #[serde(default)]
    pub placement: BTreeMap<u32, u32>,
    /// Ids of the checked locations.
    #[serde(default)]
    pub checked: BTreeSet<u32>,
    /// Number of received Archipelago items already processed: the index of
    /// the next `ReceivedItems` entry.
    #[serde(default)]
    pub received: u32,
    /// Number of delivered Archipelago items that checks of other worlds
    /// found; the starting inventory does not count.
    #[serde(default)]
    pub received_checks: u32,
    /// Received traps that wait for their moment, in arrival order: status
    /// traps for a battle, the Gil Tax and AP Drain traps for the field or
    /// the world map, and battle traps for a place with random battles.
    #[serde(default)]
    pub waiting_traps: Vec<Trap>,
    /// Owned extension items: item id to count.
    #[serde(default)]
    pub owned: BTreeMap<u32, u32>,
    /// Ids of the boss locations whose battle was won, also with the boss
    /// location kind off. Boss and group goals count them.
    #[serde(default)]
    pub defeated: BTreeSet<u32>,
    /// Key of the start location; empty in saves from before the option,
    /// which start in the default location.
    #[serde(default)]
    pub start: String,
    /// Characters of the start roster in slot order; the first one leads. They
    /// join at the start and are no items.
    #[serde(default)]
    pub roster: Vec<Character>,
    /// Keys of the area key items of the open areas, which the player owns
    /// from the start.
    #[serde(default)]
    pub open_keys: Vec<String>,
    /// Boss location id by site location id of the boss shuffle: the fight
    /// of the site starts the boss on the stage of the site. Empty while the
    /// shuffle is off.
    #[serde(default)]
    pub boss_map: BTreeMap<u32, u32>,
    /// Placed formation id by site formation id of the enemy shuffle: a
    /// random encounter that requests the site formation starts the placed
    /// one on the stage of the site. Empty while the shuffle is off.
    #[serde(default)]
    pub formation_map: BTreeMap<u16, u16>,
    /// Area destination by trigger destination of the world map entrance
    /// shuffle, both 1 to 64 as the world scripts number them: the trigger
    /// enters the area, and the area's exits arrive at the trigger. Empty
    /// while the shuffle is off.
    #[serde(default)]
    pub entrance_map: BTreeMap<u8, u8>,
    /// Whether the start roster has joined: limits, equipment and join
    /// levels applied once on the first frame of the game.
    #[serde(default)]
    pub start_joined: bool,
    /// Battles won, for the statistics after the credits.
    #[serde(default)]
    pub battles_won: u32,
    /// Whether the goal was reached; the credits and the goal status follow once.
    #[serde(default)]
    pub goal_reached: bool,
    /// Regular offers of the shops by shop id, drawn once when the game
    /// starts; `None` until then, and an empty map keeps the original stock.
    #[serde(default)]
    pub shop_stock: Option<BTreeMap<u8, Vec<StockOffer>>>,
    /// Number of received progressive chocobos that moved into a stable; the
    /// next visit to the Chocobo Farm stables places the others.
    #[serde(default)]
    pub placed_chocobos: u8,
    /// Field shop ids of the shops whose window the player opened; the
    /// tracker lists them.
    #[serde(default)]
    pub visited_shops: BTreeSet<u8>,
    /// Locations whose rewards appeared in a shop or prize exchange window.
    #[serde(default)]
    pub seen_offers: BTreeSet<u32>,
    /// Skills from received items, with bit zero for Frog Song through bit 23 for Pandora's Box.
    #[serde(default)]
    pub enemy_skill_bits: u32,
    /// Trigger destinations of the shuffled world map entrances that the
    /// party tried to enter, open or locked; the tracker lists them with
    /// their areas.
    #[serde(default)]
    pub found_entrances: BTreeSet<u8>,
    /// Whether the player turned random battles off with the encounter button.
    #[serde(default)]
    pub encounters_off: bool,
    /// Ids of the locations that the player hid in the tracker lists.
    #[serde(default)]
    pub hidden_checks: BTreeSet<u32>,
    /// Archipelago connection and the items of other worlds; `None` for local games.
    #[serde(default)]
    pub remote: Option<RemoteGame>,
}

/// Names a regular shop offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StockOffer {
    /// An item, weapon, armor or accessory by its raw item id, 0 to `0x13F`.
    Item(u16),
    /// A materia by its raw materia id.
    Materia(u8),
}

/// Holds the Archipelago slot of a game.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteGame {
    /// Server address as the player entered it, such as `localhost:38281`.
    pub server: String,
    /// Slot name.
    pub slot: String,
    /// Room password; empty for none. Rooms use throwaway passwords, so the
    /// save keeps it and a reload needs no input.
    #[serde(default)]
    pub password: String,
    /// Seed name of the multiworld; a connection to another seed is refused.
    pub seed_name: String,
    /// Items of other worlds placed at the locations of this slot, by location id.
    #[serde(default)]
    pub items: BTreeMap<u32, RemoteItem>,
}

/// Describes an item of another world placed at a location of this slot.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteItem {
    /// Item name in its game.
    pub name: String,
    /// Name of the receiving player.
    pub player: String,
}

impl SaveState {
    /// Returns the number that draws the per-game details, such as the shop
    /// stock and the hints: the seed, or a hash of the Archipelago seed name
    /// and slot. Each use adds its own salt.
    pub fn game_seed(&self) -> u64 {
        match &self.remote {
            Some(remote) => remote
                .seed_name
                .bytes()
                .chain(remote.slot.bytes())
                .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
                    (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
                }),
            None => self.seed,
        }
    }

    /// Returns the name of the item at a location: the item name, `NAME
    /// (PLAYER)` for an item of another world, or `None` for an empty location.
    pub fn placed_name(&self, definition: &Definition, location: u32) -> Option<String> {
        if let Some(item) = self.placement.get(&location) {
            return definition
                .items
                .iter()
                .find(|candidate| candidate.id == *item)
                .map(|item| item.name.clone());
        }
        let remote = self.remote.as_ref()?.items.get(&location)?;
        Some(format!("{} ({})", remote.name, remote.player))
    }

    /// Returns the checked and the total locations of this world that hold
    /// an item, of this or of another world.
    ///
    /// The Item Collection goal and the item condition of the Sephiroth goal
    /// count them.
    pub fn check_counts(&self) -> (u32, u32) {
        let filled: BTreeSet<u32> = self
            .placement
            .keys()
            .chain(self.remote.iter().flat_map(|remote| remote.items.keys()))
            .copied()
            .collect();
        let checked = self
            .checked
            .iter()
            .filter(|location| filled.contains(location))
            .count();
        (
            u32::try_from(checked).unwrap_or(u32::MAX),
            u32::try_from(filled.len()).unwrap_or(u32::MAX),
        )
    }

    /// Returns the items of this world received from checks and the item
    /// total of this world.
    ///
    /// The received items are the items of this world at its checked
    /// locations and the Archipelago items that checks of other worlds found.
    /// The total is the number of locations of this world that hold an item:
    /// each world has as many items as filled locations. Items of the start,
    /// such as the start roster and the Archipelago starting inventory, do
    /// not count.
    pub fn received_counts(&self) -> (u32, u32) {
        let own = self
            .checked
            .iter()
            .filter(|location| self.placement.contains_key(location))
            .count();
        let own = u32::try_from(own).unwrap_or(u32::MAX);
        let (_, total) = self.check_counts();
        (own.saturating_add(self.received_checks).min(total), total)
    }

    /// Returns whether a location holds an item, of this or of another world.
    pub fn is_filled(&self, location: u32) -> bool {
        self.placement.contains_key(&location)
            || self
                .remote
                .as_ref()
                .is_some_and(|remote| remote.items.contains_key(&location))
    }

    /// Returns the value of an option: the saved value, else the default of
    /// the definition; `None` for a key that the definition lacks.
    pub fn option(&self, definition: &Definition, key: &str) -> Option<OptionValue> {
        if let Some(value) = self.options.get(key) {
            return Some(value.clone());
        }
        let option = definition.options.iter().find(|option| option.key == key)?;
        Some(match &option.kind {
            OptionKind::Toggle { default } => OptionValue::Integer(i64::from(*default)),
            OptionKind::Choice { default, .. } => OptionValue::Text(default.clone()),
            OptionKind::Range { default, .. } => OptionValue::Integer(*default),
        })
    }
}
