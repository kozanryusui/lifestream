//! Field-specific music playback quirks live here.
//!
//! Some field music playback paths are driven by field-frame state instead of
//! field data. This module observes engine-owned field state and emits audio
//! commands for those paths while leaving normal script-driven music handling
//! unchanged.

use crate::FieldUpdate;
use crate::{
    field_running,
    movie::{FieldMovieShownFrame, FieldMovieSystems},
    vm::FieldVmResource,
};
use lifestream_media::audio::{AudioCommandMessage, AudioPlaybackState};

use bevy::prelude::*;

/// Map id `0x74` identifies field `md1stin` in `maplist`.
const MD1STIN_FIELD_ID: u16 = 0x74;
/// Movie frame `0x6e0` starts bombing mission BGM during `opening.avi`.
const MD1STIN_OPENING_MUSIC_FRAME: u16 = 0x6e0;
/// Music track id `2` is the `music.idx` entry started by the opening quirk.
const MD1STIN_OPENING_MUSIC_TRACK: u16 = 2;

/// Registers field music quirk systems.
pub(crate) fn plugin(app: &mut App) {
    app.add_systems(
        FieldUpdate,
        music_start_md1stin_opening_bgm
            .after(FieldMovieSystems::Playback)
            .run_if(field_running),
    );
}

/// Starts the `md1stin` opening BGM after the movie reaches frame `0x6e0`.
///
/// Runs during [`Update`] after [`FieldMovieSystems::Playback`] has updated
/// [`FieldMovieShownFrame`]. The check uses `>= 0x6e0` so delayed or skipped
/// decoded frames cannot skip the trigger. [`AudioPlaybackState`] prevents
/// repeat commands once BGM playback has started. The track also becomes the
/// post-battle track, so the Bombing Mission battles return to it.
fn music_start_md1stin_opening_bgm(
    field_vm: Res<FieldVmResource>,
    shown_frame: Res<FieldMovieShownFrame>,
    audio_playback_state: Res<AudioPlaybackState>,
    mut audio_commands: MessageWriter<AudioCommandMessage>,
) {
    if field_vm.vm.current_field_id() != MD1STIN_FIELD_ID {
        return;
    }
    if shown_frame.value < MD1STIN_OPENING_MUSIC_FRAME {
        return;
    }
    if audio_playback_state.music_playing {
        return;
    }

    audio_commands.write(AudioCommandMessage::PlayMusic {
        track: MD1STIN_OPENING_MUSIC_TRACK,
    });
    audio_commands.write(AudioCommandMessage::SetPostBattleMusic {
        track: MD1STIN_OPENING_MUSIC_TRACK,
    });
}
