//! Names the pad bits that the snowboard run reads.
//!
//! The run keeps the PSX pad layout: the held bits and the bits pressed in
//! the current frame use the same constants.

/// L1: sharp carves.
pub(crate) const L1: u32 = 0x0004;
/// R1: sharp carves.
pub(crate) const R1: u32 = 0x0008;
/// Circle: menu confirm.
pub(crate) const CIRCLE: u32 = 0x0020;
/// Cross: jump and menu confirm.
pub(crate) const CROSS: u32 = 0x0040;
/// Square: brake.
pub(crate) const SQUARE: u32 = 0x0080;
/// Start: pause and intro skip.
pub(crate) const START: u32 = 0x0800;
/// Up: crouch and menu cursor.
pub(crate) const UP: u32 = 0x1000;
/// Right: turn and carve.
pub(crate) const RIGHT: u32 = 0x2000;
/// Down: brake and menu cursor.
pub(crate) const DOWN: u32 = 0x4000;
/// Left: turn and carve.
pub(crate) const LEFT: u32 = 0x8000;
/// Menu confirm buttons: circle, cross and start.
pub(crate) const CONFIRM: u32 = CIRCLE | CROSS | START;
