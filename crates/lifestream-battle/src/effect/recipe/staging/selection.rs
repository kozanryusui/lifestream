//! Defines the actors whose placement or visibility an effect can stage.
//!
//! Runtime resolves these selections at birth. Result recipients remain
//! action-owned; expanding a selection to coincident enemies leaves those
//! bindings unchanged.

use super::ActorGroup;
use crate::effect::recipe::ActorSlot;

/// Selects combat actors before optional coincident-enemy expansion.
#[derive(Clone, Debug)]
pub enum StageSelection {
    /// Selects occupied formation members.
    Group(
        /// Definition-owned party, enemy or all-actor group.
        ActorGroup,
    ),
    /// Selects definition-local actor slots in the invocation's placement bindings.
    Actors(
        /// Definition-owned slot indices; duplicates stage the actor once.
        &'static [ActorSlot],
    ),
    /// Selects the action's result recipients, with repeated occurrences deduplicated.
    Recipients,
    /// Selects the result recipient of the operation's recipient branch.
    Recipient,
    /// Selects the group members outside the result recipients.
    ///
    /// With coincident expansion, the enemies at a recipient's birth X/Z also
    /// count as recipients; the result itself is not expanded.
    Outside(
        /// Definition-owned party, enemy or all-actor group.
        ActorGroup,
    ),
    /// Selects the action's source actor.
    Source,
    /// Selects the combat actor with the original's actor index.
    ///
    /// Party slots are 0..=2 and enemy formation slots `4 + slot`. An absent
    /// actor selects nothing.
    Index(
        /// Definition-owned actor index in `0..=9`.
        u16,
    ),
    /// Selects the group members other than the action's source actor.
    Others(
        /// Definition-owned party, enemy or all-actor group.
        ActorGroup,
    ),
}
