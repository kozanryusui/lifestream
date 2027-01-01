//! Holds the randomizer definition: items, locations, regions, events and options.
//!
//! The definition is authored in TOML under `randomizer/data` and embedded
//! into the crate. [`Definition::load`] parses the embedded files;
//! [`Definition::parse`] parses given texts, for tools and tests. Validation
//! lives in [`crate::validate`].
//!
//! `world.generated.toml` comes from `tools randomizer world`. It adds the
//! world map regions and events to the same lists as the other files, the
//! exits from the field side of the world map entrances as [`RegionExit`]
//! tables, the entrances of the entrance shuffle as [`WorldEntrance`]
//! tables, the [`Start`] of the game, the [`RegionEncounters`] of the
//! world map regions and the [`VehiclePlace`] tables of the vehicles.
//!
//! `start_locations.toml` lists the [`StartLocation`] towns where a game can
//! begin. The start region is no town: it leads to the town that the
//! `start_location` option names.
//!
//! `enemies.generated.toml` comes from the same command. It lists every
//! [`Formation`] that random encounters of the logic regions contain, with
//! its enemies and sources, and every [`Fight`], such as the Yuffie fight.
//! The parser adds an event `enemy_<id>` per enemy of the formations and an
//! event per fight, such as `event.yuffie_fight`. An enemy event is reached
//! when a source of a formation with the enemy is; the enemy shuffle moves
//! formations to the sources of others ([`crate::logic::Logic::with_formations`]).
//!
//! `locations/enemies.generated.toml` comes from the same command as well.
//! Enemies with the same name share a steal location and, when they can
//! be defeated, separate drop and Morph locations.
//!
//! Every item and location has a stable numeric `id`, which is also its
//! Archipelago id, and a `key` that rules and patches use. Ids are arranged
//! in blocks:
//!
//! | Table | Block | Content |
//! | --- | --- | --- |
//! | Items | 1000 + item id | Vanilla items, weapons, armor and accessories |
//! | Items | 2000 + materia id | Vanilla materia |
//! | Items | 3000 + key item bit | Vanilla key items |
//! | Items | 4000.. | Characters |
//! | Items | 5000.. | Vehicles and chocobos |
//! | Items | 6000.. | Area keys |
//! | Items | 7000.. | Goal items |
//! | Items | 8000.. | Limit items |
//! | Items | 9000.. | Traps |
//! | Items | 10000.. | Gil amounts |
//! | Items | 10100.. | GP amounts |
//! | Items | 11000.. | Flag items |
//! | Locations | 1000 per survey region | Midgar 1000, east continent 2000, west continent 3000, Mideel 4000, north 5000, world map 6000 |
//! | Locations | 7000 + lowest enemy id | Enemy drops |
//! | Locations | 8000 + skill index | Enemy Skills |
//! | Locations | 9000 + lowest enemy id | Enemy steals |
//! | Locations | 10000 + lowest enemy id | Enemy Morphs |

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::iter;

/// Highest Gold Saucer GP that the game keeps; GP prizes stop there.
pub const MAX_GP: u16 = 10000;

/// Lists the embedded definition files as path below `randomizer/data` and text.
pub const FILES: &[(&str, &str)] = &[
    (
        "start_locations.toml",
        include_str!("../../../randomizer/data/start_locations.toml"),
    ),
    (
        "items.toml",
        include_str!("../../../randomizer/data/items.toml"),
    ),
    (
        "regions.toml",
        include_str!("../../../randomizer/data/regions.toml"),
    ),
    (
        "world.generated.toml",
        include_str!("../../../randomizer/data/world.generated.toml"),
    ),
    (
        "enemies.generated.toml",
        include_str!("../../../randomizer/data/enemies.generated.toml"),
    ),
    (
        "events.toml",
        include_str!("../../../randomizer/data/events.toml"),
    ),
    (
        "options.toml",
        include_str!("../../../randomizer/data/options.toml"),
    ),
    (
        "groups.toml",
        include_str!("../../../randomizer/data/groups.toml"),
    ),
    (
        "start.toml",
        include_str!("../../../randomizer/data/start.toml"),
    ),
    (
        "hints.toml",
        include_str!("../../../randomizer/data/hints.toml"),
    ),
    (
        "locations/east_continent.toml",
        include_str!("../../../randomizer/data/locations/east_continent.toml"),
    ),
    (
        "locations/west_continent.toml",
        include_str!("../../../randomizer/data/locations/west_continent.toml"),
    ),
    (
        "locations/midgar.toml",
        include_str!("../../../randomizer/data/locations/midgar.toml"),
    ),
    (
        "locations/enemy_skills.toml",
        include_str!("../../../randomizer/data/locations/enemy_skills.toml"),
    ),
    (
        "locations/enemies.generated.toml",
        include_str!("../../../randomizer/data/locations/enemies.generated.toml"),
    ),
];

/// Lists the item categories of the item pools.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// Opens new checks: key items, keys, characters, transportation, goal items.
    Progression,
    /// Placed as often as in the original game.
    Unique,
    /// Fills the remaining locations.
    Filler,
    /// Sold in shops any number of times.
    Shop,
    /// Replaces a share of the filler; a bad effect.
    Trap,
}

impl Category {
    /// Returns the name that the definition files and the APWorld use.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Progression => "progression",
            Self::Unique => "unique",
            Self::Filler => "filler",
            Self::Shop => "shop",
            Self::Trap => "trap",
        }
    }
}

