//! Queues the music and sound requests of the battle.
//!
//! The battle plays music by argument through a fixed track table and sound
//! effects on channels `1..=4`. Panned sounds take the pan from the map X
//! of the source: `(x & 0x1ff) >> 2`. The view sends the requests of a tick
//! after the tick.

use super::CondorSim;

/// Centered pan.
const CENTER_PAN: u8 = 0x40;

/// Names the sound requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SoundRequest {
    /// Plays a music track.
    Music(u16),
    /// Stops the music.
    StopMusic,
    /// Plays a sound on a channel `1..=4` with a pan `0..=0x7f`; sound `0`
    /// stops the channel.
    Sound {
        /// Sound id.
        id: u16,
        channel: u8,
        pan: u8,
    },
}

/// Returns the music track of a music argument.
///
/// | Argument | Track |
/// | --- | --- |
/// | `10` | `0x3b` |
/// | `0xb` | `10` |
/// | `0xc` | `7` |
/// | `0x14` | `0x36` |
/// | Others | `0x50` |
fn music_track(argument: u16) -> u16 {
    match argument {
        10 => 0x3b,
        0xb => 10,
        0xc => 7,
        0x14 => 0x36,
        _ => 0x50,
    }
}

impl CondorSim {
    /// Plays the music of a music argument.
    pub(crate) fn play_music(&mut self, argument: u16) {
        self.sounds.push(SoundRequest::Music(music_track(argument)));
    }

    /// Stops the music.
    pub(crate) fn stop_music(&mut self) {
        self.sounds.push(SoundRequest::StopMusic);
    }

    /// Plays a sound on a channel with the centered pan; sound `0` stops the
    /// channel.
    pub(crate) fn play_sound(&mut self, id: u16, channel: u8) {
        self.sounds.push(SoundRequest::Sound {
            id,
            channel,
            pan: CENTER_PAN,
        });
    }

    /// Plays a sound panned by a map X.
    pub(crate) fn play_sound_at(&mut self, id: u16, channel: u8, x: i16) {
        self.sounds.push(SoundRequest::Sound {
            id,
            channel,
            pan: ((x & 0x1ff) >> 2) as u8,
        });
    }

    /// Stops a channel and plays a sound on it panned by a map X.
    pub(crate) fn restart_sound_at(&mut self, id: u16, channel: u8, x: i16) {
        self.play_sound(0, channel);
        self.play_sound_at(id, channel, x);
    }
}
