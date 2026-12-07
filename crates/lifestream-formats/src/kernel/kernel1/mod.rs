//! Parser for the primary kernel archive (`KERNEL.BIN`).
//!
//! KERNEL.BIN is a sequence of gzip-compressed sections, each preceded by a
//! 6-byte header: `u16` compressed length, `u16` uncompressed length, and
//! `u16` [`KernelSectionType`](crate::kernel::kernel1::archive::KernelSectionType). A four-byte zero padding suffix follows the
//! final section.
//!
//! # Sections
//!
//! | Type | Module | Content |
//! |------|--------|---------|
//! | `Command` | [`command`] | Battle command definitions (Attack, Magic, Item, etc.) |
//! | `Attack` | [`attack`] | All attack/ability stat blocks (also used by `scene.bin`) |
//! | `Character` | [`character`] | Base stats and growth curves for playable characters |
//! | `Init` | [`init`] | Initial party and inventory setup data |
//! | `Item` | [`item`] | Consumable item definitions |
//! | `Weapon` | [`weapon`] | Weapon stats, materia slots, and equip restrictions |
//! | `Armor` | [`armor`] | Armor stats, materia slots, and equip restrictions |
//! | `Accessory` | [`accessory`] | Accessory stats and equip restrictions |
//! | `Materia` | [`materia`] | Materia types, AP curves, and linked abilities |
//!
//! Parser-specific bitfields and enums live in [`types`]. Canonical elements,
//! status effects, statistics, and equipment effects come from the game-domain
//! modules re-exported by [`crate`].
mod accessory;
mod archive;
mod armor;
pub mod attack;
mod character;
mod command;
mod equipment_effects;
pub mod init;
mod item;
mod materia;
mod parser;
pub mod raw;
pub mod types;
mod weapon;

pub use accessory::Accessory;
pub use armor::Armor;
pub use attack::{Attack, AttackRecord};
pub use character::{
    CharacterData, JoinLevelRule, LimitThresholds, MagicMenuPosition, StatCurve, StatCurveSection,
};
pub use command::Command;
pub use item::Item;
pub use materia::{CharacterEffect, Materia, MateriaEffect, Support};
pub use types::{GrowthRate, MateriaSlotType};
pub use weapon::{Weapon, WeaponModel};

use init::CharacterRecord;

use crate::{
    CharacterId, ItemSlot, MateriaInstance, CHARACTER_RECORD_COUNT, ITEM_SLOT_COUNT,
    PARTY_MATERIA_SLOT_COUNT, PARTY_SLOT_COUNT, STOLEN_MATERIA_SLOT_COUNT,
};

/// Number of battle command records.
pub const COMMAND_COUNT: usize = 32;
/// Number of attack and ability records.
pub const ATTACK_COUNT: usize = 128;
/// Number of item records.
pub const ITEM_COUNT: usize = 128;
/// Number of weapon records.
pub const WEAPON_COUNT: usize = 128;
/// Number of armor records.
pub const ARMOR_COUNT: usize = 32;
/// Number of accessory records.
pub const ACCESSORY_COUNT: usize = 32;
/// Number of materia records.
pub const MATERIA_COUNT: usize = 96;

/// Representation of the KERNEL.BIN archive.
pub struct Kernel1 {
    /// Battle command definitions.
    pub commands: [Command; COMMAND_COUNT],
    /// Attack and ability definitions.
    pub attacks: [Attack; ATTACK_COUNT],
    /// Item records.
    pub items: [Item; ITEM_COUNT],
    /// Weapon records.
    pub weapons: [Weapon; WEAPON_COUNT],
    /// Armor records.
    pub armor: [Armor; ARMOR_COUNT],
    /// Accessory records.
    pub accessories: [Accessory; ACCESSORY_COUNT],
    /// Materia records.
    pub materia: [Materia; MATERIA_COUNT],
    /// Per-character base data blocks.
    pub character_data: [CharacterData; CHARACTER_RECORD_COUNT],
    /// Bonus statistic values applied by character level.
    pub bonuses_stats: [u8; 12],
    /// Bonus HP values applied by character level.
    pub bonuses_hp: [u8; 12],
    /// Bonus MP values applied by character level.
    pub bonuses_mp: [u8; 12],
    /// Statistic curve tables referenced by [`Self::character_data`].
    pub stat_curves: [StatCurve; 64],
    /// Party AI arena bytes containing twelve root groups and their script-kind data.
    pub character_ai_data: [u8; 2048],
    /// Random-byte permutation used by growth and battle calculations.
    pub random_byte_table: [u8; 256],
    /// First scene-record block index for each compressed scene chunk.
    pub scene_bin_chunk_first_block_indices: [u8; 64],
    /// Magic menu positions of the ability records; `None` leaves an ability out of the menu.
    pub magic_menu_order_positions: [Option<MagicMenuPosition>; 56],
    /// Initial playable-character records.
    pub initial_character_records: [CharacterRecord; CHARACTER_RECORD_COUNT],
    /// Initial party-slot identities.
    pub initial_party_slots: [CharacterId; PARTY_SLOT_COUNT],
    /// Initial item inventory positions.
    pub initial_items: [ItemSlot; ITEM_SLOT_COUNT],
    /// Initial party materia.
    pub initial_materia: [Option<MateriaInstance>; PARTY_MATERIA_SLOT_COUNT],
    /// Initial Yuffie-stolen materia.
    pub initial_stolen_materia: [Option<MateriaInstance>; STOLEN_MATERIA_SLOT_COUNT],
    /// Initial reserved bytes following the stolen materia positions.
    pub initial_reserved_after_stolen_materia: [u8; 32],
    /// Initial gil amount in gil units.
    pub initial_gil: u32,
    /// Initial play time in seconds.
    pub initial_playtime_seconds: u32,
    /// Initial countdown time in seconds.
    pub initial_countdown_seconds: u32,
    /// Initial play-time subsecond value.
    pub initial_playtime_fraction: u32,
    /// Initial countdown subsecond value.
    pub initial_countdown_fraction: u32,
}
