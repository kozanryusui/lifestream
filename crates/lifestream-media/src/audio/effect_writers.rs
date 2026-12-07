//! Groups the message writers of the sound-effect channels.
//!
//! Scenes that drive the four sound-effect channels with their own sound
//! requests, such as the minigames, embed [`SoundEffectWriters`] in their
//! audio system parameters and restore the channels through
//! [`SoundEffectWriters::reset`] when they end.

use super::{
    AudioSetSoundChannelPanMessage, AudioSetSoundChannelTempoMessage,
    AudioSetSoundChannelVolumeMessage, AudioTransitionSoundChannelVolumeMessage, PlaySound,
    StopSound,
};

use bevy::ecs::{message::MessageWriter, system::SystemParam};
use lifestream_types::{SoundChannel, SoundPan, SoundTempo};

/// Writes playback, stop, volume, pan and tempo messages for sound-effect channels.
#[derive(SystemParam)]
pub struct SoundEffectWriters<'w> {
    /// Sound playback.
    pub plays: MessageWriter<'w, PlaySound>,
    /// Sound stops.
    pub stops: MessageWriter<'w, StopSound>,
    /// Channel volumes.
    pub volumes: MessageWriter<'w, AudioSetSoundChannelVolumeMessage>,
    /// Channel volume transitions.
    pub volume_transitions: MessageWriter<'w, AudioTransitionSoundChannelVolumeMessage>,
    /// Channel pans.
    pub pans: MessageWriter<'w, AudioSetSoundChannelPanMessage>,
    /// Channel tempos.
    pub tempos: MessageWriter<'w, AudioSetSoundChannelTempoMessage>,
}

impl SoundEffectWriters<'_> {
    /// Stops sound-effect channels `#1` through `#4` and restores full volume and center pan.
    ///
    /// With `tempo`, the channels also return to the native tempo. Scenes
    /// that never change a channel tempo pass `false`.
    pub fn reset(&mut self, tempo: bool) {
        for channel in SoundChannel::sound_effect_channels() {
            self.stops.write(StopSound { channel });
            self.volumes.write(AudioSetSoundChannelVolumeMessage {
                channel,
                value: 1.0,
            });
            if tempo {
                self.tempos.write(AudioSetSoundChannelTempoMessage {
                    channel,
                    tempo: SoundTempo::native(),
                });
            }
            self.pans.write(AudioSetSoundChannelPanMessage {
                channel,
                pan: SoundPan::center(),
            });
        }
    }
}
