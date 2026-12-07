//! Holds the buttons that a race frame reads.
//!
//! The race latches the buttons of a frame into a bit set with the field
//! input bit layout. Directions, Ok, Cancel, Switch and the R and L buttons
//! report held state; Menu, Assist, Start and L2 report presses. The
//! simulation compares whole bit sets between frames, so it keeps the
//! original layout.

/// L2: pressed this frame.
pub(crate) const L2: u16 = 0x0001;
/// R2: held.
pub(crate) const R2: u16 = 0x0002;
/// L1: held.
pub(crate) const L1: u16 = 0x0004;
/// R1: held.
pub(crate) const R1: u16 = 0x0008;
/// Menu: pressed this frame.
pub(crate) const MENU: u16 = 0x0010;
/// Ok: held.
pub(crate) const OK: u16 = 0x0020;
/// Cancel: held.
pub(crate) const CANCEL: u16 = 0x0040;
/// Switch: held.
pub(crate) const SWITCH: u16 = 0x0080;
/// Assist: pressed this frame.
pub(crate) const ASSIST: u16 = 0x0100;
/// Start: pressed this frame.
pub(crate) const START: u16 = 0x0800;
/// Up: held.
pub(crate) const UP: u16 = 0x1000;
/// Right: held.
pub(crate) const RIGHT: u16 = 0x2000;
/// Down: held.
pub(crate) const DOWN: u16 = 0x4000;
/// Left: held.
pub(crate) const LEFT: u16 = 0x8000;

/// Holds the latched buttons of a race frame in the field input bit layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ChocoboInput {
    /// Button bits; see the constants of this module.
    pub bits: u16,
}

impl ChocoboInput {
    /// Returns true if any of `mask` is set.
    pub(crate) fn any(&self, mask: u16) -> bool {
        self.bits & mask != 0
    }
}
