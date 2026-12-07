//! Converts the sound requests of a battle tick into audio messages.
//!
//! Pans use `0..=0x7f` source values. Sound `0` stops its channel.

use crate::sim::sound::SoundRequest;
use lifestream_media::audio::{
    AudioCommandMessage, PlaySound, SoundEffect, SoundEffectWriters, StopSound,
};

use bevy::ecs::{message::MessageWriter, system::SystemParam};
use lifestream_types::{SoundChannel, SoundPan};

/// Groups the audio message writers of the battle.
#[derive(SystemParam)]
pub(crate) struct AudioWriters<'w> {
    /// Sound-effect channel writers.
    effects: SoundEffectWriters<'w>,
    /// Music commands.
    music: MessageWriter<'w, AudioCommandMessage>,
}

/// Writes the audio messages of the sound requests.
pub(crate) fn play(sounds: Vec<SoundRequest>, writers: &mut AudioWriters) {
    for sound in sounds {
        match sound {
            SoundRequest::Music(track) => {
                writers
                    .music
                    .write(AudioCommandMessage::PlayMusic { track });
            }
            SoundRequest::StopMusic => {
                writers.music.write(AudioCommandMessage::StopMusic);
            }
            SoundRequest::Sound {
                id,
                channel: index,
                pan,
            } => {
                let Some(channel) = SoundChannel::sound_effect(index) else {
                    continue;
                };
                if id == 0 {
                    writers.effects.stops.write(StopSound { channel });
                } else {
                    writers.effects.plays.write(PlaySound {
                        sound_id: SoundEffect::Id(id),
                        channel,
                        pan: SoundPan::from_raw(u16::from(pan)),
                    });
                }
            }
        }
    }
}

/// Stops the effect channels and restores their volume and pan.
pub(crate) fn reset_channels(writers: &mut AudioWriters) {
    writers.effects.reset(false);
}
