//! Paces 15 Hz battle frames on the 30 Hz fixed clock.
//!
//! Battle logic runs one battle frame per two fixed ticks. The battle menu, the
//! result screen, ATB and status timers and the menu display clocks run on every
//! fixed tick, which keeps their 60 Hz counters at two steps per tick.
//! Presentation of battle-frame samples interpolates across both ticks of a
//! frame through [`BattleTime`].

use crate::result::ResultProgress;
use lifestream_app::game::BattleFramePhase;

use bevy::{ecs::system::SystemParam, prelude::*};

/// Fixed ticks per battle frame: 30 Hz / 15 Hz.
const TICKS_PER_FRAME: u8 = 2;

/// Selects the fixed ticks that run a battle frame.
///
/// [`advance`] updates it at the start of each fixed tick during a session;
/// battle-frame systems run only when [`due`] reports the tick. Scene
/// construction resets it, so the first fixed tick of every battle runs a
/// battle frame.
#[derive(Resource)]
pub(crate) struct BattleClock {
    /// Fixed ticks since the latest battle frame, from 0 through 1.
    phase: u8,
    /// Whether the current fixed tick runs a battle frame.
    due: bool,
}

impl Default for BattleClock {
    /// Creates a clock whose next fixed tick runs a battle frame.
    fn default() -> Self {
        Self {
            phase: TICKS_PER_FRAME - 1,
            due: false,
        }
    }
}

/// Reads the render fraction between the two latest battle frame samples.
#[derive(SystemParam)]
pub(crate) struct BattleTime<'w> {
    /// Battle frame pacing.
    clock: Res<'w, BattleClock>,
    /// Shared fixed clock supplying the overstep within the current tick.
    fixed: Res<'w, Time<Fixed>>,
}

impl BattleTime<'_> {
    /// Returns the fraction from the previous to the current battle frame sample, from 0 through 1.
    pub(crate) fn overstep_fraction(&self) -> f32 {
        let ticks = f32::from(self.clock.phase) + self.fixed.overstep_fraction();
        (ticks / f32::from(TICKS_PER_FRAME)).min(1.0)
    }
}

/// Advances the clock at the start of each fixed tick and publishes the phase in [`BattleFramePhase`].
///
/// The result screen flag reads [`ResultProgress`] of the previous tick, so it
/// turns on one tick after the result screen initializes.
pub(super) fn advance(
    mut clock: ResMut<BattleClock>,
    mut published: ResMut<BattleFramePhase>,
    results: Query<(), With<ResultProgress>>,
) {
    clock.phase += 1;
    clock.due = clock.phase >= TICKS_PER_FRAME;
    if clock.due {
        clock.phase = 0;
    }
    published.ticks_since_frame = clock.phase;
    published.ticks_per_frame = TICKS_PER_FRAME;
    published.result_screen = !results.is_empty();
}

/// Reports whether the current fixed tick runs a battle frame.
pub(super) fn due(clock: Res<BattleClock>) -> bool {
    clock.due
}
