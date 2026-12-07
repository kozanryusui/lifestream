//! Defines battle handoff identities and development session ownership.
//!
//! Lifecycle consumes requests at the frame boundary and retains the source token
//! until return. Session IDs distinguish accepted work across repeated entries.

use lifestream_app::game::encounter::EncounterRules;
use lifestream_app::scene::Scene;

use bevy::prelude::*;

/// Requests a development handoff after startup field loading finishes.
///
/// The executable inserts this resource. Lifecycle consumes it once and returns
/// after the requested number of battle frames. Party memory remains unchanged.
#[cfg(feature = "dev-tools")]
#[derive(Resource)]
pub struct BattleHandoffPreview {
    /// Duration in battle ticks, consumed by lifecycle; must exceed zero.
    pub ticks: u32,
}

/// Requests battle ownership from the currently accepted source scene.
///
/// Source adapters produce this message; lifecycle consumes it in [`Last`].
#[derive(Message)]
pub struct BattleRequest {
    /// Source owner retained for return; only field and world requests are accepted.
    pub source: Scene,
    /// Development playback lifetime consumed by fixed execution.
    pub duration: BattleDuration,
}

/// Identifies accepted work until its battle session retires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BattleSessionId {
    /// Monotonic lifecycle counter in sessions, never reused.
    pub value: u64,
}

/// Retains the next session counter for the application lifetime.
#[derive(Resource, Default)]
pub struct BattleSessions {
    /// Most recently allocated identity in sessions; zero precedes the first entry.
    pub allocated: u64,
}

/// Selects the lifetime of development playback.
#[derive(Clone, Copy)]
pub enum BattleDuration {
    /// Returns after the requested fixed-clock duration.
    Ticks {
        /// Remaining lifetime in battle frames, decremented by fixed execution.
        remaining: u32,
    },
    /// Waits for the viewer's explicit return request.
    UntilExit,
    /// Returns after the result screen completes or the outcome suppresses it.
    UntilResult,
}

/// Requests a battle with a formation from the current source scene.
///
/// Source adapters produce it. Battle preparation consumes it in [`Last`] and
/// writes a [`BattleRequest`] after the formation assets load, or
/// [`EncounterFailed`] when loading fails.
#[derive(Message)]
pub struct EncounterRequest {
    /// Source owner retained for return; only field and world requests are accepted.
    pub source: Scene,
    /// Scene battle formation ID, from 0 through 1023.
    pub formation: u16,
    /// Entry and ending rules that the source selected.
    pub rules: EncounterRules,
}

/// Holds the ending rules of the running battle.
///
/// Scene construction inserts it on the scene root from the source's
/// [`EncounterRules`]. Outcome, ending presentation and formation transitions
/// read it until scene teardown. An absent component selects no rule.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct BattleRules {
    /// Forbids escape in the following formations of a chained battle; preparation
    /// applies it to the first formation.
    pub disable_escape: bool,
    /// Ends the battle without EXP, AP, gil or item rewards.
    pub suppress_rewards: bool,
    /// Skips the victory fanfare.
    pub skip_victory_music: bool,
    /// Skips the victory poses, fanfare and result camera.
    pub skip_victory_pose: bool,
}

/// Reports that an [`EncounterRequest`] could not be prepared.
///
/// Battle preparation produces it in [`Last`]. Source adapters consume it to
/// release a source that waits for the battle.
#[derive(Message)]
pub struct EncounterFailed {
    /// Source owner of the failed request.
    pub source: Scene,
}

/// Retains source state while development battle ownership is active.
///
/// Lifecycle creates this resource at acceptance and removes it after restoration.
#[derive(Resource)]
pub struct BattleSession {
    /// Identity assigned by lifecycle, authoritative until return.
    pub id: BattleSessionId,
    /// Source scene retained by lifecycle until return.
    pub source: Scene,
    /// Playback lifetime owned by fixed execution until return.
    pub duration: BattleDuration,
}

/// Requests return of an accepted session.
///
/// Fixed execution produces this message at the end of development playback.
/// Lifecycle consumes it in [`Last`] and ignores retired identities.
#[derive(Message)]
pub struct BattleReturn {
    /// Session identity supplied by fixed execution.
    pub session: BattleSessionId,
}

/// Marks the accepted battle hierarchy until lifecycle returns to the source.
///
/// Scene construction produces this component. Lifecycle despawns its entity
/// and descendants when the session retires.
#[derive(Component)]
pub(super) struct BattleSceneRoot;

/// Supplies startup viewer readiness from the application's source adapter.
///
/// The application updates this in Last before viewer preparation. Preparation
/// waits until ready; request acceptance still checks the current source state.
#[cfg(feature = "dev-tools")]
#[derive(Resource, Default)]
pub struct BattleViewerReady {
    /// Whether startup field loading permits asset preparation at this frame boundary.
    pub ready: bool,
}
