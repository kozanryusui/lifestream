//! Reports child presentation failures to their owning effect.
//!
//! Model and capture controllers latch a diagnostic on their parent. Effect
//! execution consumes it during the fixed update and cancels the owner's tails,
//! including tails emitted by a program that has already returned.

use bevy::prelude::*;

/// Reports a fatal child failure until its presentation owner handles it.
///
/// Model and capture controllers insert this on their parent. Effect fault
/// handling consumes it before fixed execution and cancels remaining children.
#[derive(Component)]
pub(crate) struct PresentationFault {
    /// Controller-produced diagnostic retained until owner cancellation.
    pub description: String,
}
