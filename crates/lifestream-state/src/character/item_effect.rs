//! Persistent item effects are staged before inventory consumption.
//!
//! Recovery transactions apply these changes to cloned records. Rejection
//! leaves both the authoritative character and the item stack unchanged.

use lifestream_formats::{
    kernel::kernel1::init::CharacterRecord, LimitAttackSlot, LimitLevel, StatusEffect,
};

/// Selects a permanent source bonus in character statistic points.
#[derive(Debug, Clone, Copy)]
pub enum SourceStat {
    /// Increases the Strength bonus.
    Strength,
    /// Increases the Vitality bonus.
    Vitality,
    /// Increases the Magic bonus.
    Magic,
    /// Increases the Spirit bonus.
    Spirit,
    /// Increases the Dexterity bonus.
    Dexterity,
    /// Increases the Luck bonus.
    Luck,
}

/// Selects a persistent character change accompanying an item charge.
pub enum CharacterItemEffect {
    /// Removes Sadness or applies Fury, rejecting existing Fury.
    Hyper,
    /// Removes Fury or applies Sadness, rejecting existing Sadness without Fury.
    Tranquilizer,
    /// Increases a permanent bonus by a point, rejecting its 255-point cap.
    Source(
        /// Persistent bonus selected by the item's effect definition.
        SourceStat,
    ),
    /// Learns the final Limit after exact prerequisite validation.
    FinalLimit {
        /// Catalog-assigned attacks required before learning the final Limit.
        prerequisites: Vec<(LimitLevel, LimitAttackSlot)>,
    },
}

impl CharacterItemEffect {
    /// Applies the effect to a staged record and reports whether it benefits the character.
    pub(crate) fn apply(&self, record: &mut CharacterRecord) -> bool {
        match self {
            Self::Hyper | Self::Tranquilizer => {
                let (added, removed) = if matches!(self, Self::Hyper) {
                    (StatusEffect::Fury, StatusEffect::Sadness)
                } else {
                    (StatusEffect::Sadness, StatusEffect::Fury)
                };
                if matches!(self, Self::Hyper) && record.status_effects.contains(&added) {
                    return false;
                }
                if record.status_effects.contains(&removed) {
                    record.status_effects.remove(&removed);
                } else if record.status_effects.contains(&added) {
                    return false;
                } else {
                    record.status_effects.insert(&added);
                }
                true
            }
            Self::Source(stat) => {
                let bonus = match stat {
                    SourceStat::Strength => &mut record.strength_bonus,
                    SourceStat::Vitality => &mut record.vitality_bonus,
                    SourceStat::Magic => &mut record.magic_bonus,
                    SourceStat::Spirit => &mut record.spirit_bonus,
                    SourceStat::Dexterity => &mut record.dexterity_bonus,
                    SourceStat::Luck => &mut record.luck_bonus,
                };
                let Some(increased) = bonus.checked_add(1) else {
                    return false;
                };
                *bonus = increased;
                true
            }
            Self::FinalLimit { prerequisites } => record.learn_final_limit(prerequisites),
        }
    }
}
