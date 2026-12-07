//! Advances battle lifetime and removes retired scene roots.
//!
//! Fixed execution emits [`BattleReturn`] when a finite preview reaches tick
//! zero or when an encounter's result completes. The application consumes the
//! return in [`Last`], restores the source scene and removes [`BattleSession`];
//! [`cleanup`] then despawns the scene roots.

use super::{
    result::ResultProgress,
    state::{BattleDuration, BattleReturn, BattleSceneRoot, BattleSession},
};

use bevy::prelude::*;

/// Advances the session lifetime in FixedUpdate and queues its return.
///
/// Tick-limited previews return at tick zero. Encounters return once the result
/// screen completes; the request repeats each tick until the application
/// removes [`BattleSession`] in [`Last`].
pub(super) fn advance(
    mut session: ResMut<BattleSession>,
    results: Query<&ResultProgress>,
    mut returns: MessageWriter<BattleReturn>,
) {
    let finished = match &mut session.duration {
        BattleDuration::Ticks { remaining } => {
            if *remaining == 0 {
                return;
            }
            *remaining -= 1;
            *remaining == 0
        }
        BattleDuration::UntilResult => results
            .iter()
            .any(|progress| matches!(progress, ResultProgress::Complete)),
        BattleDuration::UntilExit => false,
    };
    if finished {
        returns.write(BattleReturn {
            session: session.id,
        });
    }
}

/// Despawns battle scene roots in [`Last`] once the application has removed [`BattleSession`].
pub(super) fn cleanup(
    mut commands: Commands,
    session: Option<Res<BattleSession>>,
    roots: Query<Entity, With<BattleSceneRoot>>,
) {
    if session.is_some() {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
}
