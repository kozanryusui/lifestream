//! Pauses and resumes all music and sound playback on request.
//!
//! Producers such as the battle pause send [`PauseAudio`]; [`apply`] changes every
//! active sink. Playback started while paused is not held. Sounds whose owner
//! scene is suspended stay paused on resume.

use super::{channel::SoundChannelPlayback, movie_clip::MovieAudioState};
use lifestream_app::scene::SceneStack;

use bevy::{
    audio::{AudioSink, AudioSinkPlayback, SpatialAudioSink},
    prelude::*,
};

/// Requests that all active audio pauses or resumes.
#[derive(Message, Debug, Clone, Copy)]
pub struct PauseAudio {
    /// True pauses every active sink; false resumes them.
    pub paused: bool,
}

/// Applies the last pause request of the frame to every music and sound sink in [`Update`].
///
/// Movie audio that its scene holds paused keeps its state.
pub(super) fn apply(
    mut requests: MessageReader<PauseAudio>,
    movie: Res<MovieAudioState>,
    stack: Option<Res<State<SceneStack>>>,
    sinks: Query<(Entity, &AudioSink)>,
    spatial: Query<(&SpatialAudioSink, Option<&SoundChannelPlayback>)>,
) {
    let Some(request) = requests.read().last() else {
        return;
    };
    for (entity, sink) in &sinks {
        // A held movie stays paused until its scene releases it.
        if movie.holds(entity) {
            continue;
        }
        if request.paused {
            sink.pause();
        } else {
            sink.play();
        }
    }
    for (sink, playback) in &spatial {
        if request.paused {
            sink.pause();
        } else if playback
            .zip(stack.as_deref())
            .is_none_or(|(playback, stack)| !playback.held(stack))
        {
            sink.play();
        }
    }
}