/// Lists the playable characters.
///
/// Every character that is on is in the start roster or a character item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Character {
    /// Cloud.
    Cloud,
    /// Barret.
    Barret,
    /// Tifa.
    Tifa,
    /// Aerith.
    Aerith,
    /// Red XIII.
    RedXiii,
    /// Yuffie.
    Yuffie,
    /// Cait Sith.
    CaitSith,
    /// Vincent.
    Vincent,
    /// Cid.
    Cid,
    /// Sephiroth, the flashback guest as a playable character.
    Sephiroth,
}

impl Character {
    /// The playable characters in roster order.
    pub const ALL: [Character; 10] = [
        Character::Cloud,
        Character::Barret,
        Character::Tifa,
        Character::Aerith,
        Character::RedXiii,
        Character::Yuffie,
        Character::CaitSith,
        Character::Vincent,
        Character::Cid,
        Character::Sephiroth,
    ];

    /// The character groups that a rule can need one member of: each character
    /// alone, and the wearers of the costume that opens Corneo's mansion.
    ///
    /// A location that needs a group leaves the game when the options of all
    /// its members are off.
    pub fn needed_groups() -> impl Iterator<Item = Vec<Character>> {
        Self::ALL
            .into_iter()
            .map(|character| vec![character])
            .chain([vec![Character::Cloud, Character::Tifa, Character::Aerith]])
    }

    /// Returns the name that option keys and values use, such as `red_xiii`.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Cloud => "cloud",
            Self::Barret => "barret",
            Self::Tifa => "tifa",
            Self::Aerith => "aerith",
            Self::RedXiii => "red_xiii",
            Self::Yuffie => "yuffie",
            Self::CaitSith => "cait_sith",
            Self::Vincent => "vincent",
            Self::Cid => "cid",
            Self::Sephiroth => "sephiroth",
        }
    }
}

/// Lists the traps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trap {
    /// Plays a loud or long sound.
    Sound,
    /// Gives the party Sadness.
    Depression,
    /// Gives the party Fury.
    Aggression,
    /// Sets the HP of the party to a tenth.
    Damage,
    /// Empties the limit gauge of every character.
    LimitReset,
    /// Gives the party Frog in the current or the next battle.
    Frog,
    /// Gives the party Mini in the current or the next battle.
    Mini,
    /// Gives the party Poison in the current or the next battle.
    Poison,
    /// Gives the party Slow in the current or the next battle.
    Slow,
    /// Gives the party Confusion in the current or the next battle.
    Confusion,
    /// Takes half of the gil.
    GilTax,
    /// Takes a quarter of the AP of every materia's current level.
    ApDrain,
    /// Swaps the movement directions for a time.
    ReverseControls,
    /// Starts a battle from the encounter table of the place.
    Encounter,
    /// Starts a Master Tonberry battle without escape.
    Tonberry,
}

impl Trap {
    /// Returns the name that option keys use, such as `limit_reset`.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Sound => "sound",
            Self::Depression => "depression",
            Self::Aggression => "aggression",
            Self::Damage => "damage",
            Self::LimitReset => "limit_reset",
            Self::Frog => "frog",
            Self::Mini => "mini",
            Self::Poison => "poison",
            Self::Slow => "slow",
            Self::Confusion => "confusion",
            Self::GilTax => "gil_tax",
            Self::ApDrain => "ap_drain",
            Self::ReverseControls => "reverse_controls",
            Self::Encounter => "encounter",
            Self::Tonberry => "tonberry",
        }
    }
}

/// Names a limit: its character, level and position in the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LimitRef {
    /// Owner of the limit.
    pub character: Character,
    /// Limit level, 1 to 4.
    pub level: u8,
    /// Position in the level, 1 or 2.
    pub slot: u8,
}

/// Lists the transportation that vehicle items give.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Vehicle {
    /// Highwind; appears next to the start location.
    Highwind,
    /// Buggy; appears next to the start location or to North Corel.
    Buggy,
    /// Tiny Bronco; appears in shallow water, next to the start location
    /// where such water exists.
    TinyBronco,
    /// Submarine; appears in the Junon port.
    Submarine,
}

/// Describes the area that a key opens.
///
/// A key belongs to an area, not to a logic region, so it can open the front
/// entrance of an area and the entrance of a dungeon behind it. Region exits
/// test the key item.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AreaKey {
    /// Display name of the area, such as "Mythril Mine".
    pub area: String,
    /// Option group that decides whether the area is locked.
    pub group: KeyGroup,
    /// World map field destinations that the key opens, 1 to 64 as the world
    /// scripts number them. Each destination belongs to at most one key. An
    /// area without a world map entrance, such as Gaea's Cliff, lists none;
    /// its field patches ask for the key through a query.
    #[serde(default)]
    pub entrances: Vec<u8>,
    /// Field exits that the key opens, such as the way from another area
    /// into this one. Each exit belongs to at most one key.
    #[serde(default)]
    pub gateways: Vec<KeyGateway>,
}

/// Lists the option groups of the area keys.
///
/// Each group has a toggle option; the town and dungeon groups also have a
/// range option with the number of locked areas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyGroup {
    /// Towns: options `town_keys` and `locked_towns`.
    Town,
    /// Dungeons: options `dungeon_keys` and `locked_dungeons`.
    Dungeon,
    /// Midgar: option `midgar_key`.
    Midgar,
}

