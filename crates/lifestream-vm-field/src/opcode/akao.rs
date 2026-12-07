//! AKAO operation parsing for [`FieldOpcode::Akao`] and [`FieldOpcode::Akao2`].
//!
//! The field `AKAO` opcodes share a common operation byte. Several raw operation
//! values differ only by channel or by the number of simultaneous sound-effect
//! channels. This module parses those raw values into a typed
//! [`AkaoOperation`] enum with typed selector fields.

use binrw::{BinRead, BinResult, Endian};

/// FF7 sound-effect channel targeted by AKAO operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AkaoChannel {
    /// Channel #1.
    Channel1,
    /// Channel #2.
    Channel2,
    /// Channel #3.
    Channel3,
    /// Channel #4.
    Channel4,
}

/// Typed AKAO operation selector shared by `AKAO` and `AKAO2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AkaoOperation {
    /// Play a field music track.
    PlayMusic,
    /// Crossfade to a field music track.
    ///
    /// The fade speed is in 1/60th-second ticks. The old track fades
    /// out at half the speed, then the new track fades in at the full
    /// speed.
    CrossfadeMusic,
    /// Raw `0x15`: the PC sound dispatcher only writes a debug message.
    ///
    /// Unused in the field data.
    DebugMessage,
    /// Play a sound effect on consecutive channels.
    PlaySoundEffect1,
    /// Play a sound effect on two consecutive channels.
    PlaySoundEffect2,
    /// Play a sound effect on three consecutive channels.
    PlaySoundEffect3,
    /// Play a sound effect on four consecutive channels.
    PlaySoundEffect4,
    /// Play a sound effect on a specific channel.
    PlaySoundEffect { channel: AkaoChannel },
    /// Play a sound effect on the dedicated menu channel.
    PlayMenuSoundEffect,
    /// Resume music and sound-effect playback.
    ResumePlaybackAll,
    /// Pause music and sound-effect playback.
    PausePlaybackAll,
    /// Raw `0x9A`: resumes the music; unused in the field data.
    ResumeMusicPlayback,
    /// Raw `0x9B`: pauses the music; unused in the field data.
    PauseMusicPlayback,
    /// Raw `0x9C`: resumes the sound effects; unused in the field data.
    ResumeSoundEffectPlayback,
    /// Raw `0x9D`: pauses the sound effects; unused in the field data.
    PauseSoundEffectPlayback,
    /// Set the volume for a sound-effect channel.
    SetVolume { channel: AkaoChannel },
    /// Transition the volume for a sound-effect channel.
    TransitionVolume { channel: AkaoChannel },
    /// Set the stereo pan for a sound-effect channel.
    SetPan { channel: AkaoChannel },
    /// Transition the stereo pan for a sound-effect channel.
    TransitionPan { channel: AkaoChannel },
    /// Set the tempo for a sound-effect channel.
    SetTempo { channel: AkaoChannel },
    /// Transition the tempo for a sound-effect channel.
    TransitionTempo { channel: AkaoChannel },
    /// Set the volume for sound-effect channels `#1..#4`.
    SetVolumeAll,
    /// Transition the volume for sound-effect channels `#1..#4`.
    TransitionVolumeAll,
    /// Set the stereo pan for sound-effect channels `#1..#4`.
    SetPanAll,
    /// Transition the stereo pan for sound-effect channels `#1..#4`.
    TransitionPanAll,
    /// Set the tempo for sound-effect channels `#1..#4`.
    SetTempoAll,
    /// Transition the tempo for sound-effect channels `#1..#4`.
    TransitionTempoAll,
    /// Raw `0xC0`: sets the music volume to the first parameter.
    SetMusicVolume,
    /// Transition the music volume to a target value.
    TransitionMusicVolume,
    /// Transition the music volume from a starting value to a target value.
    TransitionMusicVolumeFromTo,
    /// Raw `0xC8`: sets the music balance; the PC sound driver ignores it.
    SetMusicBalance,
    /// Transition the music balance to a target value.
    TransitionMusicBalance,
    /// Transition the music balance from a starting value to a target value.
    TransitionMusicBalanceFromTo,
    /// Raw `0xD0`: sets the music tempo; unused in the field data.
    SetMusicTempo,
    /// Transition the music tempo to a target value.
    TransitionMusicTempo,
    /// Transition the music tempo from a starting value to a target value.
    TransitionMusicTempoFromTo,
    /// Stop music playback.
    StopMusic,
    /// Stop sound-effect playback on channels `#1..#4`.
    StopSoundEffects,
    /// Raw `0xDA`: the PC sound dispatcher has no handler, so the packet has no effect.
    ///
    /// Used once, in field `fship_25`.
    UnhandledDa,
    /// Raw `0xE4`: the PC sound dispatcher has no handler, so the packet has no effect.
    ///
    /// Used in `startmap`, `jetin1`, `crcin_1`, `crcin_2`, `games_2` and `blackbg4`.
    UnhandledE4,
}

impl BinRead for AkaoOperation {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let raw = u8::read_options(reader, endian, ())?;
        let position = match reader.stream_position() {
            Ok(pos) => pos.saturating_sub(1),
            Err(_) => 0,
        };

