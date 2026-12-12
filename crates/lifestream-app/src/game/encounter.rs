//! Defines the battle request that the field and the world map write.
//!
//! The field writes [`StartEncounter`] for scripted and random battles, the
//! world map for script and random battles. The application consumes it in
//! [`Last`]: it starts the battle swirl, and battle preparation receives the
//! formation and the [`EncounterRules`] after the swirl.
//!
//! [`EncounterRate`] scales how often the random battles of both sources
//! start.

use crate::scene::Scene;

use bevy::prelude::*;

/// Scales how often random battles start, in percent of the original rate.
///
/// The randomizer writes it from its encounter rate option and sets 100 for
/// other games. The random battle rolls of the field and the world map read
/// it every roll; 0 stops random battles. Scripted battles ignore it.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncounterRate {
    /// Percent of the original rate; 100 keeps it.
    pub percent: u16,
}

impl Default for EncounterRate {
    fn default() -> Self {
        Self { percent: 100 }
    }
}

/// Requests a battle over the field or the world map.
///
/// The source scene writes it in [`FixedUpdate`]. The application consumes it
/// in [`Last`] of the same frame. A field script waiting for the battle
/// resumes after the battle returns or fails to start; the world map receives
/// its own answer.
#[derive(Message, Debug, Clone)]
pub struct StartEncounter {
    /// Scene that requests the battle and resumes after it: [`Scene::Field`] or [`Scene::World`].
    pub source: Scene,
    /// Scene battle formation ID, from 0 through 1023.
    pub formation: u16,
    /// Entry and ending rules that the source selected.
    pub rules: EncounterRules,
    /// Whether a defeat ends the game. Field scripts can return a defeated party
    /// to the field; world battles always end the game.
    pub defeat_ends_game: bool,
    /// Countdown in seconds that the battle runs against; absent for ordinary
    /// battles. A countdown that reaches zero ends the game unless the party escapes.
    pub countdown: Option<u32>,
}

/// Selects entry and ending rules that the source supplies with an encounter.
///
/// Battle preparation applies the entry rules to the formation. Scene
/// construction moves the ending rules and the mode onto the battle scene root.
#[derive(Clone, Debug, Default)]
pub struct EncounterRules {
    /// Makes a normal formation preemptive when its scene configuration permits it.
    pub preemptive: bool,
    /// Forbids escape regardless of the formation's escape flag.
    pub disable_escape: bool,
    /// Ends the battle without EXP, AP, gil or item rewards.
    pub suppress_rewards: bool,
    /// Skips the victory fanfare.
    pub skip_victory_music: bool,
    /// Skips the victory poses, fanfare and result camera.
    pub skip_victory_pose: bool,
    /// Special mode that the source requests.
    pub mode: EncounterMode,
    /// Marks a random encounter of the field or world map roll; scripted
    /// battles leave it clear.
    pub random: bool,
}

/// Lists the special modes that a source can request with an encounter.
///
/// The modes exclude each other. No field sets mode bits `0x02` and `0x40`
/// together; the field selects Battle Square when both are set.
#[derive(Clone, Copy, Debug, Default)]
pub enum EncounterMode {
    /// Runs without special rules.
    #[default]
    Ordinary,
    /// Mode bit `0x02`: shows the field countdown and ends the battle when it reaches zero.
    Timed,
    /// Mode bit `0x40`: runs Battle Square rounds, where a victory continues with a
    /// handicap draw, escape becomes defeat and the battle gives no rewards.
    BattleSquare,
}
