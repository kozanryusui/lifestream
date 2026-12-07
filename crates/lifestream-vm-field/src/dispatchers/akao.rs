//! AKAO opcode handlers.
//!
//! `AKAO` and `AKAO2` share the same operation set and differ only in the size
//! of `param1`. The dispatcher resolves raw operand banks once, then emits a
//! small set of generic audio commands that does not expose AKAO naming on the
//! public surface.

use crate::command::SoundCommand;

use crate::handler_macros::{handlers, warn_state};
use crate::opcode::*;
use crate::ratio::Ratio;
use lifestream_types::{FrameDuration, SoundChannel, SoundPan, SoundTempo};

use std::convert::TryFrom;

impl<'vm, 'step> crate::current_context::CurrentContext<'vm, 'step> {
    /// Emits either [`SoundCommand::PlaySound`] or [`SoundCommand::StopSound`]
    /// for a resolved sound-effect request.
    ///
    /// Sound id `0` also sets the channel volume back to `0x7f`, which ends a
    /// volume transition: a low volume that a field sets for its sounds
    /// otherwise stays on the channel in later fields. A volume command after
    /// the stop in the same frame still applies, because both commands keep
    /// script order.
    pub(crate) fn emit_sound_effect_action(
        &mut self,
        channel: SoundChannel,
        effect_id: u16,
        pan: u16,
    ) {
        if effect_id == 0 {
            self.send_sound(SoundCommand::StopSound { channel });
            self.send_sound(SoundCommand::SetSoundChannelVolume {
                channel,
                value: 1.0,
            });
        } else {
            self.send_sound(SoundCommand::PlaySound {
                channel,
                effect_id,
                pan: SoundPan::from_raw(pan),
            });
        }
    }

