//! Converts the sound requests of a snowboard tick into audio messages.
//!
//! Volumes and pans use `0..=0x7f` source values; volumes become linear
//! ratios of `value / 127`. Durations convert from 1/60 second ticks.

use crate::sim::sound::Sound;
use lifestream_media::audio::{
    AudioCommandMessage, AudioSetSoundChannelPanMessage, AudioSetSoundChannelTempoMessage,
    AudioSetSoundChannelVolumeMessage, AudioTransitionSoundChannelVolumeMessage, PauseAudio,
    PlaySound, SoundEffect, SoundEffectWriters, StopSound,
};

use bevy::ecs::{message::MessageWriter, system::SystemParam};
use lifestream_types::{sound::volume_ratio, SoundChannel, SoundPan, SoundTempo};
use std::time::Duration;

/// Duration of a sound command tick.
const TICK: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// Pan of the channel effects: center.
const CENTER_PAN: u16 = 0x40;

/// Groups the audio message writers of the run.
#[derive(SystemParam)]
pub(crate) struct AudioWriters<'w> {
    /// Sound-effect channel writers.
    effects: SoundEffectWriters<'w>,
    /// Music commands.
    music: MessageWriter<'w, AudioCommandMessage>,
    /// Pause requests.
    pauses: MessageWriter<'w, PauseAudio>,
}

/// Writes the audio messages of the sound requests.
pub(crate) fn play(sounds: Vec<Sound>, writers: &mut AudioWriters) {
    for sound in sounds {
        match sound {
            Sound::Play { channel: index, id } => {
                if let Some(channel) = SoundChannel::sound_effect(index) {
                    writers.effects.plays.write(PlaySound {
                        sound_id: SoundEffect::Id(id),
                        channel,
                        pan: SoundPan::from_raw(CENTER_PAN),
                    });
                }
            }
            Sound::Volume {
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
            Sound::VolumeTransition {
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
            Sound::StopChannels => {
                for channel in SoundChannel::sound_effect_channels() {
                    writers.effects.stops.write(StopSound { channel });
                }
            }
            Sound::EffectsVolumeTransition { ticks, volume } => {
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
            Sound::MusicVolumeTransition { ticks, volume } => {
                writers
                    .music
                    .write(AudioCommandMessage::TransitionMusicVolume {
                        duration: TICK * u32::from(ticks),
                        target: volume,
                    });
            }
            Sound::EffectsPan(pan) => {
                for channel in SoundChannel::sound_effect_channels() {
                    writers.effects.pans.write(AudioSetSoundChannelPanMessage {
                        channel,
                        pan: SoundPan::from_raw(pan),
                    });
                }
            }
            Sound::EffectsVolume(volume) => {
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
            Sound::EffectsTempo(tempo) => {
                for channel in SoundChannel::sound_effect_channels() {
                    writers
                        .effects
                        .tempos
                        .write(AudioSetSoundChannelTempoMessage {
                            channel,
                            tempo: SoundTempo::from_raw(u16::from(tempo as u8)),
                        });
                }
            }
            Sound::Music(track) => {
                writers
                    .music
                    .write(AudioCommandMessage::PlayMusic { track });
            }
            Sound::StopMusic => {
                writers.music.write(AudioCommandMessage::StopMusic);
            }
            Sound::MusicVolume(value) => {
                writers
                    .music
                    .write(AudioCommandMessage::SetMusicVolume { value });
            }
            Sound::PauseAll(paused) => {
                writers.pauses.write(PauseAudio { paused });
            }
        }
    }
}

/// Stops the effect channels, resumes the audio and restores the channel
/// volume, pan and tempo.
///
/// The music keeps its state: the run's end sets it for the return field.
pub(crate) fn reset_channels(writers: &mut AudioWriters) {
    writers.pauses.write(PauseAudio { paused: false });
    writers.effects.reset(true);
}
