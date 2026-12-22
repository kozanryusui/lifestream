//! Lists the actions that a client can request.

use crate::state::Character;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Largest number of copies that one `give_item` action gives.
pub const MAX_ITEM_COUNT: u8 = 99;

/// Largest number of characters of a `show_message` text.
pub const MAX_MESSAGE_LENGTH: usize = 60;

/// Largest number of characters of a viewer name.
pub const MAX_VIEWER_LENGTH: usize = 25;

/// Largest number of characters of a character name.
pub const MAX_NAME_LENGTH: usize = 9;

/// An action with its parameters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "name", rename_all = "snake_case")]
pub enum Action {
    /// Springs a trap. A trap that needs a battle or the field waits for it.
    Trap {
        /// Trap to spring.
        trap: Trap,
    },
    /// Restores the HP and MP of the living party members.
    HealParty,
    /// Fills the limit gauges of the living party members.
    FillLimit,
    /// Gives gil. Waits for the field or the world map.
    GiveGil {
        /// Amount of gil.
        #[schemars(range(min = 1))]
        amount: u32,
    },
    /// Gives an item, a weapon, an armor or an accessory. Waits for the
    /// field or the world map. The game rejects items that the randomizer
    /// counts as progression.
    GiveItem {
        /// Item id of the original game, from 0 to 319: items from 0,
        /// weapons from 128, armor from 256, accessories from 288. The
        /// message `list` returns the ids with their names.
        #[schemars(range(min = 0, max = 319))]
        item: u16,
        /// Number of copies.
        #[serde(default = "one")]
        #[schemars(range(min = 1, max = 99))]
        count: u8,
    },
    /// Gives a materia without AP. Waits for the field or the world map. The
    /// game rejects materia that the randomizer counts as progression.
    GiveMateria {
        /// Materia id of the original game, from 0 to 90. The message
        /// `list` returns the ids with their names.
        #[schemars(range(min = 0, max = 90))]
        materia: u8,
    },
    /// Renames a character. Waits for the field or the world map.
    RenameCharacter {
        /// Character to rename.
        character: Character,
        /// New name. The game rejects letters that its font does not have.
        #[schemars(length(min = 1, max = 9))]
        new_name: String,
    },
    /// Shows a line of text in the corner of the screen.
    ShowMessage {
        /// Text to show.
        #[schemars(length(min = 1, max = 60))]
        text: String,
    },
    /// Plays a sound effect.
    PlaySound {
        /// Sound id of the original game.
        #[schemars(range(min = 1, max = 750))]
        sound: u16,
    },
}

/// Returns the default number of copies of `give_item`.
fn one() -> u8 {
    1
}

/// The traps of the randomizer. They also work in normal games.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Trap {
    /// Plays a loud or long sound.
    Sound,
    /// Inflicts Sadness on the party.
    Depression,
    /// Inflicts Fury on the party.
    Aggression,
    /// Cuts the HP of the party to a tenth.
    Damage,
    /// Empties the limit gauge of every character.
    LimitReset,
    /// Inflicts Frog in the current or next battle.
    Frog,
    /// Inflicts Mini in the current or next battle.
    Mini,
    /// Inflicts Poison in the current or next battle.
    Poison,
    /// Inflicts Slow in the current or next battle.
    Slow,
    /// Inflicts Confusion in the current or next battle.
    Confusion,
    /// Takes half of the gil on the field or the world map.
    GilTax,
    /// Takes AP from every materia on the field or the world map.
    ApDrain,
    /// Reverses the movement controls for 30 seconds.
    ReverseControls,
    /// Starts a battle with the enemies of the place.
    Encounter,
    /// Starts a battle with a Master Tonberry that the party cannot escape.
    Tonberry,
}

/// Names of the actions, as in the `name` field of [`Action`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActionName {
    /// Springs a trap.
    Trap,
    /// Restores HP and MP.
    HealParty,
    /// Fills the limit gauges.
    FillLimit,
    /// Gives gil.
    GiveGil,
    /// Gives an item, a weapon, an armor or an accessory.
    GiveItem,
    /// Gives a materia.
    GiveMateria,
    /// Renames a character.
    RenameCharacter,
    /// Shows a line of text.
    ShowMessage,
    /// Plays a sound effect.
    PlaySound,
}

impl ActionName {
    /// Every action name.
    pub const ALL: [Self; 9] = [
        Self::Trap,
        Self::HealParty,
        Self::FillLimit,
        Self::GiveGil,
        Self::GiveItem,
        Self::GiveMateria,
        Self::RenameCharacter,
        Self::ShowMessage,
        Self::PlaySound,
    ];
}

impl Action {
    /// Returns the name of the action.
    pub fn name(&self) -> ActionName {
        match self {
            Self::Trap { .. } => ActionName::Trap,
            Self::HealParty => ActionName::HealParty,
            Self::FillLimit => ActionName::FillLimit,
            Self::GiveGil { .. } => ActionName::GiveGil,
            Self::GiveItem { .. } => ActionName::GiveItem,
            Self::GiveMateria { .. } => ActionName::GiveMateria,
            Self::RenameCharacter { .. } => ActionName::RenameCharacter,
            Self::ShowMessage { .. } => ActionName::ShowMessage,
            Self::PlaySound { .. } => ActionName::PlaySound,
        }
    }
}
