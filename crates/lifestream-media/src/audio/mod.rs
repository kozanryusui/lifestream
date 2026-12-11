//! Shared audio playback support.

mod audio_stream;
mod bgm;
mod channel;
mod clip;
mod commands;
mod decoder;
mod effect_writers;
mod movie_clip;
mod pause;
mod preferences;
mod sfx_cache;
mod sfx_clip;
mod sfx_commands;
mod track_cache;
mod voices;

/// Supplies scoped finite and looping playback requests and their audio-update systems.
pub use voices::{
    advance as advance_sound_voices, start as start_sound_voices, SoundOrder, SoundSequence,
    SoundVoice, VoiceMode, VoiceSlot,
};

use bevy::{app::Plugin, audio::AddAudioSource, prelude::*};

use crate::state::{AppLoadSystems, AppState};
use lifestream_app::scene::SceneStack;

pub use bgm::BgmState;
pub use channel::{
    AudioSetSoundChannelPanMessage, AudioSetSoundChannelTempoMessage,
    AudioSetSoundChannelVolumeMessage, AudioTransitionSoundChannelPanMessage,
    AudioTransitionSoundChannelTempoMessage, AudioTransitionSoundChannelVolumeMessage,
};
pub use channel::{
    SelectSoundBank, SoundBank, SoundChannelConfiguration, SoundChannelPanTransitions,
    SoundChannelPlayback, SoundChannelTempoTransitions, SoundChannelVolumeTransitions,
    SoundChannels,
};
pub use commands::AudioCommandMessage;
pub use effect_writers::SoundEffectWriters;
pub use movie_clip::{MovieAudioClip, MovieAudioClock, MovieAudioPlayback};
pub use pause::PauseAudio;
pub use sfx_cache::{SoundEffectCache, SoundKind};
pub use sfx_clip::SfxClip;
pub use sfx_commands::{PlaySound, RepeatSound, SoundEffect, StopSound};
pub use track_cache::AudioTrackCache;

use bgm::{apply_bgm_volume_transitions, cleanup_finished_bgm};
use channel::{
    apply_sound_bank, apply_sound_channel_pan_transition_messages,
    apply_sound_channel_pan_transitions, apply_sound_channel_pans,
    apply_sound_channel_tempo_transition_messages, apply_sound_channel_tempo_transitions,
    apply_sound_channel_tempos, apply_sound_channel_volume_transition_messages,
    apply_sound_channel_volume_transitions, apply_sound_channel_volumes, follow_scene_stack,
};
use clip::BgmClip;
use commands::handle_audio_commands;
use movie_clip::{cleanup_finished_movie_audio, update_movie_audio_clock, MovieAudioState};
use sfx_cache::initialize_sound_effect_cache;
use sfx_commands::{
    cleanup_finished_sfx, handle_sfx_commands, handle_sfx_repeat_commands,
    handle_sfx_stop_commands, spawn_sound_pan_listener,
};
use track_cache::initialize_audio_track_cache;

/// Shared snapshot of engine-visible audio playback state.
#[derive(Resource, Debug, Default)]
pub struct AudioPlaybackState {
    /// Whether music is currently playing rather than paused or stopped.
    pub music_playing: bool,
}

/// System set of the per-frame audio systems in [`Update`].
///
/// The set handles [`AudioCommandMessage`]s, sound requests, volume, pan and
/// tempo transitions, clip cleanup and [`MovieAudioClock`] updates. Systems
/// that read [`MovieAudioClock`] run after it to see the clock of the current
/// frame. Audio commands written after the set apply in the next frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AudioUpdateSystems;

/// Plugin that owns the shared BGM and SFX backends.
pub struct LifestreamAudioPlugin;

impl Plugin for LifestreamAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<BgmClip>()
            .add_audio_source::<SfxClip>()
            .add_audio_source::<MovieAudioClip>()
            .init_resource::<AudioTrackCache>()
            .init_resource::<AudioPlaybackState>()
            .init_resource::<BgmState>()
            .init_resource::<MovieAudioState>()
            .init_resource::<MovieAudioClock>()
            .init_resource::<SoundChannels>()
            .init_resource::<SoundChannelVolumeTransitions>()
            .init_resource::<SoundChannelPanTransitions>()
            .init_resource::<SoundChannelTempoTransitions>()
            .init_resource::<SoundEffectCache>()
            .init_resource::<SoundSequence>()
            .add_message::<AudioCommandMessage>()
            .add_message::<PlaySound>()
            .add_message::<StopSound>()
            .add_message::<RepeatSound>()
            .add_message::<PauseAudio>()
            .add_message::<SelectSoundBank>()
            .add_message::<AudioSetSoundChannelVolumeMessage>()
            .add_message::<AudioTransitionSoundChannelVolumeMessage>()
            .add_message::<AudioSetSoundChannelPanMessage>()
            .add_message::<AudioTransitionSoundChannelPanMessage>()
            .add_message::<AudioSetSoundChannelTempoMessage>()
            .add_message::<AudioTransitionSoundChannelTempoMessage>()
            .add_systems(Startup, spawn_sound_pan_listener)
            .add_systems(
                OnEnter(AppState::LoadRequiredResources),
                (initialize_audio_track_cache, initialize_sound_effect_cache)
                    .in_set(AppLoadSystems::RequiredResources),
            )
            .add_systems(
                Update,
                (
                    // The bank switches before the frame's requests address it, and sounds
                    // of a scene that left the stack stop before new requests start.
                    (
                        apply_sound_bank,
                        apply_sound_channel_volumes,
                        follow_scene_stack.run_if(state_changed::<SceneStack>),
                    )
                        .chain(),
                    apply_sound_channel_volume_transition_messages,
                    apply_sound_channel_pans,
                    apply_sound_channel_pan_transition_messages,
                    apply_sound_channel_tempos,
                    apply_sound_channel_tempo_transition_messages,
                    handle_audio_commands,
                    handle_sfx_stop_commands,
                    (handle_sfx_commands, handle_sfx_repeat_commands).chain(),
                    // Voice clocks consume real time because playback runs in real time.
                    (|time: Res<Time<Real>>| time.delta()).pipe(voices::advance),
                    voices::start,
                    apply_sound_channel_volume_transitions,
                    apply_sound_channel_pan_transitions,
                    apply_sound_channel_tempo_transitions,
                    apply_bgm_volume_transitions,
                    cleanup_finished_bgm,
                    (cleanup_finished_movie_audio, update_movie_audio_clock).chain(),
                    cleanup_finished_sfx,
                    (pause::apply, movie_clip::apply_movie_audio_hold).chain(),
                    preferences::apply,
                )
                    .chain()
                    .in_set(AudioUpdateSystems)
                    .run_if(in_state(AppState::Running)),
            );
    }
}
