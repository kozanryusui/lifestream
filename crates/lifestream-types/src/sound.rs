//! Sound channels and sound-effect playback parameters.

/// Stores a normalized stereo pan value for sound-effect playback.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundPan {
    /// Normalized stereo pan, where `-1.0` is left, `0.0` is center, and `1.0` is right.
    value: f32,
}

impl SoundPan {
    /// Creates a centered [`SoundPan`].
    pub fn center() -> Self {
        Self { value: 0.0 }
    }

    /// Creates a [`SoundPan`] from a sound-driver pan value.
    ///
    /// The source value uses the `0..=127` range where `0x40`
    /// is center. Values above `0x7f` are clamped before conversion.
    pub fn from_raw(value: u16) -> Self {
        let clamped = value.min(0x7f);
        let centered = i32::from(clamped) - 0x40;
        let normalized = if centered < 0 {
            centered as f32 / 64.0
        } else {
            centered as f32 / 63.0
        };
        Self::from_normalized(normalized)
    }

    /// Creates a [`SoundPan`] from a normalized stereo pan value.
    pub fn from_normalized(value: f32) -> Self {
        let value = if value.is_finite() {
            value.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        Self { value }
    }

    /// Returns the normalized stereo pan value.
    pub fn as_f32(&self) -> f32 {
        self.value
    }
}

/// Stores a sound-effect playback speed ratio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundTempo {
    /// Playback speed ratio, where `1.0` is native sample rate.
    speed: f32,
}

impl SoundTempo {
    /// Creates a native-rate [`SoundTempo`].
    pub fn native() -> Self {
        Self { speed: 1.0 }
    }

    /// Creates a [`SoundTempo`] from a sound-driver tempo byte.
    ///
    /// The source value is interpreted as a signed 8-bit offset. `0`
    /// produces speed `1.0`, `0x7f` produces speed `2.0`, and `0x80`
    /// produces speed `0.5`.
    pub fn from_raw(value: u16) -> Self {
        let raw = value.to_le_bytes()[0];
        let tempo = i8::from_ne_bytes([raw]);
        let speed = if tempo < 0 {
            1.0 + f32::from(tempo) / 256.0
        } else {
            1.0 + f32::from(tempo) / 127.0
        };
        Self::from_speed(speed)
    }

    /// Creates a [`SoundTempo`] from a playback speed ratio.
    pub fn from_speed(speed: f32) -> Self {
        let speed = if speed.is_finite() {
            speed.clamp(0.5, 2.0)
        } else {
            1.0
        };
        Self { speed }
    }

    /// Returns the playback speed ratio.
    pub fn as_speed(&self) -> f32 {
        self.speed
    }
}

/// Identifies an engine-visible sound channel addressed by sound requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundChannel {
    /// System sound channel.
    System,
    /// Sound-effect channel `#1`.
    Channel1,
    /// Sound-effect channel `#2`.
    Channel2,
    /// Sound-effect channel `#3`.
    Channel3,
    /// Sound-effect channel `#4`.
    Channel4,
    /// Menu sound-effect channel.
    Menu,
    /// Channel of engine extensions, such as randomizer traps; no game data
    /// addresses it, so menu and script sounds do not cut its sounds off.
    Extension,
}

impl SoundChannel {
    /// Returns sound-effect channels `#1` through `#4` in driver order.
    pub fn sound_effect_channels() -> [Self; 4] {
        [
            Self::Channel1,
            Self::Channel2,
            Self::Channel3,
            Self::Channel4,
        ]
    }

    /// Returns sound-effect channel `#index` for `index` in `1..=4`.
    pub fn sound_effect(index: u8) -> Option<Self> {
        Self::sound_effect_channels()
            .into_iter()
            .nth(usize::from(index).checked_sub(1)?)
    }
}

/// Returns the linear volume ratio `raw / 127` of a `0..=0x7f` volume; larger values clamp to `0x7f`.
pub fn volume_ratio(raw: u16) -> f32 {
    f32::from(raw.min(0x7f)) / 127.0
}
