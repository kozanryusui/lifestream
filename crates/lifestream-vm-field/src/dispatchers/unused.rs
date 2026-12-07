//! Dispatch handlers for invalid, unused, and reserved opcode slots.
//!
//! These handlers keep placeholder behavior centralized so other runtime
//! domains (control flow, world, inventory, etc.) only carry opcode semantics.

use crate::handler_macros::{handlers, warn_state};

handlers!(
    self;
    /// UNUSED0C: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    Unused0C {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// UNUSED0D: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    Unused0D {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// UNUSED1C: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    Unused1C {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// UNUSED1D: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    Unused1D {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// UNUSED1E: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    Unused1E {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// UNUSED1F: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    Unused1F {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// UNUSED44: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    Unused44 {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// UNUSED46: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    Unused46 {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// UNUSED4C: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    Unused4C {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// UNUSED4E: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    Unused4E {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// UNUSED5D: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    Unused5D {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// NOP: Explicit no-op opcode.
    /// Unused in FF7.
    Nop {}  {
        warn_state!(self, "unused opcode executed");
    },

    /// UNUSEDBE: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    UnusedBE {}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// UNUSEDF7: Reserved opcode slot.
    /// Unused in FF7. Details are currently unknown.
    UnusedF7 {}  {
        warn_state!(self, "unimplemented opcode");
    },
);
