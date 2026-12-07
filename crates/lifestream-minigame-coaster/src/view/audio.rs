//! Converts the sound requests of a ride tick into audio messages.
//!
//! Volumes use `0..=0x7f` source values and become linear ratios of
//! `value / 127`. Durations convert from 1/60 second ticks.

use crate::sim::sound::SoundCue;
use lifestream_media::audio::{
    AudioCommandMessage, AudioSetSoundChannelTempoMessage, AudioSetSoundChannelVolumeMessage,
    AudioTransitionSoundChannelVolumeMessage, PlaySound, SoundEffect, SoundEffectWriters,
    StopSound,
};

use bevy::ecs::{message::MessageWriter, system::SystemParam};
use lifestream_types::{sound::volume_ratio, SoundChannel, SoundPan, SoundTempo};
use std::time::Duration;

/// Duration of a sound command tick.
const TICK: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// Pan of every effect of the ride: center.
const CENTER_PAN: u16 = 0x40;

/// Groups the audio message writers of the ride.
#[derive(SystemParam)]
pub(crate) struct AudioWriters<'w> {
    /// Sound-effect channel writers.
    effects: SoundEffectWriters<'w>,
    /// Music commands.
    music: MessageWriter<'w, AudioCommandMessage>,
}

/// Writes the audio messages of the sound requests.
pub(crate) fn play(cues: Vec<SoundCue>, writers: &mut AudioWriters) {
    for cue in cues {
        match cue {
            SoundCue::Music(track) => {
                writers
                    .music
                    .write(AudioCommandMessage::PlayMusic { track });
            }
            SoundCue::StopMusic => {
                writers.music.write(AudioCommandMessage::StopMusic);
            }
            SoundCue::Channel { channel: index, id } => {
                let Some(channel) = SoundChannel::sound_effect(index) else {
                    continue;
                };
                if id == 0 {
                    writers.effects.stops.write(StopSound { channel });
                } else {
                    writers.effects.plays.write(PlaySound {
                        sound_id: SoundEffect::Id(id),
                        channel,
                        pan: SoundPan::from_raw(CENTER_PAN),
                    });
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
            SoundCue::ChannelTempo {
                channel: index,
                tempo,
            } => {
                if let Some(channel) = SoundChannel::sound_effect(index) {
                    writers
                        .effects
                        .tempos
                        .write(AudioSetSoundChannelTempoMessage {
                            channel,
                            tempo: SoundTempo::from_raw(u16::from(tempo as u8)),
                        });
                }
            }
            SoundCue::EffectsVolume(volume) => {
                for channel in SoundChannel::sound_effect_channels() {
                    writers
                        .effects
                        .volumes
                        .write(AudioSetSoundChannelVolumeMessage {
                            channel,
                            value: volume_ratio(volume),
                        });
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
            SoundCue::MusicVolumeTransition { ticks, volume } => {
                writers
                    .music
                    .write(AudioCommandMessage::TransitionMusicVolume {
                        duration: TICK * u32::from(ticks),
                        target: volume,
                    });
            }
        }
    }
}

/// Stops the effect channels and restores their volume, pan and tempo.
pub(crate) fn reset_channels(writers: &mut AudioWriters) {
    writers.effects.reset(true);
    writers.music.write(AudioCommandMessage::StopMusic);
}
