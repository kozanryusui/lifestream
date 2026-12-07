//! Declares the native positions of Meteorain's charge ring, written by the `effect_tables` utility.
//!
//! The ring has 48 vertices: inner points at native radius 500 on the ground
//! and outer points at radius 790, native height 261 above it.

use lifestream_battle::authoring::table::points;

/// Lists the native inner and outer positions of the charge ring.
pub(super) static CHARGE_RING_POSITIONS: [[i16; 3]; 48] = points![
    0 0 -500, 0 -261 -790, 204 -261 -763, 129 0 -482, 395 -261 -684, 250 0 -433, 558 -261 -558,
    353 0 -353, 684 -261 -395, 433 0 -250, 763 -261 -204, 482 0 -129, 790 -261 0, 500 0 0,
    763 -261 204, 482 0 129, 684 -261 395, 433 0 250, 558 -261 558, 353 0 353, 395 -261 684,
    250 0 433, 204 -261 763, 129 0 482, 0 -261 790, 0 0 500, -204 -261 763, -129 0 482,
    -395 -261 684, -250 0 433, -558 -261 558, -353 0 353, -684 -261 395, -433 0 249, -763 -261 204,
    -482 0 129, -790 -261 0, -500 0 0, -763 -261 -204, -482 0 -129, -684 -261 -395, -433 0 -249,
    -558 -261 -558, -353 0 -353, -395 -261 -684, -250 0 -433, -204 -261 -763, -129 0 -482,
];
