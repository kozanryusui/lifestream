//! Orders scoped sound requests by the time producers issue them.
//!
//! A producer that spawns or inserts a component which requires [`SoundOrder`]
//! receives the next number of [`SoundSequence`] when the insertion applies.
//! Commands apply in the order their producer queued them, and systems apply
//! their commands in schedule order, so the numbers follow issue order.
//! [`start`](super::start) applies pending voices in ascending order, which
//! makes the last request issued for a channel in an update keep the channel.

use bevy::{
    ecs::{lifecycle::HookContext, world::DeferredWorld},
    prelude::*,
};

/// Counts issued sound requests for the whole application run.
///
/// The audio plugin initializes it. Only the [`SoundOrder`] insertion hook
/// advances it; the count does not reset between scenes.
#[derive(Resource, Default)]
pub struct SoundSequence {
    /// Number that the next issued request receives.
    next: u64,
}

/// Stores the issue number of a sound request.
///
/// Components that represent pending sound requests require it. The insertion
/// hook replaces the default value with the next [`SoundSequence`] number; the
/// number stays on the entity through playback. Without the resource the
/// number stays zero.
#[derive(Component, Default, Debug, Clone, Copy)]
#[component(on_add = issue)]
pub struct SoundOrder {
    /// Issue number, unique and increasing within an application run.
    pub sequence: u64,
}

/// Stamps a new [`SoundOrder`] with the next issue number.
fn issue(mut world: DeferredWorld, context: HookContext) {
    let Some(mut sequence) = world.get_resource_mut::<SoundSequence>() else {
        return;
    };
    let number = sequence.next;
    sequence.next = number.wrapping_add(1);
    if let Some(mut order) = world.get_mut::<SoundOrder>(context.entity) {
        order.sequence = number;
    }
}