impl KeyGroup {
    /// Returns the toggle option of the group.
    pub fn toggle(&self) -> &'static str {
        match self {
            Self::Town => "town_keys",
            Self::Dungeon => "dungeon_keys",
            Self::Midgar => "midgar_key",
        }
    }

    /// Returns the range option with the number of locked areas, or `None`
    /// when the toggle locks every area of the group.
    pub fn locked_count(&self) -> Option<&'static str> {
        match self {
            Self::Town => Some("locked_towns"),
            Self::Dungeon => Some("locked_dungeons"),
            Self::Midgar => None,
        }
    }
}

/// Names a field exit that an area key opens.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyGateway {
    /// Field name, such as `ncorel`.
    pub field: String,
    /// Zero-based index in the exit table of the field.
    pub exit: usize,
}

/// Describes a field bank flag that an item sets, such as the ownership of
/// the Costa del Sol villa.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveFlag {
    /// Field bank, 1 to 5.
    pub bank: u8,
    /// Byte address in the bank.
    pub address: u8,
    /// Bit, 0 to 7.
    pub bit: u8,
    /// Key item menu description of the item.
    pub description: String,
}

/// Names a vanilla item and the number of copies that an item pack adds.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemPack {
    /// Raw item id, 0 to `0x13F`.
    pub item: u16,
    /// Number of copies, 1 to 99.
    pub amount: u8,
}

/// Describes what receiving an item does in the game.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Adds a vanilla item, weapon, armor or accessory; raw id 0 to `0x13F`.
    Item(u16),
    /// Adds several copies of a vanilla item at once, such as the pack of
    /// three Batteries.
    ItemPack(ItemPack),
    /// Adds a vanilla materia; raw id 0 to `0x7F`.
    Materia(u8),
    /// Grants the Enemy Skill at index 0 through 23 to all Enemy Skill materia.
    EnemySkill(u8),
    /// Adds gil.
    Gil(u32),
    /// Adds Gold Saucer GP, up to the 10000 of the game.
    Gp(u16),
    /// Sets a vanilla key item; bit 0 to 63 of bank 1 bytes `0x40..0x47`.
    KeyItem(u8),
    /// Makes a character available in the PHS.
    Character(Character),
    /// Gives a vehicle.
    Vehicle(Vehicle),
    /// Gives an area key, which opens the world map entrances of the area.
    Key(AreaKey),
    /// Gives the next stable chocobo (green, blue, black, gold), which moves
    /// into a free stable on the next visit to the Chocobo Farm stables.
    ProgressiveChocobo,
    /// Counts towards the named goal.
    Goal(String),
    /// Counts the owned copies for randomizer systems that read the count,
    /// such as the Shinra Building key cards; the key item menu lists the
    /// item with this description.
    Counted(String),
    /// Teaches a limit.
    Limit(LimitRef),
    /// Teaches the next limit of the character, in level and slot order.
    ProgressiveLimit(Character),
    /// Springs a trap.
    Trap(Trap),
    /// Sets a field bank flag that original scripts read.
    Flag(SaveFlag),
    /// Adds the extended equipment with this key of the game's equipment
    /// data, such as `black_materia`.
    Equipment(String),
}

/// Describes an item of the item pools.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// Identifier for rules.
    pub key: String,
    /// Stable id; the Archipelago item id.
    pub id: u32,
    /// Display name; unique, because Archipelago names items by it.
    pub name: String,
    /// Pools that the item belongs to.
    pub categories: Vec<Category>,
    /// Rule over options under which the item opens checks and is placed like
    /// [`Category::Progression`], for example the materia of the merges;
    /// empty for never.
    #[serde(default)]
    pub progression_when: Option<String>,
    /// Number of copies in the pools.
    #[serde(default = "one")]
    pub count: u32,
    /// Range option that sets the number of copies instead of [`Self::count`].
    #[serde(default)]
    pub count_option: Option<String>,
    /// Rule over options that decides whether [`Self::count_option`] sets
    /// the number of copies; while it does not hold, [`Self::count`] does.
    /// Empty for always.
    #[serde(default)]
    pub count_when: Option<String>,
    /// Rule over options that decides whether the item enters the pool; empty for always.
    #[serde(default)]
    pub pool: Option<String>,
    /// Rule over options that makes the player own the item from the start,
    /// outside the pool; empty for never.
    #[serde(default)]
    pub start: Option<String>,
    /// What receiving the item does.
    pub effect: Effect,
    /// Field exits that stay locked while the player does not own the item, with
    /// `keys` on or off, such as the way into the Sleeping Forest for the
    /// Lunar Harp. Only [`Effect::KeyItem`] items list them; area keys list
    /// their exits in [`AreaKey::gateways`]. Each exit belongs to at most one
    /// item.
    #[serde(default)]
    pub gateways: Vec<KeyGateway>,
}

/// Returns 1, the default item count.
fn one() -> u32 {
    1
}

/// Lists the location kinds; each is a separate option.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocationKind {
    /// Chests, pickups, gifts and event rewards of field scripts.
    Original,
    /// Boss fight wins.
    Boss,
    /// First defeat of a listed enemy.
    Enemy,
    /// First successful theft from an enemy in a random encounter.
    EnemySteal,
    /// First finishing blow with Morph in a random encounter.
    EnemyMorph,
    /// First victory after an enemy uses the skill on the party.
    EnemySkill,
    /// Single-purchase shop slots.
    Shop,
    /// Minigame prizes.
    Minigame,
}