    /// Emits a typed audio command sequence for an AKAO operation.
    ///
    /// The wiki page does not document the effect-id operand for opcode `0x30`.
    /// Assume that `param1` stores the effect id and keep the pan fixed to
    /// center, matching the dedicated menu-sound behavior.
    fn emit_akao_operation(
        &mut self,
        operation: &AkaoOperation,
        param1: u16,
        param2: u16,
        param3: u16,
        param4: u16,
        param5: u16,
    ) {
        match operation {
            // Currently unused in FF7 data.
            AkaoOperation::PlayMusic => {
                let Ok(track_index) = u8::try_from(param1) else {
                    warn_state!(self, "AKAO music index does not fit into u8"; param1);
                    return;
                };

                let Some(track) = self.akao_music_track_id(track_index) else {
                    warn_state!(self, "AKAO music index is out of range for the loaded field"; track_index);
                    return;
                };

                if track == 0 {
                    self.send_sound(SoundCommand::StopMusic);
                } else {
                    self.send_sound(SoundCommand::PlayMusic { track });
                }
            }
            // Currently unused in FF7 data.
            AkaoOperation::CrossfadeMusic => {
                let Ok(track_index) = u8::try_from(param1) else {
                    warn_state!(self, "AKAO crossfade music index does not fit into u8"; param1);
                    return;
                };

                let Some(track) = self.akao_music_track_id(track_index) else {
                    warn_state!(self, "AKAO crossfade music index is out of range"; track_index);
                    return;
                };

                if track == 0 {
                    self.send_sound(SoundCommand::StopMusic);
                    return;
                }

                // The speed parameter (param2) is in 1/60th-second
                // ticks. Convert to 30fps frame counts and apply the
                // halved fade-out speed from the original engine.
                let fade_out = FrameDuration(param2 / 4);
                let fade_in = FrameDuration(param2 / 2);
                self.send_sound(SoundCommand::CrossfadeMusic {
                    track,
                    fade_out,
                    fade_in,
                });
            }
            // The sound driver has no handler for these packets.
            AkaoOperation::DebugMessage
            | AkaoOperation::UnhandledDa
            | AkaoOperation::UnhandledE4 => {}
            AkaoOperation::PlaySoundEffect1 => {
                self.emit_sound_effect_action(SoundChannel::Channel1, param2, param1);
            }
            // A group with a second sound of 0 plays only channel 1 and leaves
            // the other channels alone. Otherwise channels 1 and 2 always take
            // their sound (0 stops the channel), and channels 3 and 4 change
            // only for a sound other than 0.
            AkaoOperation::PlaySoundEffect2
            | AkaoOperation::PlaySoundEffect3
            | AkaoOperation::PlaySoundEffect4 => {
                self.emit_sound_effect_action(SoundChannel::Channel1, param2, param1);
                if param3 != 0 {
                    self.emit_sound_effect_action(SoundChannel::Channel2, param3, param1);
                    let rest = match operation {
                        AkaoOperation::PlaySoundEffect3 => [param4, 0],
                        AkaoOperation::PlaySoundEffect4 => [param4, param5],
                        _ => [0, 0],
                    };
                    for (channel, sound) in [SoundChannel::Channel3, SoundChannel::Channel4]
                        .into_iter()
                        .zip(rest)
                    {
                        if sound != 0 {
                            self.emit_sound_effect_action(channel, sound, param1);
                        }
                    }
                }
            }
            AkaoOperation::PlaySoundEffect { channel } => {
                self.emit_sound_effect_action((*channel).into(), param2, param1);
            }
            // Currently unused in FF7 data.
            AkaoOperation::PlayMenuSoundEffect => {
                self.emit_sound_effect_action(SoundChannel::Menu, param1, 64);
            }
            // Currently unused in FF7 data.
            AkaoOperation::ResumePlaybackAll => {
                self.send_sound(SoundCommand::SetMusicPlaybackState { playing: true });
                self.send_sound(SoundCommand::SetSoundPlaybackState { playing: true });
            }
            // Currently unused in FF7 data.
            AkaoOperation::PausePlaybackAll => {
                self.send_sound(SoundCommand::SetMusicPlaybackState { playing: false });
                self.send_sound(SoundCommand::SetSoundPlaybackState { playing: false });
            }
            // Currently unused in FF7 data.
            AkaoOperation::ResumeMusicPlayback => {
                self.send_sound(SoundCommand::SetMusicPlaybackState { playing: true });
            }
            // Currently unused in FF7 data.
            AkaoOperation::PauseMusicPlayback => {
                self.send_sound(SoundCommand::SetMusicPlaybackState { playing: false });
            }
            // Currently unused in FF7 data.
            AkaoOperation::ResumeSoundEffectPlayback => {
                self.send_sound(SoundCommand::SetSoundPlaybackState { playing: true });
            }
            // Currently unused in FF7 data.
            AkaoOperation::PauseSoundEffectPlayback => {
                self.send_sound(SoundCommand::SetSoundPlaybackState { playing: false });
            }
            AkaoOperation::SetVolume { channel } => {
                self.send_sound(SoundCommand::SetSoundChannelVolume {
                    channel: (*channel).into(),
                    value: Ratio::from_nths(param1, 127).as_f32(),
                });
            }
            AkaoOperation::TransitionVolume { channel } => {
                // The duration is in 1/60th-second ticks; divide by 2
                // for 30fps frames.
                self.send_sound(SoundCommand::TransitionSoundChannelVolume {
                    channel: (*channel).into(),
                    duration: FrameDuration(param1 / 2),
                    value: Ratio::from_nths(param2, 127).as_f32(),
                });
            }
            // Currently unused in FF7 data for channel 2 and channel 4.
            AkaoOperation::SetPan { channel } => {
                self.send_sound(SoundCommand::SetSoundChannelPan {
                    channel: (*channel).into(),
                    pan: SoundPan::from_raw(param1),
                });
            }
            // Currently unused in FF7 data for channel 4.
            AkaoOperation::TransitionPan { channel } => {
                // The duration is in 1/60th-second ticks; divide by 2
                // for 30fps frames.
                self.send_sound(SoundCommand::TransitionSoundChannelPan {
                    channel: (*channel).into(),
                    duration: FrameDuration(param1 / 2),
                    pan: SoundPan::from_raw(param2),
                });
            }
            AkaoOperation::SetTempo { channel } => {
                self.send_sound(SoundCommand::SetSoundChannelTempo {
                    channel: (*channel).into(),
                    tempo: SoundTempo::from_raw(param1),
                });
            }
            // Currently unused in FF7 data for channel 3 and channel 4.
            AkaoOperation::TransitionTempo { channel } => {
                // The duration is in 1/60th-second ticks; divide by 2
                // for 30fps frames.
                self.send_sound(SoundCommand::TransitionSoundChannelTempo {
                    channel: (*channel).into(),
                    duration: FrameDuration(param1 / 2),
                    tempo: SoundTempo::from_raw(param2),
                });
            }
            AkaoOperation::SetVolumeAll => {
                for channel in SoundChannel::sound_effect_channels() {
                    self.send_sound(SoundCommand::SetSoundChannelVolume {
                        channel,
                        value: Ratio::from_nths(param1, 127).as_f32(),
                    });
                }
            }
            AkaoOperation::TransitionVolumeAll => {
                // The duration is in 1/60th-second ticks; divide by 2
                // for 30fps frames.
                for channel in SoundChannel::sound_effect_channels() {
                    self.send_sound(SoundCommand::TransitionSoundChannelVolume {
                        channel,
                        duration: FrameDuration(param1 / 2),
                        value: Ratio::from_nths(param2, 127).as_f32(),
                    });
                }
            }
            // Currently unused in FF7 data.
            AkaoOperation::SetPanAll => {
                for channel in SoundChannel::sound_effect_channels() {
                    self.send_sound(SoundCommand::SetSoundChannelPan {
                        channel,
                        pan: SoundPan::from_raw(param1),
                    });
                }
            }
            // Currently unused in FF7 data.
            AkaoOperation::TransitionPanAll => {
                // The duration is in 1/60th-second ticks; divide by 2
                // for 30fps frames.
                for channel in SoundChannel::sound_effect_channels() {
                    self.send_sound(SoundCommand::TransitionSoundChannelPan {
                        channel,
                        duration: FrameDuration(param1 / 2),
                        pan: SoundPan::from_raw(param2),
                    });
                }
            }
            // Currently unused in FF7 data.
            AkaoOperation::SetTempoAll => {
                for channel in SoundChannel::sound_effect_channels() {
                    self.send_sound(SoundCommand::SetSoundChannelTempo {
                        channel,
                        tempo: SoundTempo::from_raw(param1),
                    });
                }
            }
            // Currently unused in FF7 data.
            AkaoOperation::TransitionTempoAll => {
                // The duration is in 1/60th-second ticks; divide by 2
                // for 30fps frames.
                for channel in SoundChannel::sound_effect_channels() {
                    self.send_sound(SoundCommand::TransitionSoundChannelTempo {
                        channel,
                        duration: FrameDuration(param1 / 2),
                        tempo: SoundTempo::from_raw(param2),
                    });
                }
            }
            AkaoOperation::SetMusicVolume => {
                self.send_sound(SoundCommand::SetMusicVolume { value: param1 });
            }
            AkaoOperation::TransitionMusicVolume => {
                // The duration is in 1/60th-second ticks; divide by 2
                // for 30fps frames.
                self.send_sound(SoundCommand::TransitionMusicVolume {
                    duration: FrameDuration(param1 / 2),
                    target: param2,
                });
            }
            AkaoOperation::TransitionMusicVolumeFromTo => {
                // The duration is in 1/60th-second ticks; divide by 2
                // for 30fps frames.
                self.send_sound(SoundCommand::TransitionMusicVolumeFrom {
                    duration: FrameDuration(param1 / 2),
                    start: param2,
                    target: param3,
                });
            }
            // Balance commands (0xC8-0xCA) are unhandled in the original
            // sound driver dispatch. We emit them for completeness.
            AkaoOperation::SetMusicBalance => {
                self.send_sound(SoundCommand::SetMusicBalance { balance: param1 });
            }
            AkaoOperation::TransitionMusicBalance => {
                // Balance commands (0xC8-0xCA) are unhandled in the
                // original sound driver dispatch. We emit them anyway
                // for completeness. The duration is in 1/60th-second
                // ticks; divide by 2 for 30fps frames.
                self.send_sound(SoundCommand::TransitionMusicBalance {
                    duration: FrameDuration(param1 / 2),
                    target: param2,
                });
            }
            AkaoOperation::TransitionMusicBalanceFromTo => {
                // Balance commands are unhandled in the original sound
                // driver dispatch. The duration is in 1/60th-second
                // ticks; divide by 2 for 30fps frames.
                self.send_sound(SoundCommand::TransitionMusicBalanceFrom {
                    duration: FrameDuration(param1 / 2),
                    start: param2,
                    target: param3,
                });
            }
            // Currently unused in FF7 data.
            AkaoOperation::SetMusicTempo => {
                self.send_sound(SoundCommand::SetMusicTempo { value: param1 });
            }
            // Currently unused in FF7 data. The original sound driver
            // logs "NOT IMPLEMENTED" and falls back to setting tempo
            // directly. The duration is in 1/60th-second ticks; divide
            // by 2 for 30fps frames.
            AkaoOperation::TransitionMusicTempo => {
                self.send_sound(SoundCommand::TransitionMusicTempo {
                    duration: FrameDuration(param1 / 2),
                    target: param2,
                });
            }
            // Currently unused in FF7 data. The original sound driver
            // logs "NOT IMPLEMENTED" and falls back to setting tempo
            // directly. The duration is in 1/60th-second ticks; divide
            // by 2 for 30fps frames.
            AkaoOperation::TransitionMusicTempoFromTo => {
                self.send_sound(SoundCommand::TransitionMusicTempoFrom {
                    duration: FrameDuration(param1 / 2),
                    start: param2,
                    target: param3,
                });
            }
            AkaoOperation::StopMusic => {
                self.send_sound(SoundCommand::StopMusic);
            }
            // Currently unused in FF7 data.
            AkaoOperation::StopSoundEffects => {
                for channel in SoundChannel::sound_effect_channels() {
                    self.send_sound(SoundCommand::StopSound { channel });
                }
            }
        }
    }
}