        let operation = match raw {
            // Currently unused in ./ff7 field data.
            0x10 | 0x14 => Self::PlayMusic,
            // Currently unused in ./ff7 field data.
            0x15 => Self::DebugMessage,
            // Currently unused in ./ff7 field data.
            0x18 | 0x19 => Self::CrossfadeMusic,
            0x20 => Self::PlaySoundEffect1,
            0x21 => Self::PlaySoundEffect2,
            0x22 => Self::PlaySoundEffect3,
            0x23 => Self::PlaySoundEffect4,
            0x24 => Self::PlaySoundEffect1,
            0x25 => Self::PlaySoundEffect2,
            0x26 => Self::PlaySoundEffect3,
            0x27 => Self::PlaySoundEffect4,
            0x28 => Self::PlaySoundEffect {
                channel: AkaoChannel::Channel1,
            },
            0x29 => Self::PlaySoundEffect {
                channel: AkaoChannel::Channel2,
            },
            0x2A => Self::PlaySoundEffect {
                channel: AkaoChannel::Channel3,
            },
            0x2B => Self::PlaySoundEffect {
                channel: AkaoChannel::Channel4,
            },
            // Currently unused in ./ff7 field data.
            0x30 => Self::PlayMenuSoundEffect,
            // Currently unused in ./ff7 field data.
            0x98 => Self::ResumePlaybackAll,
            // Currently unused in ./ff7 field data.
            0x99 => Self::PausePlaybackAll,
            // Currently unused in ./ff7 field data.
            0x9A => Self::ResumeMusicPlayback,
            // Currently unused in ./ff7 field data.
            0x9B => Self::PauseMusicPlayback,
            // Currently unused in ./ff7 field data.
            0x9C => Self::ResumeSoundEffectPlayback,
            // Currently unused in ./ff7 field data.
            0x9D => Self::PauseSoundEffectPlayback,
            0xA0 => Self::SetVolume {
                channel: AkaoChannel::Channel1,
            },
            0xA1 => Self::SetVolume {
                channel: AkaoChannel::Channel2,
            },
            0xA2 => Self::SetVolume {
                channel: AkaoChannel::Channel3,
            },
            0xA3 => Self::SetVolume {
                channel: AkaoChannel::Channel4,
            },
            0xA4 => Self::TransitionVolume {
                channel: AkaoChannel::Channel1,
            },
            0xA5 => Self::TransitionVolume {
                channel: AkaoChannel::Channel2,
            },
            0xA6 => Self::TransitionVolume {
                channel: AkaoChannel::Channel3,
            },
            0xA7 => Self::TransitionVolume {
                channel: AkaoChannel::Channel4,
            },
            0xA8 => Self::SetPan {
                channel: AkaoChannel::Channel1,
            },
            // Currently unused in ./ff7 field data.
            0xA9 => Self::SetPan {
                channel: AkaoChannel::Channel2,
            },
            0xAA => Self::SetPan {
                channel: AkaoChannel::Channel3,
            },
            // Currently unused in ./ff7 field data.
            0xAB => Self::SetPan {
                channel: AkaoChannel::Channel4,
            },
            0xAC => Self::TransitionPan {
                channel: AkaoChannel::Channel1,
            },
            0xAD => Self::TransitionPan {
                channel: AkaoChannel::Channel2,
            },
            0xAE => Self::TransitionPan {
                channel: AkaoChannel::Channel3,
            },
            // Currently unused in ./ff7 field data.
            0xAF => Self::TransitionPan {
                channel: AkaoChannel::Channel4,
            },
            0xB0 => Self::SetTempo {
                channel: AkaoChannel::Channel1,
            },
            0xB1 => Self::SetTempo {
                channel: AkaoChannel::Channel2,
            },
            0xB2 => Self::SetTempo {
                channel: AkaoChannel::Channel3,
            },
            0xB3 => Self::SetTempo {
                channel: AkaoChannel::Channel4,
            },
            0xB4 => Self::TransitionTempo {
                channel: AkaoChannel::Channel1,
            },
            0xB5 => Self::TransitionTempo {
                channel: AkaoChannel::Channel2,
            },
            // Currently unused in ./ff7 field data.
            0xB6 => Self::TransitionTempo {
                channel: AkaoChannel::Channel3,
            },
            // Currently unused in ./ff7 field data.
            0xB7 => Self::TransitionTempo {
                channel: AkaoChannel::Channel4,
            },
            0xB8 => Self::SetVolumeAll,
            0xB9 => Self::TransitionVolumeAll,
            // Currently unused in ./ff7 field data.
            0xBA => Self::SetPanAll,
            // Currently unused in ./ff7 field data.
            0xBB => Self::TransitionPanAll,
            // Currently unused in ./ff7 field data.
            0xBC => Self::SetTempoAll,
            // Currently unused in ./ff7 field data.
            0xBD => Self::TransitionTempoAll,
            0xC0 => Self::SetMusicVolume,
            0xC1 => Self::TransitionMusicVolume,
            0xC2 => Self::TransitionMusicVolumeFromTo,
            0xC8 => Self::SetMusicBalance,
            0xC9 => Self::TransitionMusicBalance,
            0xCA => Self::TransitionMusicBalanceFromTo,
            // Currently unused in ./ff7 field data.
            0xD0 => Self::SetMusicTempo,
            // Currently unused in ./ff7 field data.
            0xD1 => Self::TransitionMusicTempo,
            // Currently unused in ./ff7 field data.
            0xD2 => Self::TransitionMusicTempoFromTo,
            0xDA => Self::UnhandledDa,
            0xE4 => Self::UnhandledE4,
            0xF0 => Self::StopMusic,
            // Currently unused in ./ff7 field data.
            0xF1 => Self::StopSoundEffects,
            _ => {
                return Err(binrw::Error::AssertFail {
                    pos: position,
                    message: format!("invalid AKAO operation: {raw:#04x}"),
                });
            }
        };

        Ok(operation)
    }
}
