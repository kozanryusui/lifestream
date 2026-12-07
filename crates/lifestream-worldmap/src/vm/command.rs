//! Retains deferred script requests until their world owners accept them.
//!
//! Each owner consumes its queue after the interpreter pass. Commands for an
//! owner retain instruction order through scene entry and fixed updates.

use crate::{audio::AudioCommand, effects::EffectCommand, fade::FadeCommand};

/// Retains requests whose results are not queried during the interpreter pass.
#[derive(Default)]
pub(crate) struct WorldVmCommands {
    /// Music and sound requests consumed by world audio.
    pub audio: Vec<AudioCommand>,
    /// Particle and emitter requests consumed by world effects.
    pub effects: Vec<EffectCommand>,
    /// Fade and flash requests consumed by world fade.
    pub fade: Vec<FadeCommand>,
    /// Marsh pursuit enablement consumed by the Zolom owner.
    pub enable_zolom: bool,
}
