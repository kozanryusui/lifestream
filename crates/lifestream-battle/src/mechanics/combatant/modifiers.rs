//! Owns temporary attack, defense and evasion percentages during battle.
//!
//! Actor construction starts each modifier at zero. Successful action resolution
//! adds capped percentage changes and reads effective hit statistics. Base stats
//! remain authoritative for AI reads and writes; scene teardown discards modifiers.

use super::state::CombatStats;

use bevy::prelude::*;

/// Selects the statistics changed by a successful additional effect.
pub(crate) enum StatChange {
    /// Changes physical/magical attack and defense.
    Combat,
    /// Changes physical evasion.
    Evasion,
    /// Changes physical attack.
    Attack,
    /// Changes physical and magical defense.
    Defenses,
}

impl StatChange {
    /// Returns the lane mask of the changed statistics; see [`StatModifiers::add_lanes`].
    pub fn lanes(&self) -> u8 {
        match self {
            Self::Combat => 0x0f,
            Self::Evasion => 0x10,
            Self::Attack => 0x01,
            Self::Defenses => 0x0c,
        }
    }
}

/// Retains actor-owned percentages until battle teardown.
///
/// Resolution adds changes after successful hit eligibility. Effective hit values
/// use signed integer truncation; every percentage stays within -100 through 100.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct StatModifiers {
    /// Resolution-owned physical attack percentage, bounded to -100 through 100.
    attack: i16,
    /// Resolution-owned magical attack percentage, bounded to -100 through 100.
    magic: i16,
    /// Resolution-owned physical defense percentage, bounded to -100 through 100.
    defense: i16,
    /// Resolution-owned magical defense percentage, bounded to -100 through 100.
    magic_defense: i16,
    /// Resolution-owned physical evasion percentage, bounded to -100 through 100.
    evasion: i16,
    /// Resolution-owned dexterity percentage for the timer rate, bounded to -100 through 100.
    dexterity: i16,
}

impl StatModifiers {
    /// Adds a definition-supplied percentage change and caps each affected statistic.
    pub fn add(&mut self, change: &StatChange, delta: i16) {
        self.add_lanes(change.lanes(), delta);
    }

    /// Adds a percentage change to the statistics in `lanes` and caps each of them.
    ///
    /// Lane bits: `0x01` attack, `0x02` magic, `0x04` defense, `0x08` magical
    /// defense, `0x10` evasion, `0x20` dexterity. Other bits change nothing.
    pub fn add_lanes(&mut self, lanes: u8, delta: i16) {
        for (bit, lane) in [
            (0x01, &mut self.attack),
            (0x02, &mut self.magic),
            (0x04, &mut self.defense),
            (0x08, &mut self.magic_defense),
            (0x10, &mut self.evasion),
            (0x20, &mut self.dexterity),
        ] {
            if lanes & bit != 0 {
                *lane = (i32::from(*lane) + i32::from(delta)).clamp(-100, 100) as i16;
            }
        }
    }

    /// Returns the dexterity that sets the timer rate: `base + trunc(base*percentage/100)`.
    ///
    /// Only the timer rate reads the dexterity percentage; hit statistics keep the base.
    pub fn timer_dexterity(&self, base: u16) -> u16 {
        let base = i32::from(base);
        (base + base * i32::from(self.dexterity) / 100).clamp(0, i32::from(u16::MAX)) as u16
    }

    /// Projects effective hit statistics without changing actor-owned base values.
    ///
    /// Each affected value uses `base + trunc(base*percentage/100)` in stat points.
    /// Values exceeding the representation cap at 65535; formulas cap defense at 512.
    pub fn effective(&self, base: &CombatStats) -> CombatStats {
        let mut stats = base.clone();
        for (value, percentage) in [
            (&mut stats.attack, self.attack),
            (&mut stats.magic, self.magic),
            (&mut stats.defense, self.defense),
            (&mut stats.magic_defense, self.magic_defense),
            (&mut stats.evasion, self.evasion),
        ] {
            let base = i32::from(*value);
            *value =
                (base + base * i32::from(percentage) / 100).clamp(0, i32::from(u16::MAX)) as u16;
        }
        stats
    }
}
