//! Shared audio command types and dispatch.

use std::time::Duration;

use anyhow::Result;
use bevy::{
    audio::{AudioSink, PlaybackSettings},
    ecs::message::MessageReader,
    prelude::*,
};
use log::{debug, error};

use crate::vfs::VFS;

use super::{
    bgm::{
        apply_current_effective_volume, crossfade_music, play_music, set_music_playing,
        set_music_volume, stop_current_music, transition_music_volume, BgmPlaybackMarker, BgmState,
    },
    clip::BgmClip,
    movie_clip::{play_movie_audio, stop_movie_audio, MovieAudioClip, MovieAudioState},
    track_cache::AudioTrackCache,
    AudioPlaybackState,
};

/// Shared audio commands accepted by the engine audio backend.
#[derive(Message, Debug, Clone)]
pub enum AudioCommandMessage {
    /// Play a BGM track from its start.
    PlayMusic { track: u16 },
    /// Stop the current BGM track.
    ///
    /// The music volume stays, so a track that starts after a fade to 0 is
    /// silent until a volume change.
    StopMusic,
    /// Pause or resume the current BGM track.
    SetMusicPlaybackState { playing: bool },
    /// Set the current BGM volume immediately.
    SetMusicVolume { value: u16 },
    /// Transition the current BGM volume to a target.
    TransitionMusicVolume { duration: Duration, target: u16 },
    /// Transition the current BGM volume from an explicit start value.
    TransitionMusicVolumeFrom {
        duration: Duration,
        start: u16,
        target: u16,
    },
    /// Set the FF7 music volume modifier.
    SetMusicVolumeModifier { value: u8 },
    /// Store the battle music track id; `0` keeps the current music in battle.
    SetBattleMusic { track: u16 },
    /// Store the post-battle music track id and the last field track.
    SetPostBattleMusic { track: u16 },
    /// Store track `0` as the post-battle track without a change to the last
    /// field track.
    MutePostBattleMusic,
    /// Reset the battle track and select the last field track for the battle
    /// return; sent on every field load before the init scripts run.
    ClearBattleMusic,
    /// Play the stored battle track, or keep the current music without one.
    StartBattleMusic,
    /// Crossfade to the post-battle track when a field battle returns.
    ///
    /// The post-battle track is the track that the field stored last, or the
    /// last field track when the field stored none since its load. Track `0`
    /// stops music; the playing track keeps its position.
    EndBattleMusic,
    /// Crossfade to another BGM track.
    CrossfadeMusic {
        track: u16,
        fade_out: Duration,
        fade_in: Duration,
    },
    /// Play movie audio at the sound-effect volume.
    PlayMovieAudio { clip: MovieAudioClip },
    /// Stop active movie audio playback.
    StopMovieAudio,
    /// Hold movie audio paused or release it, while its scene is suspended.
    ///
    /// The hold also covers movie audio that starts later, and the global
    /// [`PauseAudio`](super::PauseAudio) release does not resume a held movie.
    PauseMovieAudio { paused: bool },
}

/// Applies pending commands from the shared audio message queue.
pub fn handle_audio_commands(
    mut commands: Commands,
    mut audio_commands: MessageReader<AudioCommandMessage>,
    vfs: Res<VFS>,
    mut clips: ResMut<Assets<BgmClip>>,
    mut movie_clips: ResMut<Assets<MovieAudioClip>>,
    mut track_cache: ResMut<AudioTrackCache>,
    mut bgm_state: ResMut<BgmState>,
    mut movie_audio_state: ResMut<MovieAudioState>,
    mut playback_state: ResMut<AudioPlaybackState>,
    mut sinks: Query<&mut AudioSink>,
    mut settings: Query<&mut PlaybackSettings, With<BgmPlaybackMarker>>,
) {
    // Keep command dispatch separate from playback code so engine modules can
    // reuse the audio backend without depending on field code.
    for command in audio_commands.read() {
        debug!("Audio command received: {:?}", command);
        if let Err(error) = apply_audio_command(
            &mut commands,
            &vfs,
            &mut clips,
            &mut movie_clips,
            &mut track_cache,
            &mut bgm_state,
            &mut movie_audio_state,
            &mut playback_state,
            &mut sinks,
            &mut settings,
            command,
        ) {
            error!("Failed to handle audio command {:?}: {}", command, error);
        }
    }
}

