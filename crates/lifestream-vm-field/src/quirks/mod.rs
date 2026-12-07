//! Compatibility quirks detected by the field VM live here.
//!
//! The VM keeps hardcoded script-memory observations in this module instead
//! of embedding raw addresses in opcode handlers. The host remains
//! responsible for simulating and rendering any resulting behavior.

pub mod rain_lines;

pub(crate) mod music;
pub(crate) mod player_control;