handlers!(
    self;
    /// AKAO2: Placeholder dispatcher for the 16-bit `param1` variant.
    Akao2 {first_banks: BankPair, second_banks: BankPair, op_bank: LowNibbleBank, operation: AkaoOperation, param1: u16, param2: u16, param3: u16, param4: u16, param5: u16}  {
        let param1 = self.memory().read_u16(first_banks.high(), *param1);
        let param2 = self.memory().read_u16(first_banks.low(), *param2);
        let param3 = self.memory().read_u16(second_banks.high(), *param3);
        let param4 = self.memory().read_u16(second_banks.low(), *param4);
        let param5 = self.memory().read_u16(op_bank.id(), *param5);
        self.emit_akao_operation(operation, param1, param2, param3, param4, param5);
    },

    /// AKAO: Placeholder dispatcher for the byte-sized `param1` variant.
    ///
    /// This handler widens `param1` and then defers to the AKAO2 resolution path.
    Akao {first_banks: BankPair, second_banks: BankPair, op_bank: LowNibbleBank, operation: AkaoOperation, param1: u8, param2: u16, param3: u16, param4: u16, param5: u16}  {
        let param1 = u16::from(self.memory().read_u8(first_banks.high(), *param1));
        let param2 = self.memory().read_u16(first_banks.low(), *param2);
        let param3 = self.memory().read_u16(second_banks.high(), *param3);
        let param4 = self.memory().read_u16(second_banks.low(), *param4);
        let param5 = self.memory().read_u16(op_bank.id(), *param5);
        self.emit_akao_operation(operation, param1, param2, param3, param4, param5);
    },
);
