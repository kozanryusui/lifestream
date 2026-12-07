//! Retains spell support, summon uses and support triggers throughout an actor's battle lifetime.
//!
//! Party construction initializes counters from the character's resolved loadout.
//! Action preparation consumes group-cast, Mega All command and summon uses after admission. Counters
//! survive action cancellation and reset when a new battle constructs the actor.

use lifestream_state::character_state::SupportTrigger;

use bevy::prelude::*;
use lifestream_formats::{Command, MagicId, SummonId};

/// Holds the Enemy Skills of a party member with Enemy Skill materia equipped.
///
/// Party construction combines the learned skills of every equipped Enemy Skill
/// materia. Resolution adds a skill when an enemy uses it on the member; the
/// menu lists it once the action that taught it ends. Ending writes the skills
/// learned in battle to every equipped Enemy Skill materia.
#[derive(Component)]
pub(crate) struct EnemySkills {
    /// Actor-owned 24-bit mask of learned skills; bit `n` is kernel attack `0x48 + n`.
    pub(in crate::mechanics) learned: u32,
    /// Construction-time mask, retained to find the skills learned in battle.
    pub initial: u32,
    /// Mask of skills the menu lists and submission accepts, same bit layout as
    /// [`EnemySkills::learned`]; [`crate::status::settle`] copies the learned
    /// mask at each action boundary.
    pub listed: u32,
}

/// Holds a party member's counter, Final Attack and Sneak Attack entries for the accepted battle.
///
/// Party construction copies the entries from the loadout. Final Attack decrements
/// an entry's remaining uses each time it fires; chances never change.
#[derive(Component)]
pub(crate) struct SupportTriggers {
    /// Actor-owned entries in materia resolution order.
    pub entries: Vec<SupportTrigger>,
    /// Holds the battle-start Sneak Attack check; the check clears it once.
    pub opening: bool,
}

/// Holds remaining All uses for learned spells and remaining summon uses in the accepted battle.
#[derive(Component)]
pub(crate) struct SpellSupport {
    /// Actor-owned counters in learned ability order, with unique spell identities.
    pub spells: Vec<SpellUses>,
    /// Actor-owned counters in learned ability order, with unique summon identities.
    pub summons: Vec<SummonUses>,
    /// Actor-owned Mega All uses of the Steal, Sense, Morph, D.Blow, Manipulate
    /// and Mug commands, one entry per command in the command list.
    pub commands: Vec<CommandUses>,
}

/// Associates a command with its remaining Mega All group uses.
pub(crate) struct CommandUses {
    /// Loadout-owned command.
    pub command: Command,
    /// Actor-owned group uses remaining; a group use of the command decrements it.
    pub all: u8,
}

/// Reports whether Mega All lets `command` target a group.
pub(crate) fn mega_all_command(command: &Command) -> bool {
    matches!(
        command,
        Command::Steal
            | Command::Sense
            | Command::Morph
            | Command::Deathblow
            | Command::Manipulate
            | Command::Mug
    )
}

/// Associates a learned summon with its remaining battle uses.
pub(crate) struct SummonUses {
    /// Loadout-owned summon identity, stable until actor replacement or scene teardown.
    pub summon: SummonId,
    /// Actor-owned uses remaining; [`UNLIMITED_USES`](lifestream_state::character_state::UNLIMITED_USES) never decrements.
    pub remaining: u8,
    /// Actor-owned Quadra Magic uses remaining; a quadrupled call spends one instead of a summon use.
    pub quadra: u8,
}

/// Associates a learned spell with its remaining group-cast allowance.
pub(crate) struct SpellUses {
    /// Loadout-owned spell identity, stable until actor replacement or scene teardown.
    pub ability: MagicId,
    /// Actor-owned All uses remaining; successful group casting decrements this count.
    pub all: u8,
    /// Actor-owned Quadra Magic uses remaining; a quadrupled cast spends one instead of All.
    pub quadra: u8,
}
