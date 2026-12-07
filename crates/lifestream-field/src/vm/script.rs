//! Carries field script commands from the VM host to their engine consumers.
//!
//! The host writes a [`FieldScript`] for each command of a domain whose
//! consumer does all the work, so the host adds no per-command message type.
//! Each consumer reads the stream of its domain and handles its variants.
//!
//! | Stream | Consumers |
//! | --- | --- |
//! | [`FieldScript<EntityCommand>`] | entity assignment, talk radius, interaction, visibility and line triggers |
//! | [`FieldScript<AnimationCommand>`] | animation play and stop, character animation map |
//! | [`FieldScript<KawaiCommand>`] | model color, light, eye, shine, transparency and sub-object effects, water splash |
//! | [`FieldScript<BackgroundCommand>`] | background layer depth and parallax scroll |
//! | [`FieldScript<MapCommand>`] | exit triggers and the map display mode |
//! | [`FieldScript<QuirkCommand>`] | rain lines |
//! | [`FieldScript<OperationCommand>`] | movement, jump and ladder cancels |
//! | [`FieldScript<MovementCommand>`] | movement, jump, ladder, turn, collision, speed, slip, pause, display offset, facing lock, blink and walkmesh locks |
//!
//! Commands that change state in the same tick, such as placements, fades and
//! camera moves, and commands whose message other systems also write keep
//! their own path in the host.

use crate::AddFieldMessage;

use bevy::prelude::*;
use lifestream_vm_field::{
    AnimationCommand, BackgroundCommand, EntityCommand, KawaiCommand, MapCommand, MovementCommand,
    OperationCommand, QuirkCommand,
};

/// Carries a field script command of a domain to its engine consumers.
///
/// The field VM host writes it during the VM tick in [`FixedUpdate`] and in the
/// init call replay at field load, in opcode order. The streams belong to the
/// field that wrote them: field load clears them. A consumer ignores the
/// variants of other consumers.
#[derive(Message, Debug)]
pub(crate) struct FieldScript<T: Send + Sync + 'static>(
    /// Command as the field VM issued it.
    pub(crate) T,
);

/// Registers the command streams as field messages.
pub(super) fn register(app: &mut App) {
    app.add_field_message::<FieldScript<EntityCommand>>()
        .add_field_message::<FieldScript<AnimationCommand>>()
        .add_field_message::<FieldScript<KawaiCommand>>()
        .add_field_message::<FieldScript<BackgroundCommand>>()
        .add_field_message::<FieldScript<MapCommand>>()
        .add_field_message::<FieldScript<QuirkCommand>>()
        .add_field_message::<FieldScript<OperationCommand>>()
        .add_field_message::<FieldScript<MovementCommand>>();
}
