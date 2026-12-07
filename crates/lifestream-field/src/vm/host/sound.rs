//! Applies the sound commands of field scripts as audio messages.
//!
//! Commands become music commands, sound-play and sound-stop requests and
//! sound-channel updates; the audio systems keep authority over playback state.

use bevy::ecs::{message::MessageWriter, system::SystemParam};
use lifestream_vm_field::SoundCommand;
use log::info;

use lifestream_media::audio::{
    AudioCommandMessage, AudioSetSoundChannelPanMessage, AudioSetSoundChannelTempoMessage,
    AudioSetSoundChannelVolumeMessage, AudioTransitionSoundChannelPanMessage,
    AudioTransitionSoundChannelTempoMessage, AudioTransitionSoundChannelVolumeMessage, PlaySound,
    SoundEffect, StopSound,
};

/// Groups the message writers of the sound commands.
#[derive(SystemParam)]
pub(super) struct FieldSoundCommandWriters<'w> {
    /// Writer for [`AudioCommandMessage`].
    audio_commands: MessageWriter<'w, AudioCommandMessage>,
    /// Writer for [`AudioSetSoundChannelVolumeMessage`].
    sound_channel_volumes: MessageWriter<'w, AudioSetSoundChannelVolumeMessage>,
    /// Writer for [`AudioTransitionSoundChannelVolumeMessage`].
    sound_channel_volume_transitions: MessageWriter<'w, AudioTransitionSoundChannelVolumeMessage>,
    /// Writer for [`AudioSetSoundChannelPanMessage`].
    sound_channel_pans: MessageWriter<'w, AudioSetSoundChannelPanMessage>,
    /// Writer for [`AudioTransitionSoundChannelPanMessage`].
    sound_channel_pan_transitions: MessageWriter<'w, AudioTransitionSoundChannelPanMessage>,
    /// Writer for [`AudioSetSoundChannelTempoMessage`].
    sound_channel_tempos: MessageWriter<'w, AudioSetSoundChannelTempoMessage>,
    /// Writer for [`AudioTransitionSoundChannelTempoMessage`].
    sound_channel_tempo_transitions: MessageWriter<'w, AudioTransitionSoundChannelTempoMessage>,
    /// Writer for [`PlaySound`].
    sfx_messages: MessageWriter<'w, PlaySound>,
    /// Writer for [`StopSound`].
    sfx_stop_messages: MessageWriter<'w, StopSound>,
}

/// Applies a sound command of a field script as engine messages.
pub(super) fn apply(command: &SoundCommand, writers: &mut FieldSoundCommandWriters) {
    match command {
        SoundCommand::PlayMusic { track } => {
            writers
                .audio_commands
                .write(AudioCommandMessage::PlayMusic { track: *track });
        }
        SoundCommand::SetMusicVolume { value } => {
            writers
                .audio_commands
                .write(AudioCommandMessage::SetMusicVolume { value: *value });
        }
        SoundCommand::TransitionMusicVolume { duration, target } => {
            writers
                .audio_commands
                .write(AudioCommandMessage::TransitionMusicVolume {
                    duration: duration.as_duration(),
                    target: *target,
                });
        }
        SoundCommand::TransitionMusicVolumeFrom {
            duration,
            start,
            target,
        } => {
            writers
                .audio_commands
                .write(AudioCommandMessage::TransitionMusicVolumeFrom {
                    duration: duration.as_duration(),
                    start: *start,
                    target: *target,
                });
        }
        SoundCommand::SetMusicBalance { .. } => {
            info!("Ignored field sound command: {:?}", command);
        }
        SoundCommand::TransitionMusicBalance { .. } => {
            info!("Ignored field sound command: {:?}", command);
        }
        SoundCommand::TransitionMusicBalanceFrom { .. } => {
            info!("Ignored field sound command: {:?}", command);
        }
        SoundCommand::SetMusicTempo { .. } => {
            info!("Ignored field sound command: {:?}", command);
        }
        SoundCommand::TransitionMusicTempo { .. } => {
            info!("Ignored field sound command: {:?}", command);
        }
        SoundCommand::TransitionMusicTempoFrom { .. } => {
            info!("Ignored field sound command: {:?}", command);
        }
        SoundCommand::StopMusic => {
            writers.audio_commands.write(AudioCommandMessage::StopMusic);
        }
        SoundCommand::SetMusicPlaybackState { playing } => {
            writers
                .audio_commands
                .write(AudioCommandMessage::SetMusicPlaybackState { playing: *playing });
        }
        SoundCommand::PlaySound {
            channel,
            effect_id,
            pan,
        } => {
            writers.sfx_messages.write(PlaySound {
                sound_id: SoundEffect::Id(*effect_id),
                channel: *channel,
                pan: *pan,
            });
        }
        SoundCommand::SetSoundPlaybackState { .. } => {
            info!("Ignored field sound command: {:?}", command);
        }
        SoundCommand::SetSoundChannelVolume { channel, value } => {
            writers
                .sound_channel_volumes
                .write(AudioSetSoundChannelVolumeMessage {
                    channel: *channel,
                    value: *value,
                });
        }
        SoundCommand::TransitionSoundChannelVolume {
            channel,
            duration,
            value,
        } => {
            writers.sound_channel_volume_transitions.write(
                AudioTransitionSoundChannelVolumeMessage {
                    channel: *channel,
                    duration: duration.as_duration(),
                    value: *value,
                },
            );
        }
        SoundCommand::SetSoundChannelPan { channel, pan } => {
            writers
                .sound_channel_pans
                .write(AudioSetSoundChannelPanMessage {
                    channel: *channel,
                    pan: *pan,
                });
        }
        SoundCommand::TransitionSoundChannelPan {
            channel,
            duration,
            pan,
        } => {
            writers
                .sound_channel_pan_transitions
                .write(AudioTransitionSoundChannelPanMessage {
                    channel: *channel,
                    duration: duration.as_duration(),
                    pan: *pan,
                });
        }
        SoundCommand::SetSoundChannelTempo { channel, tempo } => {
            writers
                .sound_channel_tempos
                .write(AudioSetSoundChannelTempoMessage {
                    channel: *channel,
                    tempo: *tempo,
                });
        }
        SoundCommand::TransitionSoundChannelTempo {
            channel,
            duration,
            tempo,
        } => {
            writers.sound_channel_tempo_transitions.write(
                AudioTransitionSoundChannelTempoMessage {
                    channel: *channel,
                    duration: duration.as_duration(),
                    tempo: *tempo,
                },
            );
        }
        SoundCommand::StopSound { channel } => {
            writers
                .sfx_stop_messages
                .write(StopSound { channel: *channel });
        }
        SoundCommand::SetBattleMusic { track } => {
            writers
                .audio_commands
                .write(AudioCommandMessage::SetBattleMusic { track: *track });
        }
        SoundCommand::SetPostBattleMusic { track } => {
            writers
                .audio_commands
                .write(AudioCommandMessage::SetPostBattleMusic { track: *track });
        }
        SoundCommand::MutePostBattleMusic => {
            writers
                .audio_commands
                .write(AudioCommandMessage::MutePostBattleMusic);
        }
        SoundCommand::CrossfadeMusic {
            track,
            fade_out,
            fade_in,
        } => {
            writers
                .audio_commands
                .write(AudioCommandMessage::CrossfadeMusic {
                    track: *track,
                    fade_out: fade_out.as_duration(),
                    fade_in: fade_in.as_duration(),
                });
        }
    }
}