impl LocationKind {
    /// Returns the name that the definition files and the APWorld use.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Boss => "boss",
            Self::Enemy => "enemy",
            Self::EnemySteal => "enemy_steal",
            Self::EnemyMorph => "enemy_morph",
            Self::EnemySkill => "enemy_skill",
            Self::Shop => "shop",
            Self::Minigame => "minigame",
        }
    }
}

/// Names the field script site that reports a location.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    /// Field name from `maplist`.
    pub field: String,
    /// Entity name in the field.
    pub entity: String,
    /// Other entities of the field that give the same check, such as one
    /// entity per party leader.
    #[serde(default)]
    pub variants: Vec<String>,
    /// Other fields whose entity of the same name gives the same check, such
    /// as the chocobos of the Mideel stores.
    #[serde(default)]
    pub fields: Vec<String>,
    /// Position of the check among the `reward` operations of the entity in
    /// patch order, for an entity that gives several checks; 0 otherwise.
    #[serde(default)]
    pub reward: usize,
    /// Patch file under `randomizer/patches`, without the `.fpatch` extension.
    pub patch: String,
}

impl Site {
    /// Returns whether reward `reward` of the entity of the field, counted in
    /// patch order, reports this site.
    pub fn reported_by(&self, field: &str, entity: &str, reward: usize) -> bool {
        (self.field == field || self.fields.iter().any(|other| other == field))
            && (self.entity == entity || self.variants.iter().any(|variant| variant == entity))
            && self.reward == reward
    }
}

/// Names the battle of a boss or enemy location.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Battle {
    /// Formation id, 0 to 1023.
    pub formation: u16,
    /// Other formation ids, 0 to 1023, whose win gives the same check, such
    /// as the Yuffie formations that the level of the party selects.
    #[serde(default)]
    pub alternates: Vec<u16>,
    /// Field name or `world`, for formations that appear in several places.
    #[serde(default)]
    pub context: Option<String>,
    /// Whether the boss shuffle keeps the fight of a boss location at its
    /// site, such as Hundred Gunner, which interacts with its stage.
    #[serde(default)]
    pub fixed: bool,
    /// Toggle option that lets the boss shuffle move the fight, such as
    /// `boss_shuffle_ruby`; empty for a fight that needs no option of its own.
    #[serde(default)]
    pub shuffle_option: Option<String>,
}

impl Battle {
    /// Returns the formation and the alternate formations.
    pub fn formations(&self) -> impl Iterator<Item = u16> + '_ {
        iter::once(self.formation).chain(self.alternates.iter().copied())
    }
}

/// Names the enemies of an enemy location.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnemyCheck {
    /// Scene enemy IDs in ascending order. Any member can grant the group's
    /// reward through the action specified by the [`Binding`].
    pub enemies: Vec<u16>,
}

/// Names a single-purchase shop slot.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShopSlot {
    /// Shop id of the shop menu data.
    pub shop: u16,
    /// Slot number of the added single-purchase offers, from 0.
    pub slot: u8,
}

/// Describes how the game reports a location.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Binding {
    /// A patched field script sends `SIGNAL` with the location id.
    Site(Site),
    /// A win of a formation, for bosses.
    Battle(Battle),
    /// A defeat of an enemy of the check in any formation.
    Enemy(EnemyCheck),
    /// A successful theft from any enemy in the group.
    EnemySteal(EnemyCheck),
    /// A finishing blow with Morph on any member of the group.
    EnemyMorph(EnemyCheck),
    /// Enemy Skill index from 0 to 23 in the materia menu.
    EnemySkill(u8),
    /// A shop purchase.
    Shop(ShopSlot),
}

/// Describes a location that holds an item.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    /// Identifier for rules.
    pub key: String,
    /// Stable id; the Archipelago location id and the `SIGNAL` id of field
    /// sites, so at most 65535.
    pub id: u32,
    /// Display name; unique, because Archipelago names locations by it.
    pub name: String,
    /// Region key.
    pub region: String,
    /// Location kind.
    pub kind: LocationKind,
    /// Item key of the original reward, if any.
    #[serde(default)]
    pub vanilla: Option<String>,
    /// Rule inside the region; empty for none.
    #[serde(default)]
    pub requires: Option<String>,
    /// Counter group, such as `jenova`; goals count the checked locations of a group.
    #[serde(default)]
    pub group: Option<String>,
    /// Rule over options that decides whether the location is in the game,
    /// such as `option.character_yuffie` for a location that needs Yuffie;
    /// empty for always.
    #[serde(default)]
    pub pool: Option<String>,
    /// How the game reports the location.
    pub binding: Binding,
}

impl Location {
    /// Returns whether the boss shuffle moves the fight of the location: a
    /// boss location whose battle is not [`Battle::fixed`]. The fight also
    /// needs its [`Self::shuffle_option`].
    pub fn shuffled(&self) -> bool {
        self.kind == LocationKind::Boss
            && matches!(&self.binding, Binding::Battle(battle) if !battle.fixed)
    }

    /// Returns the option that must be on for the boss shuffle to move the
    /// fight ([`Battle::shuffle_option`]), if it has one.
    pub fn shuffle_option(&self) -> Option<&str> {
        match &self.binding {
            Binding::Battle(battle) => battle.shuffle_option.as_deref(),
            _ => None,
        }
    }

