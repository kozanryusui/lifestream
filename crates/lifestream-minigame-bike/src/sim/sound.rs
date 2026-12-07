//! Collects the sound requests of a simulation frame.
//!
//! The module uses the four sound effect channels. Channels 1 and 2 have a
//! cooldown: while it runs, new sounds on that channel are dropped. Channels
//! 3 and 4 carry the looping engine sounds whose volume and pan follow the
//! camera.

use lifestream_types::SoundChannel;

/// Names a sound request of the simulation.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SoundCue {
    /// Plays a sound effect on a channel.
    Play {
        /// One-based sound effect id.
        id: u16,
        channel: SoundChannel,
    },
    /// Stops the sound of a channel.
    Stop(SoundChannel),
    /// Sets the volume of a channel, `0..=0x7f`.
    Volume {
        channel: SoundChannel,
        /// Volume.
        value: u8,
    },
    /// Sets the pan of a channel, `0..=0x7f` with center `0x40`.
    Pan {
        channel: SoundChannel,
        /// Pan.
        value: u8,
    },
    /// Sets the tempo byte of a channel.
    Tempo {
        channel: SoundChannel,
        /// Signed tempo offset.
        value: u8,
    },
    /// Fades all sound effects out over a number of frames.
    FadeOut {
        /// Fade length in frames.
        frames: u16,
    },
    /// Sets the music volume, `0..=0x7f`.
    MusicVolume(u8),
}

/// Holds the channel cooldowns and the requests of the current frame.
#[derive(Default)]
pub(crate) struct Sounds {
    /// Requests in order; presentation drains them.
    pub cues: Vec<SoundCue>,
    /// Frames left before channel 1 accepts a sound.
    cooldown_1: i32,
    /// Frames left before channel 2 accepts a sound.
    cooldown_2: i32,
}

impl Sounds {
    /// Requests a sound on a channel.
    ///
    /// On channels 1 and 2 a running cooldown drops the request. A negative
    /// `cooldown` plays the sound even during a cooldown. The magnitude of
    /// `cooldown` becomes the new cooldown in frames.
    pub(crate) fn play(&mut self, id: u16, channel: SoundChannel, cooldown: i32) {
        let slot = match channel {
            SoundChannel::Channel1 => Some(&mut self.cooldown_1),
            SoundChannel::Channel2 => Some(&mut self.cooldown_2),
            _ => None,
        };
        if let Some(slot) = slot {
            if *slot > 0 && cooldown >= 0 {
                return;
            }
            *slot = cooldown.abs();
        }
        self.cues.push(SoundCue::Play { id, channel });
    }

    /// Stops the sound of a channel.
    pub(crate) fn stop(&mut self, channel: SoundChannel) {
        self.cues.push(SoundCue::Stop(channel));
    }

    /// Sets the volume of a channel, clamped to `0..=0x7f`.
    pub(crate) fn volume(&mut self, channel: SoundChannel, value: i32) {
        self.cues.push(SoundCue::Volume {
            channel,
            value: value.clamp(0, 0x7f) as u8,
        });
    }

    /// Sets the pan of a channel, clamped to `0..=0x7f`.
    pub(crate) fn pan(&mut self, channel: SoundChannel, value: i32) {
        self.cues.push(SoundCue::Pan {
            channel,
            value: value.clamp(0, 0x7f) as u8,
        });
    }

    /// Sets the tempo byte of a channel.
    pub(crate) fn tempo(&mut self, channel: SoundChannel, value: u8) {
        self.cues.push(SoundCue::Tempo { channel, value });
    }

    /// Counts the channel cooldowns down by a frame.
    pub(crate) fn tick(&mut self) {
        self.cooldown_1 = (self.cooldown_1 - 1).max(0);
        self.cooldown_2 = (self.cooldown_2 - 1).max(0);
    }
}
