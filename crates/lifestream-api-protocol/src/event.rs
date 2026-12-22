//! Lists the events that the game reports.

use crate::state::Character;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Something that happened in the game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "name", rename_all = "snake_case")]
pub enum Event {
    /// A battle started.
    BattleStarted {
        /// Formation id of the original game.
        formation: u16,
        /// Names of the enemies, one entry per enemy.
        enemies: Vec<String>,
    },
    /// The party won the battle. Fights that follow each other without a
    /// break count as one battle.
    BattleWon {
        /// Formation id of the original game. The last one of fights that
        /// follow each other.
        formation: u16,
    },
    /// The battle ended without a victory and without a game over, for
    /// example because the party escaped.
    BattleLeft {
        /// Formation id of the original game.
        formation: u16,
    },
    /// A boss that counts as a randomizer location was defeated for the
    /// first time. Only in randomizer games.
    BossDefeated {
        /// Name of the randomizer location.
        location: String,
    },
    /// A party member died in battle.
    CharacterDied {
        /// Character who died.
        character: Character,
        /// Name that the player gave the character.
        character_name: String,
    },
    /// A party member used a limit break.
    LimitUsed {
        /// Character who used it.
        character: Character,
        /// Name that the player gave the character.
        character_name: String,
    },
    /// A party member reached a higher level.
    LevelUp {
        /// Character who reached it.
        character: Character,
        /// Name that the player gave the character.
        character_name: String,
        /// New level.
        level: u8,
    },
    /// The game over screen opened.
    GameOver,
    /// An item from another player arrived. Only in Archipelago games.
    ItemReceived {
        /// Name of the item.
        item: String,
        /// Name of the player who sent it.
        sender: String,
    },
    /// The player checked a randomizer location. Only in randomizer games.
    LocationChecked {
        /// Name of the location.
        location: String,
        /// Name of the item that the location gave; null when the item
        /// belongs to another player.
        item: Option<String>,
    },
    /// The player reached the goal of the randomizer game.
    GoalReached,
    /// A saved game was loaded or a new game began.
    GameLoaded,
}
