//! Schedules action-name labels from actor presentation instructions.
//!
//! Actor execution creates scope-owned clocks. Fixed processing captures the
//! current command name, publishes a scene label and retires finite clocks.
//! Labels retain cosmetic scope ownership and do not enter script message queues.

mod clock;
mod name;

/// Publishes action labels and advances their fixed clocks.
pub(crate) use clock::advance;

use crate::actor::program::ProgramId;

use bevy::prelude::*;
use lifestream_formats::{battle::ActorPresentation, common::text::Character};

/// Retains an action-name label until fixed publication replaces or clears it.
///
/// [`advance`] writes this on the scene root. Message HUD presentation consumes
/// its encoded text when script message display has no active head.
#[derive(Component)]
pub(crate) struct ActionLabel {
    /// Clock-captured encoded command name, authoritative until the next fixed publication.
    pub text: Vec<Character>,
}

/// Selects the lifetime phase of a scope-owned action label clock.
enum LabelPhase {
    /// Captures the command name and saved display duration after its delay.
    Pending,
    /// Retains captured text until its unpaused countdown finishes.
    Showing {
        /// Clock-owned encoded command name latched at first display.
        text: Vec<Character>,
        /// Clock-owned remaining display duration in battle frames.
        remaining: u16,
    },
}

/// Retains label delay and display ownership beneath its action scope.
#[derive(Component)]
pub(crate) struct ActionMessageClock {
    /// Actor invocation identity that cancels pending and displayed labels on replacement.
    source: ProgramId,
    /// Clock-owned unpaused delay in battle frames; zero permits first display.
    delay: u16,
    /// Clock-owned captured text and finite display countdown after delay expiry.
    phase: LabelPhase,
}

/// Queues default-duration labels with an optional actor-authored display delay.
pub(crate) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    source: &ProgramId,
    operation: &ActorPresentation,
) -> bool {
    let delay = match operation {
        ActorPresentation::DefaultActionMessage => 0,
        ActorPresentation::ActionMessage { delay } => u16::from(*delay),
        _ => return false,
    };
    // The label callback's delay counts battle frames.
    commands.spawn((
        ActionMessageClock {
            source: *source,
            delay,
            phase: LabelPhase::Pending,
        },
        ChildOf(scope),
    ));
    true
}