    /// Returns the display name without the `Boss: ` prefix of boss
    /// locations, such as `Demon Wall` for a boss site.
    pub fn short_name(&self) -> &str {
        self.name.strip_prefix("Boss: ").unwrap_or(&self.name)
    }
}

/// Describes a connection between regions.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exit {
    /// Destination region key.
    pub to: String,
    /// Rule of the connection; empty for none.
    #[serde(default)]
    pub requires: Option<String>,
}

/// Describes a region of the logic.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    /// Identifier for rules.
    pub key: String,
    /// Display name; unique, because Archipelago names regions by it.
    pub name: String,
    /// Tracker group, such as a town or dungeon.
    pub group: String,
    /// Whether the game starts in this region; exactly one region starts.
    /// The [`Start`] table of the definition sets it.
    #[serde(skip)]
    pub start: bool,
    /// Connections to other regions.
    #[serde(default, rename = "exit")]
    pub exits: Vec<Exit>,
    /// Field names from `maplist` whose random encounters the region
    /// reaches; `tools randomizer world` reads their encounter tables.
    #[serde(default)]
    pub fields: Vec<String>,
}

/// Describes an exit of a region that another file declares.
///
/// The parser appends it to the exits of the `from` region. A `from` key
/// that no region has is an error.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionExit {
    /// Source region key.
    pub from: String,
    /// Destination region key.
    pub to: String,
    /// Rule of the connection; empty for none.
    #[serde(default)]
    pub requires: Option<String>,
}

/// Describes a world map entrance of the entrance shuffle.
///
/// The shuffle maps each entrance (the trigger) to an entrance (the area):
/// the regions of [`Self::from`] of the trigger lead to the
/// [`Self::region`] of the area under the [`Self::requires`] rule of the
/// area, and that region leads back to the [`Self::arrival`] of the
/// trigger. Without the shuffle every entrance maps to itself.
///
/// An entrance without an arrival takes riders that the party cannot leave
/// at its arrival, such as the Buggy in the Corel desert: the party returns
/// on the vehicle that it came with, so the area adds no way back. The draw
/// gives such a trigger a closed area ([`closed_entrances`]), which no other
/// way enters.
///
/// [`closed_entrances`]: crate::generate::closed_entrances
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldEntrance {
    /// Field destination number, 1 to 64, as the world scripts number it.
    pub destination: u8,
    /// Display name.
    pub name: String,
    /// Keys of the regions that reach the trigger.
    pub from: Vec<String>,
    /// Logic region of the field side.
    pub region: String,
    /// Key of the land region of the arrival; absent when the party returns
    /// on the vehicle that it came with.
    #[serde(default)]
    pub arrival: Option<String>,
    /// Rule of entering the area, such as its area key; empty for none.
    #[serde(default)]
    pub requires: Option<String>,
}

/// Names the region where the game starts.
///
/// Exactly one definition file holds the table. The parser sets
/// [`Region::start`] of the region from it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// Start region key.
    pub region: String,
}

/// Describes a town where a game can begin.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartLocation {
    /// Identifier, a value of the `start_location` option.
    pub key: String,
    /// Logic region of the town.
    pub region: String,
    /// Area key item of the town. The player owns it from the start, so the
    /// party can come back after it leaves.
    pub area_key: String,
    /// Field name from `maplist` where the game begins.
    pub field: String,
    /// Start X position in field units.
    pub x: i16,
    /// Start Y position in field units.
    pub y: i16,
    /// Walkmesh triangle of the start position.
    pub triangle: u16,
    /// Facing in 256 steps per turn.
    pub facing: u8,
    /// Items that lead out of a town with few locations. An Archipelago game
    /// places one of them early in its own world; empty for a town that
    /// needs none.
    #[serde(default)]
    pub early: Vec<String>,
}

/// Holds the world map position where a vehicle item appears.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehiclePlace {
    /// Vehicle at the position.
    pub vehicle: Vehicle,
    /// Start locations with this position; empty for every start location
    /// that no other place of the vehicle lists.
    #[serde(default)]
    pub starts: Vec<String>,
    /// Mesh column and row on the world map.
    pub mesh: [i32; 2],
    /// Position inside the mesh in world units, X and Z.
    pub local: [i32; 2],
    /// Heading in native units, `0x1000` per turn.
    #[serde(default)]
    pub heading: u16,
}

/// Describes the world encounter areas that a world map region covers.
///
/// The logic does not use the table yet; it is the input for enemy checks
/// on the world map.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionEncounters {
    /// World map region key.
    pub region: String,
    /// Whether random encounters happen in the travel mode of the region:
    /// on foot and in the Buggy only.
    pub random: bool,
    /// Encounter areas 0 to 31 of the covered triangles that permit
    /// encounters, ascending.
    pub areas: Vec<u8>,
    /// Encounter areas of the covered triangles that permit encounters and
    /// carry the chocobo flag, ascending. Chocobo formations come only from
    /// them, on foot with the Chocobo Lure.
    pub chocobo_areas: Vec<u8>,
}

