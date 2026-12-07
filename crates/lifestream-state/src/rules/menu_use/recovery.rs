//! Recipient eligibility and bounded HP/MP recovery live here.
//!
//! Action dispatchers calculate amounts before selecting recipients. Recovery
//! itself needs no caster, allowing spell and item actions to use these rules.

use crate::character_state::CharacterState;

use std::num::NonZeroU16;

/// Describes recovery after source-specific formulas have been evaluated.
pub(super) enum Recovery {
    /// Restores points to living recipients, clamped to their resolved maxima.
    Restore {
        /// HP points granted by the action.
        hp: u32,
        /// MP points granted by the action.
        mp: u32,
    },
    /// Revives a zero-HP recipient by a fixed number of HP points.
    Revive(
        /// HP points restored before clamping to the recipient maximum.
        u32,
    ),
    /// Revives a zero-HP recipient using its own maximum HP and this divisor.
    ReviveFraction(
        /// Nonzero divisor applied to the recipient's maximum HP points.
        NonZeroU16,
    ),
}

impl Recovery {
    /// Returns resulting HP and MP points without consuming an action's resources.
    pub(super) fn apply(&self, target: &CharacterState) -> (u16, u16) {
        let dead = target.hp_current == 0;
        let (hp, mp) = match self {
            Self::Restore { hp, mp } if !dead => (*hp, *mp),
            Self::Revive(hp) if dead => (*hp, 0),
            Self::ReviveFraction(divisor) if dead => (u32::from(target.hp_max / divisor.get()), 0),
            _ => (0, 0),
        };
        (
            u32::from(target.hp_current)
                .saturating_add(hp)
                .min(u32::from(target.hp_max)) as u16,
            u32::from(target.mp_current)
                .saturating_add(mp)
                .min(u32::from(target.mp_max)) as u16,
        )
    }
}
