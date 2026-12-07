//! Names native commands that change windows, audio, fades, or effects.
//!
//! Decoding assigns these commands before execution converts their operands
//! into [`crate::host::presentation::PresentationCommand`] values.

/// Identifies a window, audio, fade, or effect command in world bytecode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentationOpcode {
    /// Opcode 0x31d requests a sound effect.
    Sound,
    /// Opcode 0x324 sets dialog bounds.
    WindowRect,
    /// Opcode 0x325 requests a message.
    Message,
    /// Opcode 0x326 requests a choice.
    Choice,
    /// Opcode 0x32c sets dialog presentation options.
    WindowOptions,
    /// Opcode 0x33b starts fading toward maximum fade intensity.
    FadeOut,
    /// Opcode 0x33e sets world music state.
    MusicState,
    /// Opcode 0x348 starts fading toward zero fade intensity.
    FadeIn,
    /// Opcode 0x34a requests a transient world effect.
    Effect,
    /// Opcode 0x34d configures a repeating effect.
    RepeatEffect,
    /// Opcode 0x34e disables a repeating effect.
    StopEffect,
    /// Opcode 0x351 sets music volume.
    MusicVolume,
}

impl PresentationOpcode {}
