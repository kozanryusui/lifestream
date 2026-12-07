//! Ends finite scoped voices on their decoded duration.
//!
//! Voice preparation inserts a [`VoiceLifetime`]. [`advance`] consumes elapsed
//! audio time at the playback speed of each voice and removes a finite voice
//! when its decoded samples have played. The voice ends at the same time
//! whether an audio backend plays it or not, so owner drainage does not depend
//! on the output device. Looping voices have no end; their owner ends them.
//! Backend completion can remove a voice earlier.

use super::super::PauseAudio;

use bevy::prelude::*;
use log::warn;
use std::time::Duration;

/// Tracks the playback clock of a started voice until it ends or its owner removes it.
///
/// [`super::start`] inserts this with the voice's [`AudioPlayer`]. [`advance`]
/// updates it each audio update until the voice entity despawns.
#[derive(Component)]
pub enum VoiceLifetime {
    /// Plays decoded finite samples.
    Once {
        /// Clip time in seconds at native speed that remains to play.
        remaining: Duration,
    },
    /// Plays a looping clip until owner teardown despawns the voice.
    Looping,
}

/// Ends finite voices whose decoded duration has elapsed, before new voices start in [`Update`].
///
/// `elapsed` is the real audio time since the previous call. Each finite voice
/// consumes it at its current [`PlaybackSettings::speed`], which channel tempo
/// changes update live. While a [`PauseAudio`] request holds playback, no
/// voice consumes time. Removal of the voice entity lets owner drainage
/// observe the retired child on the next fixed update.
pub fn advance(
    In(elapsed): In<Duration>,
    mut commands: Commands,
    mut pauses: MessageReader<PauseAudio>,
    mut paused: Local<bool>,
    mut voices: Query<(Entity, &mut VoiceLifetime, &PlaybackSettings)>,
) {
    if let Some(request) = pauses.read().last() {
        *paused = request.paused;
    }
    if *paused {
        return;
    }
    for (entity, mut lifetime, settings) in &mut voices {
        let VoiceLifetime::Once { remaining } = &mut *lifetime else {
            continue;
        };
        // Clip time advances at the playback speed ratio; a speed that has no
        // finite nonnegative product with the elapsed time falls back to native speed.
        let played = Duration::try_from_secs_f32(elapsed.as_secs_f32() * settings.speed)
            .unwrap_or_else(|_| {
                warn!(
                    "Sound voice {entity} has invalid playback speed {}",
                    settings.speed
                );
                elapsed
            });
        *remaining = remaining.saturating_sub(played);
        if remaining.is_zero() {
            commands.entity(entity).try_despawn();
        }
    }
}
