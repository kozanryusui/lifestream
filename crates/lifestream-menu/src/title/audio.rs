//! Main-screen audio commands.
//!
//! This module owns the boot-menu music request. Confirmation sound playback
//! lives with input handling because it is emitted only when the player
//! confirms a menu option.

use lifestream_media::audio::AudioCommandMessage;

use bevy::prelude::*;

/// Music track id started for the main-screen flow.
///
/// Source: intro/title sequence sound command `0x10` uses track id `0x5f`.
/// The PC `music.idx` table resolves this id to `pre`.
const MAIN_SCREEN_MUSIC_TRACK_ID: u16 = 0x5f;

/// Starts the music used by the main screen after the VFS is available.
///
/// Runs during [`super::TitlePhase::Load`]. The audio backend consumes
/// the message during update after its track cache has loaded.
pub(super) fn main_screen_start_audio(mut messages: MessageWriter<AudioCommandMessage>) {
    // The main screen sets full volume, so its music is audible after the
    // game over music fade to 0.
    messages.write(AudioCommandMessage::StopMusic);
    messages.write(AudioCommandMessage::SetMusicVolume { value: 0x7f });
    messages.write(AudioCommandMessage::PlayMusic {
        track: MAIN_SCREEN_MUSIC_TRACK_ID,
    });
}
