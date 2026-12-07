//! Converts the sound requests of a submarine tick into audio messages.
//!
//! Volumes and pans use `0..=0x7f` source values; volumes become linear
//! ratios of `value / 127`. Durations convert from 1/60 second units. The
//! warning loop plays as a looping preloaded voice whose sink volume follows
//! the requests; the cursor sound plays on the menu channel.

use super::scene_entity;
use crate::sim::sound::{Sound, WARNING_SOUND};
use lifestream_media::audio::{
    AudioCommandMessage, AudioSetSoundChannelVolumeMessage, AudioTransitionSoundChannelPanMessage,
    AudioTransitionSoundChannelVolumeMessage, PauseAudio, PlaySound, SoundEffect,
    SoundEffectWriters, SoundVoice, VoiceMode, VoiceSlot,
};

use bevy::{
    audio::Volume,
    ecs::{message::MessageWriter, system::SystemParam},
    prelude::*,
};
use lifestream_types::{sound::volume_ratio, SoundChannel, SoundPan};
use std::time::Duration;

/// Duration of a sound command unit.
const UNIT: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// Centered pan.
const CENTER_PAN: u16 = 0x40;

/// Marks the warning loop voice and holds its linear volume.
#[derive(Component)]
pub(crate) struct WarningVoice(pub f32);

/// Groups the audio message writers of the run.
#[derive(SystemParam)]
pub(crate) struct AudioWriters<'w> {
    /// Sound-effect channel writers.
    effects: SoundEffectWriters<'w>,
    /// Music commands.
    music: MessageWriter<'w, AudioCommandMessage>,
    /// Channel pan transitions.
    pan_transitions: MessageWriter<'w, AudioTransitionSoundChannelPanMessage>,
    /// Pause requests.
    pauses: MessageWriter<'w, PauseAudio>,
}

/// Writes the audio messages of the sound requests and drives the warning
/// loop voice.
pub(crate) fn play(
    sounds: Vec<Sound>,
    writers: &mut AudioWriters,
    commands: &mut Commands,
    warning: &mut Query<(Entity, &mut WarningVoice, Option<&mut AudioSink>)>,
) {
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
                            duration: UNIT * u32::from(ticks),
                            value: volume_ratio(volume),
                        },
                    );
                }
            }
            Sound::PanTransition {
                channel: index,
                ticks,
                pan,
            } => {
                if let Some(channel) = SoundChannel::sound_effect(index) {
                    writers
                        .pan_transitions
                        .write(AudioTransitionSoundChannelPanMessage {
                            channel,
                            duration: UNIT * u32::from(ticks),
                            pan: SoundPan::from_raw(pan),
                        });
                }
            }
            Sound::EffectsVolumeTransition { ticks, volume } => {
                for channel in SoundChannel::sound_effect_channels() {
                    writers.effects.volume_transitions.write(
                        AudioTransitionSoundChannelVolumeMessage {
                            channel,
                            duration: UNIT * u32::from(ticks),
                            value: volume_ratio(volume),
                        },
                    );
                }
            }
            Sound::Music(track) => {
                writers
                    .music
                    .write(AudioCommandMessage::PlayMusic { track });
            }
            Sound::MusicVolume(value) => {
                writers
                    .music
                    .write(AudioCommandMessage::SetMusicVolume { value });
            }
            Sound::MusicVolumeTransition { ticks, volume } => {
                writers
                    .music
                    .write(AudioCommandMessage::TransitionMusicVolume {
                        duration: UNIT * u32::from(ticks),
                        target: volume,
                    });
            }
            Sound::MusicVolumeFrom {
                ticks,
                start,
                volume,
            } => {
                writers
                    .music
                    .write(AudioCommandMessage::SetMusicVolume { value: start });
                writers
                    .music
                    .write(AudioCommandMessage::TransitionMusicVolume {
                        duration: UNIT * u32::from(ticks),
                        target: volume,
                    });
            }
            Sound::PauseAll(paused) => {
                writers.pauses.write(PauseAudio { paused });
            }
            Sound::Cursor => {
                writers.effects.plays.write(PlaySound {
                    sound_id: SoundEffect::Cursor,
                    channel: SoundChannel::Menu,
                    pan: SoundPan::center(),
                });
            }
            Sound::WarningLoop(None) => {
                for (entity, _, _) in warning.iter() {
                    commands.entity(entity).despawn();
                }
            }
            Sound::WarningLoop(Some(volume)) => {
                let level = volume_ratio(u16::from(volume));
                if warning.is_empty() {
                    commands.spawn((
                        WarningVoice(level),
                        SoundVoice {
                            sound: WARNING_SOUND,
                            pan: SoundPan::center(),
                            mode: VoiceMode::Loop,
                            slot: VoiceSlot::Preloaded,
                        },
                        scene_entity(),
                    ));
                }
                for (_, mut voice, _) in warning.iter_mut() {
                    voice.0 = level;
                }
            }
        }
    }
    // A voice gains its sink in the audio update after its spawn.
    for (_, voice, sink) in warning.iter_mut() {
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(voice.0));
        }
    }
}

/// Stops the effect channels and the warning loop, resumes the audio and
/// restores the channel volume, pan and tempo and the music volume.
pub(crate) fn reset_channels(
    writers: &mut AudioWriters,
    commands: &mut Commands,
    warning: &Query<(Entity, &mut WarningVoice, Option<&mut AudioSink>)>,
) {
    writers.pauses.write(PauseAudio { paused: false });
    writers.effects.reset(true);
    // The end of a run fades the music to 0; a field load keeps the music
    // volume, so the return field plays its song at full volume only after
    // this reset.
    writers
        .music
        .write(AudioCommandMessage::SetMusicVolume { value: 0x7f });
    for (entity, _, _) in warning.iter() {
        commands.entity(entity).despawn();
    }
}
