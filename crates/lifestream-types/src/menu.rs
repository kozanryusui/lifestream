//! Scripted menu requests and their parameters.

use lifestream_formats::CharacterId;

/// Identifies a menu, minigame or loadout operation that a script requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuType {
    /// Credits screen.
    Credits,
    /// Character naming screen.
    NameEntry { target: NameEntryTarget },
    /// Party select screen with a typed mode.
    PartySelect { mode: PartySelectMode },
    /// Shop screen.
    Shop { shop_id: u8 },
    /// Main menu screen.
    MainMenu,
    /// Save screen.
    Save,
    /// Remove all materia from Yuffie event.
    YuffieMateriaSteal,
    /// Restore the Yuffie-stolen materia pool back into loadouts or inventory.
    YuffieMateriaRestore,
    /// Capture and strip Cloud's temporary loadout.
    StoreCloudLoadout,
    /// Restore Cloud's previously captured temporary loadout.
    RestoreCloudLoadout,
    /// Return a character's loadout (except weapon and armor) to inventory.
    UnequipCharacterLoadout { character: CharacterId },
    /// Abort the current field movie loop.
    AbortMovie,
    /// Apply bike minigame HP carry-over ratios.
    ApplyBikeHpRatios,
    /// Check whether the party owns the materia of a materia set.
    CheckMasteredMateria { materia_type: MateriaType },
    /// Exchange the materia of a materia set for its reward materia.
    GiveMasterMateria { materia_type: MateriaType },
    /// Cache the levels of the available characters for the final battle AI.
    CacheActiveCharacterLevels,
    /// Explicit sync point used after special menu work, effect unknown.
    MenuSyncPoint,
}

/// Required final party size of a standard party select.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartySelectPartySize {
    /// Require one final party member.
    One,
    /// Require two final party members.
    Two,
    /// Require three final party members.
    Three,
}

impl PartySelectPartySize {
    /// Builds a party size from a raw byte.
    pub fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            1 => Some(Self::One),
            2 => Some(Self::Two),
            0 | 3 => Some(Self::Three),
            _ => None,
        }
    }
}

/// Required final party size of a three-group party select.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitThreeGroupsPartySize {
    /// Require two final party members.
    Two,
    /// Require three final party members.
    Three,
}

impl SplitThreeGroupsPartySize {
    /// Builds a party size from a raw byte.
    pub fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            6 | 7 => Some(Self::Three),
            8 => Some(Self::Two),
            _ => None,
        }
    }
}

/// Selects the party-select flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartySelectMode {
    /// Standard party select with an exact required size.
    Standard { required_size: PartySelectPartySize },
    /// Selects three current members with two-group instructions; scripts store subsequent groups.
    SplitIntoTwoGroups,
    /// Split allies into three groups, requiring either two or three members.
    SplitIntoThreeGroups {
        required_size: SplitThreeGroupsPartySize,
    },
}

impl PartySelectMode {
    /// Builds a party-select mode from a raw byte.
    pub fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0..=3 => Some(Self::Standard {
                required_size: PartySelectPartySize::from_raw(raw)?,
            }),
            4 | 5 => Some(Self::SplitIntoTwoGroups),
            6..=8 => Some(Self::SplitIntoThreeGroups {
                required_size: SplitThreeGroupsPartySize::from_raw(raw)?,
            }),
            _ => None,
        }
    }
}

/// Names the entity that a [`MenuType::NameEntry`] renames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameEntryTarget {
    /// Character name entry.
    Character(CharacterId),
    /// Chocobo naming entry (`0x64`).
    Chocobo,
}

impl NameEntryTarget {
    /// Builds a typed value from a raw byte.
    ///
    /// Returns `None` if the value is not a valid character id or `0x64`
    /// (chocobo).
    pub fn from_raw(raw: u8) -> Option<Self> {
        if raw == 0x64 {
            return Some(Self::Chocobo);
        }

        CharacterId::from_raw(raw).map(Self::Character)
    }
}

/// Selects the materia set of the mastered-materia check and reward requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MateriaType {
    /// Raw 0: mastered magic materia, rewarded with Master Magic.
    Magic,
    /// Raw 1: mastered summon materia, rewarded with Master Summon.
    Summon,
    /// Raw 2: mastered command materia, rewarded with Master Command.
    Command,
    /// Raw 3: Bahamut and Neo Bahamut at any AP, rewarded with Bahamut ZERO.
    Bahamut,
}

impl MateriaType {
    /// Builds a typed value from a raw byte.
    pub fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Magic),
            1 => Some(Self::Summon),
            2 => Some(Self::Command),
            3 => Some(Self::Bahamut),
            _ => None,
        }
    }
}
