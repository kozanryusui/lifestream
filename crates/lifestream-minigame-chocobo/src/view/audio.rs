//! Converts the sound requests of a race frame into audio messages.
//!
//! Volumes use `0..=0x7f` source values and become linear ratios of
//! `value / 127`. Durations convert from 1/60 second ticks.

use crate::sim::sound::SoundCue;
use lifestream_media::audio::{
    AudioCommandMessage, AudioSetSoundChannelVolumeMessage,
    AudioTransitionSoundChannelVolumeMessage, PlaySound, SoundEffect, SoundEffectWriters,
    StopSound,
};

use bevy::ecs::{message::MessageWriter, system::SystemParam};
use lifestream_types::{sound::volume_ratio, SoundChannel, SoundPan};
use std::time::Duration;

/// Duration of a sound command tick.
const TICK: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// Groups the audio message writers of the chocobo scene.
#[derive(SystemParam)]
pub(crate) struct AudioWriters<'w> {
    /// Sound-effect channel writers.
    effects: SoundEffectWriters<'w>,
    /// Music commands.
    music: MessageWriter<'w, AudioCommandMessage>,
}

/// Plays or stops a sound effect on a channel; effect `0` stops it.
fn effect(writers: &mut AudioWriters, channel: SoundChannel, id: u16, pan: u16) {
    if id == 0 {
        writers.effects.stops.write(StopSound { channel });
    } else {
        writers.effects.plays.write(PlaySound {
            sound_id: SoundEffect::Id(id),
            channel,
            pan: SoundPan::from_raw(pan),
        });
    }
}

/// Writes the audio messages of the sound requests.
pub(crate) fn play(cues: Vec<SoundCue>, writers: &mut AudioWriters) {
    for cue in cues {
        match cue {
            SoundCue::Music(0) => {
                writers.music.write(AudioCommandMessage::StopMusic);
            }
            SoundCue::Music(track) => {
                writers
                    .music
                    .write(AudioCommandMessage::PlayMusic { track });
            }
            SoundCue::Effects { pan, ids } => {
                for (index, id) in ids.into_iter().enumerate() {
                    if let Some(channel) = SoundChannel::sound_effect(index as u8 + 1) {
                        effect(writers, channel, id, pan);
                    }
                }
            }
            SoundCue::Channel {
                channel: index,
                pan,
                id,
            } => {
                if let Some(channel) = SoundChannel::sound_effect(index) {
                    effect(writers, channel, id, pan);
                }
            }
            SoundCue::ChannelVolume {
                channel: index,
                volume,
            } => {
                if let Some(channel) = SoundChannel::sound_effect(index) {
                    writers
                        .effects
                        .volumes
                        .write(AudioSetSoundChannelVolumeMessage {
                            channel,
                            value: volume_ratio(volume),
                        });
                }
            }
            SoundCue::ChannelVolumeTransition {
                channel: index,
                ticks,
                volume,
            } => {
                if let Some(channel) = SoundChannel::sound_effect(index) {
                    writers.effects.volume_transitions.write(
                        AudioTransitionSoundChannelVolumeMessage {
                            channel,
                            duration: TICK * u32::from(ticks),
                            value: volume_ratio(volume),
                        },
                    );
                }
            }
            SoundCue::EffectsVolumeTransition { ticks, volume } => {
                for channel in SoundChannel::sound_effect_channels() {
                    writers.effects.volume_transitions.write(
                        AudioTransitionSoundChannelVolumeMessage {
                            channel,
                            duration: TICK * u32::from(ticks),
                            value: volume_ratio(volume),
                        },
                    );
                }
            }
            SoundCue::MusicVolume(value) => {
                writers
                    .music
                    .write(AudioCommandMessage::SetMusicVolume { value });
            }
            SoundCue::MusicVolumeTransition { ticks, volume } => {
                writers
                    .music
                    .write(AudioCommandMessage::TransitionMusicVolume {
                        duration: TICK * u32::from(ticks),
                        target: volume,
                    });
            }
            SoundCue::MusicVolumeFrom {
                ticks,
                start,
                volume,
            } => {
                writers
                    .music
                    .write(AudioCommandMessage::TransitionMusicVolumeFrom {
                        duration: TICK * u32::from(ticks),
                        start,
                        target: volume,
                    });
            }
        }
    }
}

/// Stops the effect channels and restores their volume and pan.
pub(crate) fn reset_channels(writers: &mut AudioWriters) {
    writers.effects.reset(false);
    writers.music.write(AudioCommandMessage::StopMusic);
}
