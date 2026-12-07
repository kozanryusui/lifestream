//! Lists the sound requests of a submarine tick.
//!
//! The run issues sound commands; the view turns them into audio messages
//! after the tick. Channels are the sound-effect channels `1..=4`. Volumes
//! and pans use `0..=0x7f`; durations use 1/60 second units.

/// Names a sound request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Sound {
    /// Plays a sound on a channel with a centered pan (commands `0x28..=0x2b`).
    Play {
        /// Channel `1..=4`.
        channel: u8,
        /// Sound id.
        id: u16,
    },
    /// Sets a channel volume (commands `0xa0..=0xa3`).
    Volume {
        /// Channel `1..=4`.
        channel: u8,
        /// Volume `0..=0x7f`.
        volume: u16,
    },
    /// Moves a channel volume over time (commands `0xa4..=0xa7`).
    VolumeTransition {
        /// Channel `1..=4`.
        channel: u8,
        /// Duration in 1/60 seconds.
        ticks: u16,
        /// Target volume `0..=0x7f`.
        volume: u16,
    },
    /// Moves a channel pan over time (commands `0xac..=0xaf`).
    PanTransition {
        /// Channel `1..=4`.
        channel: u8,
        /// Duration in 1/60 seconds.
        ticks: u16,
        /// Target pan `0..=0x7f`, `0x40` centered.
        pan: u16,
    },
    /// Moves the volume of all effect channels over time (command `0xb9`).
    EffectsVolumeTransition {
        /// Duration in 1/60 seconds.
        ticks: u16,
        /// Target volume.
        volume: u16,
    },
    /// Plays a music track (command `0x10`).
    Music(u16),
    /// Sets the music volume (command `0xc0`).
    MusicVolume(u16),
    /// Moves the music volume over time (command `0xc1`).
    MusicVolumeTransition {
        /// Duration in 1/60 seconds.
        ticks: u16,
        /// Target volume.
        volume: u16,
    },
    /// Moves the music volume from a start value over time (command `0xc2`).
    MusicVolumeFrom {
        /// Duration in 1/60 seconds.
        ticks: u16,
        /// Start volume.
        start: u16,
        /// Target volume.
        volume: u16,
    },
    /// Pauses (`true`) or resumes all sounds and the music (commands `0x99`, `0x98`).
    PauseAll(bool),
    /// Plays the menu cursor sound `1`.
    Cursor,
    /// Sets the volume of the warning loop `0x243`; `None` stops it.
    WarningLoop(Option<u8>),
}

/// Warning loop sound.
pub(crate) const WARNING_SOUND: u16 = 0x243;
/// Sonar ping sound on channel 1.
pub(crate) const PING_SOUND: u16 = 0x195;
/// Torpedo launch sound on channel 4.
pub(crate) const LAUNCH_SOUND: u16 = 0x1d2;
/// Mine explosion sound on channel 4.
pub(crate) const MINE_SOUND: u16 = 0x229;
/// Torpedo hit sound on channel 4.
pub(crate) const HIT_SOUND: u16 = 0x22a;
/// Enemy engine sound on channel 2.
pub(crate) const ENGINE_SOUND: u16 = 0x238;
/// Torpedo engine sound on channel 3.
pub(crate) const TORPEDO_SOUND: u16 = 0x230;