/// Describes a formation that random encounters of the logic regions contain.
///
/// [`Definition::parse`] gives each of its enemies the event
/// [`enemy_event_key`] in the start region.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Formation {
    /// Formation id of the scene data, 0 to 1023.
    pub id: u16,
    /// Enemy ids of the scene data that can die in the formation and in its
    /// chained formations.
    pub enemies: Vec<u16>,
    /// Whether no normal encounter slot without a rule holds the formation:
    /// only back, side or pincer attack slots, alternate or two-member world
    /// slots, or chocobo slots.
    #[serde(default)]
    pub special: bool,
    /// Whether a chocobo slot of the world map holds the formation.
    #[serde(default)]
    pub chocobo: bool,
    /// Rule over the options that keeps the formation in the enemy shuffle;
    /// absent for always. It names the options of the characters that every
    /// source needs, so that a formation of switched-off content takes no
    /// other formation and no other formation takes its sources.
    #[serde(default)]
    pub pool: Option<String>,
    /// Regions whose random encounters contain the formation; at least one.
    #[serde(rename = "source")]
    pub sources: Vec<EncounterSource>,
}

/// Rule that holds while random battles start: an encounter rate above 0 %.
///
/// The sources of every formation and the enemy check locations need it.
pub const RANDOM_BATTLES: &str = "option.encounter_rate >= 1";

/// Returns the key of the event of an enemy, such as `enemy_83`.
pub fn enemy_event_key(enemy: u16) -> String {
    format!("enemy_{enemy}")
}

/// Describes a fight that random encounters of the logic regions can start,
/// such as the Yuffie fight of the world map.
///
/// [`Definition::parse`] turns it into the event [`Fight::key`] in the start
/// region, whose rule holds when any source holds.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fight {
    /// Event key for rules, such as `yuffie_fight`.
    pub key: String,
    /// Display name of the event.
    pub name: String,
    /// Regions whose random encounters can start the fight; at least one.
    #[serde(rename = "source")]
    pub sources: Vec<EncounterSource>,
}

/// Names a region whose random encounters contain an enemy or a fight.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EncounterSource {
    /// Field of the encounter table. World map sources have no field.
    #[serde(default)]
    pub field: Option<String>,
    /// Region key.
    pub region: String,
    /// Rule inside the region, such as `chocobo_lure` for a wild chocobo
    /// formation; empty for none.
    #[serde(default)]
    pub requires: Option<String>,
}

/// Describes a logic event: a state that a rule can test once reached.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// Identifier for rules.
    pub key: String,
    /// Display name; Archipelago places it as a locked event item.
    pub name: String,
    /// Region key where the event happens.
    pub region: String,
    /// Rule inside the region; empty for none.
    #[serde(default)]
    pub requires: Option<String>,
    /// Rule over the options that keeps the event in the game; absent for
    /// always. An event of switched-off content does not exist, because
    /// Archipelago refuses an event that no item set reaches.
    #[serde(default)]
    pub pool: Option<String>,
}

/// Lists the value kinds of options.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OptionKind {
    /// On or off.
    Toggle {
        /// Default value.
        default: bool,
    },
    /// One of the named values.
    Choice {
        /// Values in display order.
        values: Vec<String>,
        /// Default value; one of `values`.
        default: String,
        /// Display names in the order of `values`; empty shows the values
        /// with a capital first letter.
        #[serde(default)]
        labels: Vec<String>,
    },
    /// An integer in a range.
    Range {
        /// Lowest value.
        min: i64,
        /// Highest value.
        max: i64,
        /// Default value.
        default: i64,
        /// Change per press in the options window.
        #[serde(default = "one_step")]
        step: i64,
        /// Display name of `min`, such as "Off"; absent shows the number.
        #[serde(default)]
        min_label: Option<String>,
    },
}

impl OptionKind {
    /// Returns the display names of the values of a choice, in the order of
    /// the values: the labels, else the values with a capital first letter.
    /// Other kinds have none.
    pub fn value_names(&self) -> Vec<String> {
        let Self::Choice { values, labels, .. } = self else {
            return Vec::new();
        };
        values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                labels
                    .get(index)
                    .cloned()
                    .unwrap_or_else(|| capitalized(value))
            })
            .collect()
    }
}

/// Returns the text with its first letter in upper case.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Returns `true`, the default of [`OptionDef::placement`].
fn placement_default() -> bool {
    true
}

/// Returns 1, the default range step.
fn one_step() -> i64 {
    1
}

/// Lists the pages of the options window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionPage {
    /// Goals and their sub-conditions.
    Goals,
    /// Start location and its random choice.
    Start,
    /// Location kinds and keys.
    Locations,
    /// EXP, gil and AP gains, enemy strength and the start level.
    Balance,
    /// Characters, the start roster, limits, equipment and materia.
    Party,
    /// Traps and hints.
    Extras,
}

impl OptionPage {
    /// Every page in display order.
    pub const ALL: [Self; 6] = [
        Self::Goals,
        Self::Start,
        Self::Locations,
        Self::Balance,
        Self::Party,
        Self::Extras,
    ];

    /// Returns the display name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Goals => "Goals",
            Self::Start => "Start",
            Self::Locations => "Locations",
            Self::Balance => "Balance",
            Self::Party => "Party",
            Self::Extras => "Extras",
        }
    }
}

