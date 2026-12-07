//! Application volume scales decoded audio independently of playback fades.
//!
//! Clip assets and their decoders share atomic percentage values. The audio
//! thread reads this derived gain without borrowing the preferences resource.
//! Script volume, crossfades, and channel panning retain their existing state.

use super::{clip::BgmClip, movie_clip::MovieAudioClip, sfx_clip::SfxClip};
use crate::preferences::Preferences;

use bevy::prelude::*;
use std::sync::atomic::Ordering;

/// Updates decoder gains after clips are created and before audio playback starts.
pub(super) fn apply(
    preferences: Res<Preferences>,
    music: Res<Assets<BgmClip>>,
    movies: Res<Assets<MovieAudioClip>>,
    effects: Res<Assets<SfxClip>>,
) {
    for (_, clip) in music.iter() {
        clip.user_volume
            .store(preferences.music_volume.min(100), Ordering::Relaxed);
    }
    // Movie sound follows the sound-effect volume, as in the original.
    for (_, clip) in movies.iter() {
        clip.user_volume
            .store(preferences.effects_volume.min(100), Ordering::Relaxed);
    }
    for (_, clip) in effects.iter() {
        clip.user_volume
            .store(preferences.effects_volume.min(100), Ordering::Relaxed);
    }
}
