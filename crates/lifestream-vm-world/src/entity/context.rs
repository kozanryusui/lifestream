//! Holds event execution and interrupt state in native tick units.
//!
//! Contexts own PCs, priorities, and countdowns. The global expression stack is
//! deliberately outside these records and is not restored across interruptions.

use anyhow::{Context, Result};
use std::num::NonZeroU16;

/// Orders event requests within a system or model context.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum EventPriority {
    /// Events 0 through 2 and inactive contexts use the base priority.
    #[default]
    Base,
    /// Event 3 may interrupt a base event.
    Low,
    /// Event 4 may interrupt base and low events.
    Normal,
    /// Events 5 and above and mesh contacts may interrupt equal-priority events.
    Urgent,
}

impl EventPriority {
    /// Selects the request priority from a system or model event number.
    pub(crate) fn for_event(event: u8) -> Self {
        match event {
            0..=2 => Self::Base,
            3 => Self::Low,
            4 => Self::Normal,
            _ => Self::Urgent,
        }
    }
}

/// Retains execution state while a higher-priority event runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReturnFrame {
    /// Active absolute word PC, or none when the script is idle.
    pub pc: Option<NonZeroU16>,
    /// Remaining native movement steps; an initial zero takes 256 decrements.
    pub countdown: u8,
    /// Current event priority, reset to [`EventPriority::Base`] when execution ends.
    pub priority: EventPriority,
}

impl ReturnFrame {
    /// Rewinds an active one-word wait command for its next interpreter turn.
    pub(crate) fn rewind(&mut self) -> Result<()> {
        let pc = self.pc.context("cannot rewind an idle world script")?.get();
        self.pc = Some(
            pc.checked_sub(1)
                .and_then(NonZeroU16::new)
                .context("world wait rewind before word one")?,
        );
        Ok(())
    }
}

/// Owns execution state for a system or model context.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContextState {
    /// Current PC, countdown, and priority owned by the interpreter.
    pub current: ReturnFrame,
    /// Interrupted states in oldest-to-newest order, at most four frames.
    pub interrupts: Vec<ReturnFrame>,
    /// Model byte last targeted by an event request, used by script waits.
    pub last_target: u8,
}
