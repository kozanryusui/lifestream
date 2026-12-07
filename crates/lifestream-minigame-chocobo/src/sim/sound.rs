//! Holds the sound requests of the race.
//!
//! The race module sends raw sound commands. [`SoundCue::from_command`]
//! types the commands that the race and its course tables use; the view
//! turns them into audio messages. Durations stay in the 1/60 second ticks of
//! the commands.

/// Names a sound request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SoundCue {
    /// Plays a music track (commands `0x10` and `0x14`); `0` stops the music.
    Music(u16),
    /// Plays sound effects on channels 1 and up (commands `0x20..=0x27`):
    /// effect `n` plays on channel `n + 1`; effect `0` stops the channel.
    Effects {
        /// Pan `0..=0x7f` with center `0x40`.
        pan: u16,
        /// Effect ids in channel order.
        ids: Vec<u16>,
    },
    /// Plays a sound effect on a channel (commands `0x28..=0x2b`).
    Channel {
        /// Channel `1..=4`.
        channel: u8,
        /// Pan `0..=0x7f` with center `0x40`.
        pan: u16,
        /// Effect id; `0` stops the channel.
        id: u16,
    },
    /// Sets the volume of a channel (commands `0xa0..=0xa3`), `0..=0x7f`.
    ChannelVolume {
        /// Channel `1..=4`.
        channel: u8,
        volume: u16,
    },
    /// Moves the volume of a channel (commands `0xa4..=0xa7`).
    ChannelVolumeTransition {
        /// Channel `1..=4`.
        channel: u8,
        /// Duration in 1/60 second ticks.
        ticks: u16,
        /// Target volume `0..=0x7f`.
        volume: u16,
    },
    /// Moves the volume of all effect channels (command `0xb9`).
    EffectsVolumeTransition {
        /// Duration in 1/60 second ticks.
        ticks: u16,
        /// Target volume `0..=0x7f`.
        volume: u16,
    },
    /// Sets the music volume (command `0xc0`), `0..=0x7f`.
    MusicVolume(u16),
    /// Moves the music volume (command `0xc1`).
    MusicVolumeTransition {
        /// Duration in 1/60 second ticks.
        ticks: u16,
        /// Target volume `0..=0x7f`.
        volume: u16,
    },
    /// Moves the music volume from a start volume (command `0xc2`).
    MusicVolumeFrom {
        /// Duration in 1/60 second ticks.
        ticks: u16,
        /// Start volume `0..=0x7f`.
        start: u16,
        /// Target volume `0..=0x7f`.
        volume: u16,
    },
}

impl SoundCue {
    /// Types a raw sound command; commands without an effect give `None`.
    ///
    /// Command `0xe4`, which the course sound tables use, has no handler in
    /// the sound dispatcher and gives `None`.
    pub(crate) fn from_command(command: u16, arguments: &[u16; 6]) -> Option<Self> {
        let [first, second, third, fourth, fifth, _] = *arguments;
        let effects = |count: usize| Self::Effects {
            pan: first & 0xff,
            ids: [second, third, fourth, fifth]
                .into_iter()
                .take(count)
                .collect(),
        };
        let channel = |base: u16| (command - base + 1) as u8;
        Some(match command {
            0x10 | 0x14 => Self::Music(first),
            0x20 | 0x24 => effects(1),
            0x21 | 0x25 => effects(2),
            0x22 | 0x26 => effects(3),
            0x23 | 0x27 => effects(4),
            0x28..=0x2b => Self::Channel {
                channel: channel(0x28),
                pan: first & 0xff,
                id: second,
            },
            0xa0..=0xa3 => Self::ChannelVolume {
                channel: channel(0xa0),
                volume: first,
            },
            0xa4..=0xa7 => Self::ChannelVolumeTransition {
                channel: channel(0xa4),
                ticks: first,
                volume: second,
            },
            0xb9 => Self::EffectsVolumeTransition {
                ticks: first,
                volume: second,
            },
            0xc0 => Self::MusicVolume(first),
            0xc1 => Self::MusicVolumeTransition {
                ticks: first,
                volume: second,
            },
            0xc2 => Self::MusicVolumeFrom {
                ticks: first,
                start: second,
                volume: third,
            },
            _ => return None,
        })
    }
}
