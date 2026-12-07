//! Names the pad bits of the submarine run.
//!
//! The scene maps engine buttons to these bits.

/// L2: dive.
pub(crate) const L2: u32 = 0x0001;
/// R2: next camera preset.
pub(crate) const R2: u32 = 0x0002;
/// L1: rise.
pub(crate) const L1: u32 = 0x0004;
/// R1: rear view.
pub(crate) const R1: u32 = 0x0008;
/// Triangle: faster.
pub(crate) const TRIANGLE: u32 = 0x0010;
/// Circle: menu confirm.
pub(crate) const CIRCLE: u32 = 0x0020;
/// Cross: slower.
pub(crate) const CROSS: u32 = 0x0040;
/// Square: fire.
pub(crate) const SQUARE: u32 = 0x0080;
/// Select: pause menu.
pub(crate) const SELECT: u32 = 0x0100;
/// Start: pause.
pub(crate) const START: u32 = 0x0800;
/// Up: nose down.
pub(crate) const UP: u32 = 0x1000;
/// Right: turn right.
pub(crate) const RIGHT: u32 = 0x2000;
/// Down: nose up.
pub(crate) const DOWN: u32 = 0x4000;
/// Left: turn left.
pub(crate) const LEFT: u32 = 0x8000;
