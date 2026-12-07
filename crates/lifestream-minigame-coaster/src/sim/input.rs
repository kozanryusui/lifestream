//! Names the field input bits that the ride reads.

/// Ok: fires the beams.
pub(crate) const OK: u32 = 0x20;
/// Start: toggles the pause.
pub(crate) const START: u32 = 0x800;
/// Up: moves the cursor up.
pub(crate) const UP: u32 = 0x1000;
/// Right: moves the cursor right.
pub(crate) const RIGHT: u32 = 0x2000;
/// Down: moves the cursor down.
pub(crate) const DOWN: u32 = 0x4000;
/// Left: moves the cursor left.
pub(crate) const LEFT: u32 = 0x8000;

/// Holds the buttons held during a tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CoasterInput {
    /// Held button bits.
    pub bits: u32,
}

impl CoasterInput {
    /// Returns true if any of the bits is held.
    pub(crate) fn held(&self, bits: u32) -> bool {
        self.bits & bits != 0
    }
}
