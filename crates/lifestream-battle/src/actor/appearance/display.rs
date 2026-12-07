//! Owns actor display eligibility and temporary mesh suppression.
//!
//! Scene construction supplies initial suppression. Actor instructions change
//! display controls, and disappearance workers clear eligibility at retirement.
//! Fixed publication combines controls with effect-owned hiding after births and
//! cancellation and restarts the pose interpolation of actors that appear.
//! Shadows consume the resulting hierarchy visibility.

use crate::{
    actor::staging::HiddenActors,
    presentation::{self, TransformSamples},
};

use bevy::prelude::*;
use lifestream_formats::battle::ActorPresentation;
use std::collections::BTreeSet;

/// Retains independent display controls throughout the actor's scene lifetime.
#[derive(Component)]
pub(crate) struct ActorDisplay {
    /// Scene- or worker-owned eligibility; clearing suppression cannot restore this flag.
    pub eligible: bool,
    /// Instruction-owned temporary suppression, retained until another display request changes it.
    pub suppressed: bool,
}

/// Applies immediate actor display instructions before the next instruction executes.
///
/// These operations require actor state and can run in idle or preview streams.
pub(crate) fn apply(display: &mut ActorDisplay, operation: &ActorPresentation) -> bool {
    match operation {
        ActorPresentation::SuppressDisplay => {
            display.eligible = false;
            display.suppressed = true;
        }
        ActorPresentation::Visibility { value } => display.suppressed = *value == 0,
        _ => return false,
    }
    true
}

/// Publishes display controls after effect births and cancellation in [`FixedUpdate`].
///
/// Shadow updates consume this visibility afterward. Hidden actors continue to
/// publish their model points for attachment owners.
/// Hiding leases compose by union and release through their hierarchy. Eligibility
/// and instruction suppression continue to apply after the final lease retires.
///
/// Runs after the battle frame's pose samples. It is the only writer of an
/// actor's visibility: actors spawn hidden, and the first publication after
/// their first pose sample shows them. An actor that becomes visible shows its
/// current pose without interpolating from the poses it took while hidden.
pub(crate) fn publish(
    leases: Query<&HiddenActors>,
    mut actors: Query<(Entity, &ActorDisplay, &mut Visibility)>,
    children: Query<&Children>,
    mut samples: Query<&mut TransformSamples>,
) {
    let hidden: BTreeSet<_> = leases
        .iter()
        .flat_map(|lease| lease.actors.iter().cloned())
        .collect();
    for (entity, display, mut visibility) in &mut actors {
        let shown = display.eligible && !display.suppressed && !hidden.contains(&entity);
        if shown && matches!(*visibility, Visibility::Hidden) {
            // Heli Gunner's entry motion starts above the arena; interpolating from
            // its previous pose would draw it at its final position for a frame.
            for part in [entity]
                .into_iter()
                .chain(children.iter_descendants(entity))
            {
                if let Ok(mut samples) = samples.get_mut(part) {
                    samples.previous = samples.current;
                }
            }
        }
        visibility.set_if_neq(presentation::shown(shown));
    }
}
