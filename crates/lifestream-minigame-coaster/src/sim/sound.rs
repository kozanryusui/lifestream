//! Holds the sound requests of the ride.
//!
//! Durations stay in the 1/60 second ticks of the sound commands; volumes
//! use `0..=0x7f`.

/// Names a sound request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SoundCue {
    /// Plays a music track.
    Music(u16),
    /// Stops the music.
    StopMusic,
    /// Plays a sound effect on a channel (commands `0x28..=0x2b`).
    Channel {
        /// Channel `1..=4`.
        channel: u8,
        /// Effect id; `0` stops the channel.
        id: u16,
    },
    /// Sets the volume of a channel (commands `0xa0..=0xa3`).
    ChannelVolume {
        /// Channel `1..=4`.
        channel: u8,
        volume: u16,
    },
    /// Sets the tempo offset of a channel (commands `0xb0..=0xb3`).
    ChannelTempo {
        /// Channel `1..=4`.
        channel: u8,
        /// Signed tempo offset.
        tempo: i8,
    },
    /// Sets the volume of all effect channels (command `0xb8`).
    EffectsVolume(u16),
    /// Moves the volume of all effect channels (command `0xb9`).
    EffectsVolumeTransition {
        /// Duration in ticks.
        ticks: u16,
        /// Target volume.
        volume: u16,
    },
    /// Moves the music volume (command `0xc1`).
    MusicVolumeTransition {
        /// Duration in ticks.
        ticks: u16,
        /// Target volume.
        volume: u16,
    },
}
