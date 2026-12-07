//! Owned character state resolved from persistent memory and the gameplay catalog lives here.
//!
//! Reads take a memory snapshot and resolve equipment, materia, and statistics
//! without committing changes. Menus consume this state; gameplay transactions
//! explicitly commit derived vitals after mutations. Battle actors can retain
//! a state as their initial conditions without borrowing memory or the catalog.

mod abilities;
mod ability_state;
mod affinities;
mod encounter;
pub mod growth;
mod materia;
mod resolve;
mod stats;
mod trigger;

use crate::catalog::MateriaSupportEffect;
pub use ability_state::{CharacterAbility, UNLIMITED_USES};
pub use encounter::{party_has_underwater, EncounterModifiers};
pub use materia::EquippedMateria;
pub use stats::character_derived_vitals;
pub use trigger::{SupportTrigger, TriggerAction, TriggerOccasion, MAX_TRIGGERS};

use crate::catalog::EquipmentDefinition;
use lifestream_formats::{
    common::text::Character, CharacterId, CharacterRow, CharacterStatusEffects, Command,
    EquipmentEffects, LimitAttackSlot, LimitLevel,
};

/// Holds resolved character data authoritative at the time of extraction.
#[derive(Debug, Clone)]
pub struct CharacterState {
    /// Requested playable identity used for persistent transactions.
    pub identity: CharacterId,
    /// Character identity supplied by the record for portraits and kernel assignments.
    pub character_id: CharacterId,
    /// Decoded character name supplied by memory.
    pub name: Vec<Character>,
    /// Experience level supplied by memory.
    pub level: u8,
    /// Persistent statuses carried outside battle.
    pub status_effects: CharacterStatusEffects,
    /// Formation row supplied by memory.
    pub row: CharacterRow,
    /// Current HP in points, clamped to the resolved maximum.
    pub hp_current: u16,
    /// Resolved maximum HP in points.
    pub hp_max: u16,
    /// Current MP in points, clamped to the resolved maximum.
    pub mp_current: u16,
    /// Resolved maximum MP in points; HP/MP exchange can exceed 999.
    pub mp_max: u16,
    /// Accumulated experience points supplied by memory.
    pub exp_current: u32,
    /// Remaining experience points to the next level.
    pub exp_to_next: u32,
    /// Experience gauge fill in logical pixels, limited to 58.
    pub level_progress_bar: u8,
    /// Selected Limit level in the range 1 through 4.
    pub limit_level: u8,
    /// Limit gauge amount in the range 0 through 255.
    pub limit_bar_status: u8,
    /// Learned Limit identities supplied by memory.
    pub learned_limits: Vec<(LimitLevel, LimitAttackSlot)>,
    /// Persistent defeated-enemy count used by Limit progression.
    pub kill_count: u16,
    /// Persistent first-attack usage counts for Limit levels 1 through 3.
    pub limit_usage_count: [u16; 3],
    /// Equipped weapon definition resolved from the catalog.
    pub weapon: EquipmentDefinition,
    /// Equipped armor definition resolved from the catalog.
    pub armor: EquipmentDefinition,
    /// Equipped accessory definition, absent when unequipped.
    pub accessory: Option<EquipmentDefinition>,
    /// Materia instances at the weapon's eight positions.
    pub materia_weapon: [Option<EquippedMateria>; 8],
    /// Materia instances at the armor's eight positions.
    pub materia_armor: [Option<EquippedMateria>; 8],
    /// Resolved attributes and combat values in statistic points.
    pub stats: CharacterStats,
    /// Combined equipment and linked-materia affinities and special effects.
    pub effects: EquipmentEffects,
    /// Long Range materia is equipped; physical attacks reach enemies in rows past 15.
    pub long_range: bool,
    /// Learned abilities in equipment scan order, without duplicates.
    pub abilities: Vec<CharacterAbility>,
    /// Battle command cells in column-major order, including reserved holes.
    pub commands: Vec<Option<Command>>,
    /// Support effects that a support materia paired with Master Command gives every command.
    ///
    /// Only HP Absorb, MP Absorb, Steal as Well and Added Cut apply; they reach
    /// Attack and Item as well as the commands that Master Command adds.
    pub command_support: Vec<MateriaSupportEffect>,
    /// Counter, Final Attack and Sneak Attack entries, at most [`MAX_TRIGGERS`].
    pub triggers: Vec<SupportTrigger>,
    /// Whether the character's kernel party AI scripts run in battle.
    ///
    /// [`Self::resolve`] sets it. [`Self::read`] clears it for the playable
    /// Sephiroth: his scripts make the flashback guest AI-controlled and
    /// immune to damage.
    pub kernel_scripts: bool,
}

/// Holds resolved attributes and combat values after equipment and materia.
#[derive(Debug, Clone, Default)]
pub struct CharacterStats {
    /// Strength in points, capped at 255.
    pub strength: u16,
    /// Vitality in points, capped at 255.
    pub vitality: u16,
    /// Magic in points, capped at 255.
    pub magic: u16,
    /// Spirit in points, capped at 255.
    pub spirit: u16,
    /// Dexterity in points, capped at 255.
    pub dexterity: u16,
    /// Luck in points, capped at 255.
    pub luck: u16,
    /// Strength plus modified weapon power, capped at 255.
    pub attack: u16,
    /// Weapon hit chance in percentage points.
    pub attack_percent: u16,
    /// Vitality plus modified armor defense, capped at 255.
    pub defense: u16,
    /// Dexterity/4 plus armor physical dodge in percentage points.
    pub defense_percent: u16,
    /// Magical attack power in points, capped at 255.
    pub magic_attack: u16,
    /// Spirit plus armor magic defense, capped at 255.
    pub magic_defense: u16,
    /// Armor magical dodge in percentage points.
    pub magic_defense_percent: u16,
}
