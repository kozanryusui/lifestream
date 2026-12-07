//! CMusc command parsing for [`FieldOpcode::CMusc`].
//!
//! The CMusc opcode (0xFD) is a configurable music command. It resolves
//! a track from the field AKAO table (same as `MUSIC`) and forwards
//! it to the global sound driver with a configurable command ID and
//! two extra parameters.
//!
//! The command byte selects the sound driver operation. It uses the
//! same command ID space as [`AkaoOperation`] but only music-related
//! commands are meaningful because the track field is always resolved
//! through the field music table.

use binrw::{BinRead, BinResult, Endian};

/// Sound driver command for the `CMusc` opcode.
///
/// CMusc delegates to the same sound driver entry point as `AKAO` and
/// `AKAO2`. The command byte selects the operation. Only music-related
/// commands are expected because CMusc always resolves the track field
/// through the field music table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CMuscCommand {
    /// Play a music track (command IDs 0x10 and 0x14).
    PlayMusic,
    /// Crossfade to a music track (command IDs 0x18 and 0x19).
    ///
    /// The first u16 parameter is the crossfade speed in 1/60th-second
    /// ticks. The fade-out runs at half the speed, followed by a
    /// fade-in at the full speed.
    CrossfadeMusic,
    /// Set the music volume immediately (command ID 0xC0).
    SetMusicVolume,
    /// Transition the music volume to a target (command ID 0xC1).
    TransitionMusicVolume,
    /// Transition the music volume from a starting value to a target value (command ID 0xC2).
    TransitionMusicVolumeFromTo,
    /// Stop music playback (command ID 0xF0).
    StopMusic,
    /// Stop all sound playback (command ID 0xF1).
    StopAllSounds,
}

impl BinRead for CMuscCommand {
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

        let command = match raw {
            0x10 | 0x14 => Self::PlayMusic,
            0x18 | 0x19 => Self::CrossfadeMusic,
            0xC0 => Self::SetMusicVolume,
            0xC1 => Self::TransitionMusicVolume,
            0xC2 => Self::TransitionMusicVolumeFromTo,
            0xF0 => Self::StopMusic,
            0xF1 => Self::StopAllSounds,
            _ => {
                return Err(binrw::Error::AssertFail {
                    pos: position,
                    message: format!("unknown CMusc command: {raw:#04x}"),
                });
            }
        };

        Ok(command)
    }
}
