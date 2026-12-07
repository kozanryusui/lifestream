//! Holds the sound requests of the snowboard run.
//!
//! Durations stay in the 1/60 second ticks of the sound commands; volumes
//! and pans use `0..=0x7f`. Channel 1 carries the board loop sound.

/// Names a sound request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Sound {
    /// Plays a sound effect on a channel with a center pan (commands
    /// `0x28..=0x2b`).
    Play {
        /// Channel `1..=4`.
        channel: u8,
        /// Effect id.
        id: u16,
    },
    /// Sets the volume of a channel (commands `0xa0..=0xa3`).
    Volume {
        /// Channel `1..=4`.
        channel: u8,
        volume: u16,
    },
    /// Moves the volume of a channel (commands `0xa4..=0xa7`).
    VolumeTransition {
        /// Channel `1..=4`.
        channel: u8,
        /// Duration in ticks.
        ticks: u16,
        /// Target volume.
        volume: u16,
    },
    /// Silences channels `1..=4` (command `0x23` with no sounds).
    StopChannels,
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
    /// Sets the pan of all effect channels (command `0xba`).
    EffectsPan(u16),
    /// Sets the volume of all effect channels (command `0xb8`).
    EffectsVolume(u16),
    /// Sets the tempo offset of all effect channels (command `0xbc`).
    EffectsTempo(i8),
    /// Plays a music track (command `0x10`).
    Music(u16),
    /// Stops the music.
    StopMusic,
    /// Sets the music volume (command `0xc0`).
    MusicVolume(u16),
    /// Pauses (`true`) or resumes all sounds (commands `0x99`, `0x98`).
    PauseAll(bool),
}

impl Sound {
    /// Returns the board loop sound `id` on channel 1.
    pub(crate) fn board(id: i16) -> Self {
        Self::Play {
            channel: 1,
            id: id as u16,
        }
    }

    /// Returns the fade-out of the board loop sound: channel 1 volume to `0`
    /// over a tick.
    pub(crate) fn stop_board() -> Self {
        Self::VolumeTransition {
            channel: 1,
            ticks: 1,
            volume: 0,
        }
    }

    /// Returns the board loop volume.
    pub(crate) fn board_volume(volume: i16) -> Self {
        Self::Volume {
            channel: 1,
            volume: volume as u16,
        }
    }

    /// Returns the play and volume requests of an effect on `channel`; a
    /// zero volume plays at full volume `0x7f`.
    pub(crate) fn effect(channel: u8, id: u16, volume: u16) -> [Self; 2] {
        [
            Self::Play { channel, id },
            Self::Volume {
                channel,
                volume: if volume == 0 { 0x7f } else { volume },
            },
        ]
    }
}
