//! Converts window, audio, fade, and effect operands into typed requests.
//!
//! The window owner controls pending state and completion. Native unused fade
//! operands are consumed by execution but do not become host configuration.

use crate::{
    host::presentation::{
        effect::{emitter_period, EmitterSlot, ScriptEffect},
        window::{WindowCommand, WindowStyle},
        MusicSelection, PresentationCommand,
    },
    opcode::native::presentation::PresentationOpcode,
};
use anyhow::Result;

/// Lowers presentation commands after their native stack arguments are resolved.
pub(in crate::execute) fn lower(
    opcode: &PresentationOpcode,
    [a, b, c, d]: [i32; 4],
) -> Result<PresentationCommand> {
    Ok(match opcode {
        PresentationOpcode::WindowRect => PresentationCommand::Window(WindowCommand::Bounds {
            x: a as i16,
            y: b as i16,
            width: c as i16,
            height: d as i16,
        }),
        PresentationOpcode::Message => PresentationCommand::Window(WindowCommand::Message(a)),
        PresentationOpcode::Choice => PresentationCommand::Window(WindowCommand::Choice {
            message: a,
            first: b as i16,
            last: c as i16,
        }),
        PresentationOpcode::WindowOptions => PresentationCommand::Window(WindowCommand::Options {
            style: WindowStyle::from_raw(a)?,
            interactable: b & 1 == 0,
            immediate: b & 2 != 0,
        }),
        PresentationOpcode::Sound => PresentationCommand::Sound(a),
        PresentationOpcode::MusicState => PresentationCommand::Music(MusicSelection::from_raw(a)?),
        PresentationOpcode::MusicVolume => PresentationCommand::Volume(a.clamp(0, 127) as u8),
        PresentationOpcode::FadeOut | PresentationOpcode::FadeIn => PresentationCommand::Fade {
            rate: a,
            toward_maximum: *opcode == PresentationOpcode::FadeOut,
        },
        PresentationOpcode::Effect => PresentationCommand::Effect(ScriptEffect::from_raw(a)?),
        PresentationOpcode::RepeatEffect => PresentationCommand::RepeatingEffect {
            slot: EmitterSlot::from_raw(a)?,
            effect: ScriptEffect::from_raw(b)?,
            period: emitter_period(c)?,
        },
        PresentationOpcode::StopEffect => {
            PresentationCommand::StopEffect(EmitterSlot::from_raw(a)?)
        }
    })
}