/// Describes an option of a randomizer game.
#[derive(Clone, Debug, Deserialize)]
pub struct OptionDef {
    /// Identifier for rules.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Page of the options window.
    pub page: OptionPage,
    /// Help text of the options window.
    #[serde(default)]
    pub help: String,
    /// Help texts of a choice by value, in the order of the values; they
    /// replace [`Self::help`] for the selected value. Empty for none.
    #[serde(default)]
    pub value_help: Vec<String>,
    /// Rule over options that decides whether the options window shows the
    /// option, such as `option.jenova_hunt`; empty for always. A hidden
    /// option keeps its value.
    #[serde(default)]
    pub visible: Option<String>,
    /// Indent steps in the options window, for options that belong to the option above.
    #[serde(default)]
    pub indent: u8,
    /// Whether the option enters the placement of a seed; `true` by default.
    ///
    /// Options without an effect on the items and the logic, such as the
    /// music shuffle, set it to `false`. The seed generation then leaves
    /// them out, so their value does not change the placement of a seed.
    #[serde(default = "placement_default")]
    pub placement: bool,
    /// Value kind and default.
    #[serde(flatten)]
    pub kind: OptionKind,
}

/// Describes a field bank flag that a randomizer game sets at its start.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    /// Field bank, 1 to 5.
    pub bank: u8,
    /// Byte address in the bank.
    pub address: u8,
    /// Bit, 0 to 7.
    pub bit: u8,
    /// Scene or tutorial that the flag skips.
    pub reason: String,
}

/// Declares a location group that goals can count, such as `jenova`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    /// Identifier; rules count it as `<key>_defeated`.
    pub key: String,
    /// Display name.
    pub name: String,
}

/// Lists the sources of derived counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Derived {
    /// Reachable boss locations.
    Bosses,
    /// Reachable locations of the named group.
    Group(String),
    /// Owned character items.
    Characters,
}

/// Names a count that rules test like an item, derived from the reach.
#[derive(Clone, Debug)]
pub struct DerivedCount {
    /// Key that rules use: `boss_defeated`, `<group>_defeated` or `characters`.
    pub key: String,
    /// What the count counts.
    pub source: Derived,
}

/// Holds the tables of one definition file; every table is optional.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    item: Vec<Item>,
    #[serde(default)]
    location: Vec<Location>,
    #[serde(default)]
    region: Vec<Region>,
    #[serde(default)]
    event: Vec<Event>,
    #[serde(default)]
    exit: Vec<RegionExit>,
    start: Option<Start>,
    #[serde(default)]
    start_location: Vec<StartLocation>,
    #[serde(default)]
    vehicle_place: Vec<VehiclePlace>,
    #[serde(default)]
    encounter: Vec<RegionEncounters>,
    #[serde(default)]
    world_entrance: Vec<WorldEntrance>,
    #[serde(default)]
    formation: Vec<Formation>,
    #[serde(default)]
    fight: Vec<Fight>,
    #[serde(default)]
    option: Vec<OptionDef>,
    #[serde(default)]
    preset: Vec<Preset>,
    #[serde(default)]
    group: Vec<Group>,
    #[serde(default)]
    hint: Vec<HintSite>,
    #[serde(default)]
    joke: Vec<Joke>,
}

/// Describes a townsperson whose patched dialog tells a hint.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HintSite {
    /// Hint id, 1 to 5000; the patch sends `SIGNAL` [`HINT_SIGNAL_BASE`] plus it.
    pub id: u16,
    /// Identifier.
    pub key: String,
    /// Field name from `maplist`.
    pub field: String,
    /// Entity name in the field.
    pub entity: String,
    /// Patch file under `randomizer/patches`, without the `.fpatch` extension.
    pub patch: String,
}

/// Holds a joke hint text.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Joke {
    /// Text in English.
    pub text: String,
}

/// First `SIGNAL` id of the hint sites.
pub const HINT_SIGNAL_BASE: u16 = 60000;

/// First `SIGNAL` id of the chocobo stables, below the hint signals;
/// location ids stay below it.
pub const STABLE_SIGNAL_BASE: u16 = 59000;

/// First `SIGNAL` id of the signals that change the game state instead of
/// reporting a site, below the stable signals.
pub const STATE_SIGNAL_BASE: u16 = 58900;

/// Holds the whole randomizer definition.
#[derive(Clone, Debug, Default)]
pub struct Definition {
    /// Items in file order.
    pub items: Vec<Item>,
    /// Locations in file order.
    pub locations: Vec<Location>,
    /// Regions in file order.
    pub regions: Vec<Region>,
    /// Events in file order.
    pub events: Vec<Event>,
    /// Towns where a game can begin, in file order.
    pub start_locations: Vec<StartLocation>,
    /// World map positions of the vehicle items, in file order.
    pub vehicle_places: Vec<VehiclePlace>,
    /// Encounter areas of the world map regions, in file order.
    pub encounters: Vec<RegionEncounters>,
    /// World map entrances of the entrance shuffle, in file order.
    pub world_entrances: Vec<WorldEntrance>,
    /// Formations of the random encounters, in file order.
    pub formations: Vec<Formation>,
    /// Enemy ids of the formations, ascending, with the index of their event
    /// in [`Definition::events`].
    pub enemy_events: Vec<(u16, usize)>,
    /// Fights of the random encounters, in file order; [`Definition::events`]
    /// holds their events.
    pub fights: Vec<Fight>,
    /// Options in file order.
    pub options: Vec<OptionDef>,
    /// Start flags in file order.
    pub presets: Vec<Preset>,
    /// Location groups in file order.
    pub groups: Vec<Group>,
    /// Derived counts: bosses, characters and one per location group.
    pub derived: Vec<DerivedCount>,
    /// Hint sites in file order.
    pub hints: Vec<HintSite>,
    /// Joke hint texts in file order.
    pub jokes: Vec<String>,
    /// Version of the definition: FNV-1a over the file names and texts,
    /// without carriage returns. Archipelago slots carry it, so a game with
    /// another definition refuses the slot.
    pub version: u64,
}

