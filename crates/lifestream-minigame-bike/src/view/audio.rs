//! Converts the sound requests of a simulation frame into audio messages.
//!
//! Channel volumes use `0..=0x7f` source values and become linear ratios of
//! `value / 127`.

use crate::sim::SoundCue;
use lifestream_media::audio::{
    AudioCommandMessage, AudioSetSoundChannelPanMessage, AudioSetSoundChannelTempoMessage,
    AudioSetSoundChannelVolumeMessage, AudioTransitionSoundChannelVolumeMessage, PlaySound,
    SoundEffect, SoundEffectWriters, StopSound,
};

use bevy::ecs::{message::MessageWriter, system::SystemParam};
use lifestream_types::{SoundChannel, SoundPan, SoundTempo};
use std::time::Duration;

/// Duration of a 30 Hz frame.
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 30);

/// Groups the audio message writers of the bike scene.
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
            SoundCue::Play { id, channel } => {
                writers.effects.plays.write(PlaySound {
                    sound_id: SoundEffect::Id(id),
                    channel,
                    pan: SoundPan::center(),
                });
            }
            SoundCue::Stop(channel) => {
                writers.effects.stops.write(StopSound { channel });
            }
            SoundCue::Volume { channel, value } => {
                writers
                    .effects
                    .volumes
                    .write(AudioSetSoundChannelVolumeMessage {
                        channel,
                        value: f32::from(value) / 127.0,
                    });
            }
            SoundCue::Pan { channel, value } => {
                writers.effects.pans.write(AudioSetSoundChannelPanMessage {
                    channel,
                    pan: SoundPan::from_raw(u16::from(value)),
                });
            }
            SoundCue::Tempo { channel, value } => {
                writers
                    .effects
                    .tempos
                    .write(AudioSetSoundChannelTempoMessage {
                        channel,
                        tempo: SoundTempo::from_raw(u16::from(value)),
                    });
            }
            SoundCue::FadeOut { frames } => {
                for channel in SoundChannel::sound_effect_channels() {
                    writers.effects.volume_transitions.write(
                        AudioTransitionSoundChannelVolumeMessage {
                            channel,
                            duration: FRAME * u32::from(frames),
                            value: 0.0,
                        },
                    );
                }
            }
            SoundCue::MusicVolume(value) => {
                writers.music.write(AudioCommandMessage::SetMusicVolume {
                    value: u16::from(value),
                });
            }
        }
    }
}

/// Restores the neutral volume, pan and tempo of the sound channels.
pub(crate) fn reset_channels(writers: &mut AudioWriters) {
    writers.effects.reset(true);
    writers.music.write(AudioCommandMessage::StopMusic);
}
