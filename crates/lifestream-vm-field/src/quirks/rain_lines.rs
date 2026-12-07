//! Script-visible trigger for the field rain-line particle effect.
//!
//! The field runtime checks bank 5 address `0x83` bit `7` once per frame.
//! When the bit is set, the host ramps a global 64-slot line-particle effect
//! toward full intensity. When the bit is clear, the host ramps the same
//! effect down.

use crate::command::QuirkCommand;
use crate::host::FieldHost;
use crate::runtime::FieldRuntime;

use lifestream_state::FF7Memory;

/// Initializes the runtime latch from script memory without emitting a command.
pub(crate) fn initialize(runtime: &mut FieldRuntime, memory: &FF7Memory) {
    runtime.set_rain_lines_enabled(memory.rain_lines_enabled());
}

/// Sends a rain-line command when script memory changed the trigger bit.
pub(crate) fn check_after_memory_write(
    runtime: &mut FieldRuntime,
    memory: &FF7Memory,
    host: &mut dyn FieldHost,
) {
    let enabled = memory.rain_lines_enabled();
    if enabled != runtime.rain_lines_enabled() {
        runtime.set_rain_lines_enabled(enabled);
        host.quirk(QuirkCommand::SetRainLinesEnabled { enabled });
    }
}
