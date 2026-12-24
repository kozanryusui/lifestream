//! Converts the stats of scaled enemies for their battle scripts.
//!
//! Battle scripts compare HP with fixed amounts, and add, subtract and store
//! fixed stat values. All of them fit the values of the scene data. A scaled
//! enemy keeps its [`ScriptStats`], so its scripts read and write in the range
//! of the scene data while the battle uses the scaled values.

use super::state::{CombatStats, Vitals};

use bevy::prelude::*;

/// Defense at which an attack does no more than 1 damage.
const DEFENSE_LIMIT: u32 = 512;

/// Highest value of the stats that scripts access as one byte.
const BYTE_LIMIT: u32 = 255;

/// Holds the ranges in which the scripts of a scaled enemy see its stats.
#[derive(Component, Debug, Clone)]
pub(crate) struct ScriptStats {
    /// Range of HP and maximum HP.
    pub hp: StatRange,
    /// Range of Strength.
    pub attack: StatRange,
    /// Range of Magic.
    pub magic: StatRange,
    /// Range of Dexterity.
    pub dexterity: StatRange,
    /// Range of Defense.
    pub defense: StatRange,
    /// Range of Magic Defense.
    pub magic_defense: StatRange,
}

impl ScriptStats {
    /// Compares the starting values of the scene data with the scaled ones.
    pub(crate) fn new(scene: (&Vitals, &CombatStats), scaled: (&Vitals, &CombatStats)) -> Self {
        let range = |stat: fn(&CombatStats) -> u16, limit| StatRange {
            scene: u32::from(stat(scene.1)),
            scaled: u32::from(stat(scaled.1)),
            limit,
        };
        Self {
            hp: StatRange {
                scene: scene.0.hp_max,
                scaled: scaled.0.hp_max,
                limit: None,
            },
            attack: range(|stats| stats.attack, Some(BYTE_LIMIT)),
            magic: range(|stats| stats.magic, None),
            dexterity: range(|stats| stats.dexterity, Some(BYTE_LIMIT)),
            defense: range(|stats| stats.defense, Some(DEFENSE_LIMIT)),
            magic_defense: range(|stats| stats.magic_defense, Some(DEFENSE_LIMIT)),
        }
    }
}

/// Maps a stat between the scene data and the scaled enemy.
///
/// Zero and the starting value map to each other, with even steps between
/// them. Above the starting value the steps lead to `limit`, which both sides
/// share, or continue without one.
#[derive(Debug, Clone)]
pub(crate) struct StatRange {
    /// Starting value in the scene data.
    pub scene: u32,
    /// Starting value after scaling.
    pub scaled: u32,
    /// Value with the same meaning at every scaling, such as full defense.
    pub limit: Option<u32>,
}

impl StatRange {
    /// Returns the value that scripts see for the live `value`.
    ///
    /// Below the starting value this is the least value that [`Self::live`]
    /// converts to `value` or more, so HP at a script limit stay within the
    /// limit after the save.
    pub(crate) fn script(&self, value: u32) -> u32 {
        if self.scene == self.scaled || self.scene == 0 || self.scaled == 0 {
            return value;
        }
        // Scripts also subtract fixed amounts from the full starting value.
        if value == self.scaled {
            return self.scene;
        }
        if let Some(converted) = above(value, self.scaled, self.scene, self.limit) {
            return converted;
        }
        let Some(below) = value.checked_sub(1) else {
            return 0;
        };
        let script = u64::from(below) * u64::from(self.scene) / u64::from(self.scaled) + 1;
        u32::try_from(script).unwrap_or(u32::MAX)
    }

    /// Returns the live value for the `value` that a script wrote, rounded up.
    pub(crate) fn live(&self, value: u32) -> u32 {
        if self.scene == self.scaled || self.scene == 0 || self.scaled == 0 {
            return value;
        }
        if let Some(converted) = above(value, self.scene, self.scaled, self.limit) {
            return converted;
        }
        let live = (u64::from(value) * u64::from(self.scaled)).div_ceil(u64::from(self.scene));
        u32::try_from(live).unwrap_or(u32::MAX)
    }
}

/// Converts a `value` between the start `from` and `limit` to the steps
/// between the start `to` and `limit`.
///
/// Returns `None` for values up to `from` and without a limit above both
/// starts. Values from the limit on stay as they are.
fn above(value: u32, from: u32, to: u32, limit: Option<u32>) -> Option<u32> {
    let limit = limit.filter(|limit| *limit > from && *limit >= to)?;
    if value <= from {
        return None;
    }
    if value >= limit {
        return Some(value);
    }
    Some(to + (value - from) * (limit - to) / (limit - from))
}
