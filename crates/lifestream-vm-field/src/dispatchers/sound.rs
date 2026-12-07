//! Audio opcode handlers.
//!
//! | Opcode | Post-battle track | Playback |
//! | --- | --- | --- |
//! | `MUSIC`, `MUSVT` | Stores the track. | Plays the track; track `0` stops music. |
//! | `MUSVM` | Stores the track. | None. |
//! | `CMUSC` | Stores the resolved operand for every command. | The command byte selects the sound driver operation. |
//! | `FMUSC` | Stores the track. | None. |
//! | `BMUSC` | Stores the battle track instead. | None. |
//! | `SOUND` | None. | Plays a sound effect on sound-effect channel `#1`; sound `0` stops the channel and sets its volume back to `0x7f`. |
//!
//! While the music lock (`MULCK`) is set, `MUSIC`, `MUSVT`, `MUSVM` and
//! `CMUSC` do nothing, and `FMUSC` and `BMUSC` store track `0`. The field
//! music quirks suppress playback after the store. Field loads reset both
//! stored tracks; battles keep them.

use crate::command::SoundCommand;

use crate::current_context::CurrentContext;
use crate::handler_macros::{handlers, warn_state};
use crate::opcode::*;
use crate::quirks;
use lifestream_types::{FrameDuration, SoundChannel};

impl<'vm, 'step> CurrentContext<'vm, 'step> {
    /// Resolves a field music request at AKAO-table index `index` and stores
    /// the result as the post-battle track.
    ///
    /// Returns the resolved value when the request continues to playback.
    /// Returns `None` while the music lock is set, for an index outside the
    /// table, and when a field music quirk suppresses playback.
    fn select_field_music(&mut self, index: u8) -> Option<u16> {
        if self.music_locked() {
            return None;
        }
        let Some(track_id) = self.akao_music_track_id(index) else {
            warn_state!(self, "music track AKAO index out of range"; index);
            return None;
        };
        self.send_sound(SoundCommand::SetPostBattleMusic { track: track_id });
        if quirks::music::skips_resolved_music_track(self.field_name(), track_id)
            || quirks::music::suppresses_music_dispatch(self.field_name())
        {
            return None;
        }
        Some(track_id)
    }

    /// Plays the music track at field AKAO-table index `index`, or stops music
    /// for track id `0`, after [`CurrentContext::select_field_music`] accepts
    /// it.
    fn play_field_music(&mut self, index: u8) {
        match self.select_field_music(index) {
            Some(0) => self.send_sound(SoundCommand::StopMusic),
            Some(track_id) => self.send_sound(SoundCommand::PlayMusic { track: track_id }),
            None => {}
        }
    }
}

