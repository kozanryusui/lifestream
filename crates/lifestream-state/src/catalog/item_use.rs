//! Explicit field-menu item effects live here.
//!
//! Inventory identities select effects independently of battle attack records.
//! Context permissions and recipient eligibility are checked during execution.

use crate::SourceStat;
use lifestream_formats::{CharacterId, ItemId};

/// Describes an item's field-menu behavior.
#[derive(Debug)]
pub enum ItemMenuEffect {
    /// Restores fixed HP and MP amounts to a living character.
    Restore {
        /// HP points supplied by the item.
        hp: u32,
        /// MP points supplied by the item.
        mp: u32,
    },
    /// Restores the living party's HP and MP.
    RestoreParty,
    /// Restores the living party when saving is enabled.
    Tent,
    /// Revives a knocked-out character with a quarter of maximum HP.
    Revive,
    /// Removes Sadness or applies Fury.
    Hyper,
    /// Removes Fury or applies Sadness.
    Tranquilizer,
    /// Increases the designated permanent stat bonus.
    Source(
        /// Permanent bonus selected by the item's inventory identity.
        SourceStat,
    ),
    /// Teaches the designated character's final Limit.
    FinalLimit(
        /// Playable identity permitted to learn the manual's attack.
        CharacterId,
    ),
    /// Requests field confirmation and closes the party menu.
    SaveCrystal,
}

impl ItemMenuEffect {
    /// Resolves executable-defined menu behavior for a unified inventory identity.
    pub(super) fn for_item(id: &ItemId) -> Option<Self> {
        Some(match id.raw() {
            0 => Self::Restore { hp: 100, mp: 0 },
            1 => Self::Restore { hp: 500, mp: 0 },
            2 => Self::Restore { hp: 10000, mp: 0 },
            3 => Self::Restore { hp: 0, mp: 100 },
            4 => Self::Restore { hp: 0, mp: 10000 },
            5 => Self::Restore {
                hp: 10000,
                mp: 10000,
            },
            6 => Self::RestoreParty,
            7 => Self::Revive,
            0x0d => Self::Hyper,
            0x0e => Self::Tranquilizer,
            0x46 => Self::Tent,
            0x47 => Self::Source(SourceStat::Strength),
            0x48 => Self::Source(SourceStat::Vitality),
            0x49 => Self::Source(SourceStat::Magic),
            0x4a => Self::Source(SourceStat::Spirit),
            0x4b => Self::Source(SourceStat::Dexterity),
            0x4c => Self::Source(SourceStat::Luck),
            0x57 => Self::FinalLimit(CharacterId::Cloud),
            0x58 => Self::FinalLimit(CharacterId::Barret),
            0x59 => Self::FinalLimit(CharacterId::Tifa),
            0x5a => Self::FinalLimit(CharacterId::Aeris),
            0x5b => Self::FinalLimit(CharacterId::RedXIII),
            0x5c => Self::FinalLimit(CharacterId::Yuffie),
            0x5d => Self::FinalLimit(CharacterId::Vincent),
            0x5e => Self::FinalLimit(CharacterId::Cid),
            0x62 => Self::SaveCrystal,
            _ => return None,
        })
    }
}
