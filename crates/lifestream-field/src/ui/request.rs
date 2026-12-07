//! Publishes field script requests consumed by the menu host and the credits scene.
//!
//! Field dispatch retains VM waits until the menu host reports completion.
//! Menu state and screen execution stay owned by the menu crate.

use bevy::prelude::*;
use lifestream_types::MenuType;

/// Requests a game-menu flow from the field script host.
#[derive(Message, Debug, Clone)]
pub struct FieldMenuRequest {
    /// Typed menu request emitted by the field VM.
    pub menu_type: MenuType,
}

/// Requests the ending movies and credits in place of the field.
///
/// The field script host writes it for the credits `MENU` request; the
/// application replaces the field with the credits scene.
#[derive(Message, Debug, Clone, Copy)]
pub struct FieldCreditsRequest;

/// Requests a one-based field tutorial; the menu host completes its field waiter.
#[derive(Message)]
pub struct FieldTutorialRequest {
    /// Active field's maplist identity, captured by field dispatch.
    pub map: u16,
    /// One-based operand retained until field-specific resource selection.
    pub id: u8,
}