handlers!(
    self;
    /// Play a one-shot sound effect on sound-effect channel `#1`.
    Sound {banks: BankPair, sound_id: u16, pan: u8}  {
        let sound_id = self.memory().read_u16(banks.high(), *sound_id);
        let pan = self.memory().read_u8(banks.low(), *pan);
        self.emit_sound_effect_action(SoundChannel::Channel1, sound_id, u16::from(pan));
    },

    /// Start or stop background music.
    Music {track: u8}  {
        self.play_field_music(*track);
    },

    /// Set the music track that plays when a battle returns to the field.
    FMusc {track: u8}  {
        if self.music_locked() {
            self.send_sound(SoundCommand::MutePostBattleMusic);
            return;
        }
        match self.akao_music_track_id(*track) {
            Some(track_id) => {
                self.send_sound(SoundCommand::SetPostBattleMusic { track: track_id });
            }
            None => {
                warn_state!(self, "post-battle music AKAO index out of range"; track);
            }
        }
    },

    /// Start or stop background music with the same rules as [`FieldOpcode::Music`].
    MusVt {track: u8}  {
        self.play_field_music(*track);
    },

    /// Set the battle music track.
    BMusc {track: u8}  {
        if self.music_locked() {
            self.send_sound(SoundCommand::SetBattleMusic { track: 0 });
            return;
        }
        match self.akao_music_track_id(*track) {
            Some(track_id) => {
                self.send_sound(SoundCommand::SetBattleMusic { track: track_id });
            }
            // An entry without music, such as the malformed slot 0 of field sininb1,
            // stores no battle song, so the battle keeps the field music.
            None => {
                self.send_sound(SoundCommand::SetBattleMusic { track: 0 });
            }
        }
    },

    /// Store the post-battle music track without playback.
    /// Unused in FF7. The sound driver ignores its playback request.
    MusVm {track: u8}  {
        warn_state!(self, "unused opcode executed");
        self.select_field_music(*track);
    },

    /// Configurable music command. The command byte selects the sound
    /// driver operation. The resolved AKAO-table value is the track, the
    /// volume or the duration of that operation. Every command stores it as
    /// the post-battle track and follows the music lock and the field music
    /// quirks of [`FieldOpcode::Music`].
    CMusc {track: u8, banks: BankPair, command: CMuscCommand, param1: u16, param2: u16}  {
        let param1 = self.memory().read_u16(banks.high(), *param1);
        let param2 = self.memory().read_u16(banks.low(), *param2);
        let Some(value) = self.select_field_music(*track) else {
            return;
        };

        match command {
            CMuscCommand::PlayMusic if value == 0 => {
                self.send_sound(SoundCommand::StopMusic);
            }
            CMuscCommand::PlayMusic => {
                self.send_sound(SoundCommand::PlayMusic { track: value });
            }
            CMuscCommand::CrossfadeMusic if value == 0 => {
                self.send_sound(SoundCommand::StopMusic);
            }
            CMuscCommand::CrossfadeMusic => {
                // The speed parameter is in 1/60th-second ticks. The
                // original game halves the speed for the fade-out phase
                // (old track fades to ~12% at half speed, then the new
                // track fades from ~12% to full at the original speed).
                // Convert from 60fps ticks to 30fps frame counts by
                // dividing by 2, with an additional halving for fade-out.
                self.send_sound(SoundCommand::CrossfadeMusic {
                    track: value,
                    fade_out: FrameDuration(param1 / 4),
                    fade_in: FrameDuration(param1 / 2),
                });
            }
            CMuscCommand::SetMusicVolume => {
                // This command is typically issued via AKAO/AKAO2 instead
                // of CMusc.
                self.send_sound(SoundCommand::SetMusicVolume { value });
            }
            CMuscCommand::TransitionMusicVolume => {
                // The resolved value is the duration and param1 the target
                // volume. The duration is in 1/60th-second ticks; divide by 2
                // for 30fps frames.
                self.send_sound(SoundCommand::TransitionMusicVolume {
                    duration: FrameDuration(value / 2),
                    target: param1,
                });
            }
            CMuscCommand::TransitionMusicVolumeFromTo => {
                // The resolved value is the duration, param1 the start volume
                // and param2 the target. The duration is in 1/60th-second
                // ticks; divide by 2 for 30fps frames.
                self.send_sound(SoundCommand::TransitionMusicVolumeFrom {
                    duration: FrameDuration(value / 2),
                    start: param1,
                    target: param2,
                });
            }
            CMuscCommand::StopMusic => {
                self.send_sound(SoundCommand::StopMusic);
            }
            CMuscCommand::StopAllSounds => {
                // The original game stops all audio channels. Sound
                // effects are not fully implemented so this falls back
                // to stopping music only.
                self.send_sound(SoundCommand::StopMusic);
            }
        }
    },

    /// Lock or unlock music selection changes.
    ///
    /// While locked, `MUSIC`, `MUSVT`, `MUSVM` and `CMUSC` do nothing, and
    /// `FMUSC` and `BMUSC` store track `0`.
    MuLck {setting: BinarySwitch}  {
        self.set_music_locked(setting.enabled());
    },

    /// Write whether music is currently playing to memory.
    ChMst {bank: Bank, address: u8}  {
        let value = if self.host().music_playing() { 1 } else { 0 };
        self.write_u8(bank.id(), *address, value);
    },
);