impl Definition {
    /// Parses the definition files embedded in the crate.
    pub fn load() -> Result<Self> {
        Self::parse(FILES)
    }

    /// Parses definition files given as path and text.
    ///
    /// Fails when a [`RegionExit`] names an unknown source region, when
    /// not exactly one file holds a [`Start`] table that names a region, or
    /// when an [`Enemy`] or a [`Fight`] has no source.
    pub fn parse(files: &[(&str, &str)]) -> Result<Self> {
        let mut definition = Self::default();
        let mut exits = Vec::new();
        let mut starts = Vec::new();
        definition.version = 0xcbf2_9ce4_8422_2325;
        for (path, text) in files {
            for byte in path
                .bytes()
                .chain(text.bytes())
                .filter(|byte| *byte != b'\r')
            {
                definition.version =
                    (definition.version ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
            let file: File = toml_edit::de::from_str(text)
                .with_context(|| format!("randomizer definition {path}"))?;
            definition.items.extend(file.item);
            definition.locations.extend(file.location);
            definition.regions.extend(file.region);
            definition.events.extend(file.event);
            exits.extend(file.exit);
            starts.extend(file.start);
            definition.start_locations.extend(file.start_location);
            definition.vehicle_places.extend(file.vehicle_place);
            definition.encounters.extend(file.encounter);
            definition.world_entrances.extend(file.world_entrance);
            definition.formations.extend(file.formation);
            definition.fights.extend(file.fight);
            definition.options.extend(file.option);
            definition.presets.extend(file.preset);
            definition.groups.extend(file.group);
            definition.hints.extend(file.hint);
            definition
                .jokes
                .extend(file.joke.into_iter().map(|joke| joke.text));
        }
        for exit in exits {
            let region = definition
                .regions
                .iter_mut()
                .find(|region| region.key == exit.from)
                .with_context(|| format!("exit from unknown region {}", exit.from))?;
            region.exits.push(Exit {
                to: exit.to,
                requires: exit.requires,
            });
        }
        let [start] = starts.as_slice() else {
            bail!(
                "{} start tables; exactly one file names the start region",
                starts.len()
            );
        };
        let region = definition
            .regions
            .iter_mut()
            .find(|region| region.key == start.region)
            .with_context(|| format!("unknown start region {}", start.region))?;
        region.start = true;
        // The start region is always reachable, so the rule alone decides
        // the enemy and fight events.
        let rule = |sources: &[EncounterSource], owner: &str| {
            let parts: Vec<String> = sources
                .iter()
                .map(|source| match &source.requires {
                    Some(requires) => format!("region.{} & ({requires})", source.region),
                    None => format!("region.{}", source.region),
                })
                .collect();
            if parts.is_empty() {
                bail!("{owner} has no source");
            }
            Ok(parts.join(" | "))
        };
        let enemies: BTreeSet<u16> = definition
            .formations
            .iter()
            .flat_map(|formation| formation.enemies.iter().copied())
            .collect();
        for enemy in enemies {
            let formations: Vec<&Formation> = definition
                .formations
                .iter()
                .filter(|formation| formation.enemies.contains(&enemy))
                .collect();
            let parts = formations
                .iter()
                .map(|formation| {
                    rule(&formation.sources, &format!("formation {}", formation.id))
                        .map(|rule| format!("({rule})"))
                })
                .collect::<Result<Vec<_>>>()?;
            // The event exists while a formation of the enemy is in the game:
            // a formation without a pool rule always is.
            let pools: Option<BTreeSet<String>> = formations
                .iter()
                .map(|formation| formation.pool.as_ref().map(|pool| format!("({pool})")))
                .collect();
            definition
                .enemy_events
                .push((enemy, definition.events.len()));
            definition.events.push(Event {
                key: enemy_event_key(enemy),
                name: format!("Enemy {enemy}"),
                region: start.region.clone(),
                requires: Some(parts.join(" | ")),
                pool: pools.map(|pools| pools.into_iter().collect::<Vec<_>>().join(" | ")),
            });
        }
        for fight in &definition.fights {
            let requires = rule(&fight.sources, &format!("fight {}", fight.key))?;
            definition.events.push(Event {
                key: fight.key.clone(),
                name: fight.name.clone(),
                region: start.region.clone(),
                requires: Some(requires),
                pool: None,
            });
        }
        let groups: Vec<String> = definition
            .groups
            .iter()
            .map(|group| group.key.clone())
            .collect();
        definition.derived = [
            DerivedCount {
                key: "boss_defeated".to_string(),
                source: Derived::Bosses,
            },
            DerivedCount {
                key: "characters".to_string(),
                source: Derived::Characters,
            },
        ]
        .into_iter()
        .chain(groups.into_iter().map(|group| DerivedCount {
            key: format!("{group}_defeated"),
            source: Derived::Group(group),
        }))
        .collect();
        Ok(definition)
    }
}