fn apply_audio_command(
    commands: &mut Commands,
    vfs: &VFS,
    clips: &mut Assets<BgmClip>,
    movie_clips: &mut Assets<MovieAudioClip>,
    track_cache: &mut AudioTrackCache,
    bgm_state: &mut BgmState,
    movie_audio_state: &mut MovieAudioState,
    playback_state: &mut AudioPlaybackState,
    sinks: &mut Query<&mut AudioSink>,
    settings: &mut Query<&mut PlaybackSettings, With<BgmPlaybackMarker>>,
    command: &AudioCommandMessage,
) -> Result<()> {
    match command {
        AudioCommandMessage::PlayMusic { track } => play_music(
            commands,
            vfs,
            clips,
            track_cache,
            bgm_state,
            playback_state,
            sinks,
            settings,
            *track,
        ),
        AudioCommandMessage::StopMusic => {
            stop_current_music(commands, bgm_state, sinks);
            playback_state.music_playing = false;
            Ok(())
        }
        AudioCommandMessage::SetMusicPlaybackState { playing } => set_music_playing(
            commands,
            *playing,
            bgm_state,
            playback_state,
            sinks,
            settings,
        ),
        AudioCommandMessage::SetMusicVolume { value } => {
            set_music_volume(commands, *value, bgm_state, sinks, settings)
        }
        AudioCommandMessage::TransitionMusicVolume { duration, target } => transition_music_volume(
            commands, *duration, None, *target, bgm_state, sinks, settings,
        ),
        AudioCommandMessage::TransitionMusicVolumeFrom {
            duration,
            start,
            target,
        } => transition_music_volume(
            commands,
            *duration,
            Some(*start),
            *target,
            bgm_state,
            sinks,
            settings,
        ),
        AudioCommandMessage::SetMusicVolumeModifier { value } => {
            bgm_state.set_volume_modifier(*value);
            apply_current_effective_volume(commands, bgm_state, sinks, settings);
            Ok(())
        }
        AudioCommandMessage::SetBattleMusic { track } => {
            bgm_state.set_battle_track(*track);
            Ok(())
        }
        AudioCommandMessage::SetPostBattleMusic { track } => {
            bgm_state.set_post_battle_track(*track);
            Ok(())
        }
        AudioCommandMessage::MutePostBattleMusic => {
            bgm_state.mute_post_battle_track();
            Ok(())
        }
        AudioCommandMessage::ClearBattleMusic => {
            bgm_state.clear_battle_tracks();
            Ok(())
        }
        AudioCommandMessage::StartBattleMusic => match bgm_state.battle_track() {
            Some(track) => play_music(
                commands,
                vfs,
                clips,
                track_cache,
                bgm_state,
                playback_state,
                sinks,
                settings,
                track,
            ),
            None => Ok(()),
        },
        AudioCommandMessage::EndBattleMusic => match bgm_state.post_battle_track() {
            0 => {
                stop_current_music(commands, bgm_state, sinks);
                playback_state.music_playing = false;
                Ok(())
            }
            // The battle return crossfades with speed `4` in 1/60 s ticks: the
            // old track fades out over `4 / 2` ticks, the new track fades in
            // over `4` ticks.
            track => crossfade_music(
                commands,
                vfs,
                clips,
                track_cache,
                bgm_state,
                playback_state,
                sinks,
                settings,
                track,
                Duration::from_secs_f32(2.0 / 60.0),
                Duration::from_secs_f32(4.0 / 60.0),
            ),
        },
        AudioCommandMessage::CrossfadeMusic {
            track,
            fade_out,
            fade_in,
        } => crossfade_music(
            commands,
            vfs,
            clips,
            track_cache,
            bgm_state,
            playback_state,
            sinks,
            settings,
            *track,
            *fade_out,
            *fade_in,
        ),
        AudioCommandMessage::PlayMovieAudio { clip } => {
            play_movie_audio(commands, movie_clips, movie_audio_state, clip.clone());
            Ok(())
        }
        AudioCommandMessage::StopMovieAudio => {
            stop_movie_audio(commands, movie_clips, movie_audio_state);
            Ok(())
        }
        AudioCommandMessage::PauseMovieAudio { paused } => {
            movie_audio_state.hold(*paused);
            Ok(())
        }
    }
}
