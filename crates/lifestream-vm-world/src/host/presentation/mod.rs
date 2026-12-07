//! Groups typed presentation requests by their native owner.
//!
//! Request acceptance is synchronous. Windows and other timed operations publish
//! completion separately; recording a request alone does not complete it.

pub mod camera;
pub mod effect;
pub mod environment;
pub mod window;

use anyhow::{bail, Result};
use camera::CameraCommand;
use effect::{EmitterSlot, ScriptEffect};
use environment::EnvironmentCommand;
use std::num::NonZeroU8;
use window::WindowCommand;

/// Selects a theme music entry or requests silence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MusicSelection {
    /// State 0 stops playback and permits automatic world music.
    #[default]
    Stop,
    /// State 1 selects the theme's primary track with a crossfade.
    Primary,
    /// States 2 through 8 select a zero-based theme table entry.
    Other {
        /// Table index in 1..=7, validated when the script argument is lowered.
        index: usize,
    },
}

impl MusicSelection {
    /// Decodes a world music state at the script boundary.
    pub fn from_raw(raw: i32) -> Result<Self> {
        Ok(match raw {
            0 => Self::Stop,
            1 => Self::Primary,
            2..=8 => Self::Other {
                index: usize::try_from(raw - 1)?,
            },
            _ => bail!("world music state outside 0..=8"),
        })
    }
}

/// Describes a presentation request with converted native argument widths.
#[derive(Debug, Clone)]
pub enum PresentationCommand {
    /// Changes camera intent before later script queries.
    Camera(
        /// Camera operation owned by the world host.
        CameraCommand,
    ),
    /// Changes environmental presentation state.
    Environment(
        /// Environment operation owned by the world host.
        EnvironmentCommand,
    ),
    /// Changes window 0 state, including its pending-operation latch.
    Window(
        /// Window operation owned by the world host.
        WindowCommand,
    ),
    /// Plays a system sound, including special effects for IDs 0x0b and 0x1b1.
    Sound(
        /// Native sound ID supplied by the script.
        i32,
    ),
    /// Selects music state and enables music only for state zero.
    Music(
        /// Selected theme track or silence.
        MusicSelection,
    ),
    /// Sets MIDI volume clamped to its native range.
    Volume(
        /// Volume in 0 through 127.
        u8,
    ),
    /// Starts a screen fade whose second native argument is unused.
    Fade {
        /// Signed native fade step rate.
        rate: i32,
        /// Whether the target is maximum intensity rather than zero.
        toward_maximum: bool,
    },
    /// Spawns an effect relative to the selected entity.
    Effect(
        /// Effect selected by the script byte.
        ScriptEffect,
    ),
    /// Configures an emitter associated with the selected model.
    RepeatingEffect {
        /// Emitter selected by the script.
        slot: EmitterSlot,
        /// Effect selected by the script byte.
        effect: ScriptEffect,
        /// Positive interval in 30 Hz ticks; none disables the emitter.
        period: Option<NonZeroU8>,
    },
    /// Clears a repeating emitter's interval.
    StopEffect(
        /// Emitter selected by the script.
        EmitterSlot,
    ),
}
