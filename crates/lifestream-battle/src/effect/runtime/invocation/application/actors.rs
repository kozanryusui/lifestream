//! Applies prepared combat actor changes during batch submission.
//!
//! Placement, height and suppression writes run as deferred commands in
//! operation order. Leases, growth and actor fades spawn controllers beneath
//! the invocation; visibility fades belong to the action scope so they finish
//! after the effect ends.

use super::super::batch::ActorChange;
use crate::{
    actor::{
        appearance::{fade::TintFadeLease, status::ScaleGrowth, ActorDisplay, ActorTint},
        staging::{FrozenStatus, HeldMotion, HiddenActors, PointerHold, VanishedActors},
    },
    effect::{recipe::ActorLeaseKind, runtime::result::EffectDetached},
    presentation::{
        appearance::{ModelVisibilityFade, VisibilityDirection},
        TransformSamples,
    },
};

use bevy::prelude::*;
use std::num::NonZeroU8;

/// Starts or queues an actor change beneath the invocation `entity` of the scene `root`.
pub(super) fn apply(commands: &mut Commands, root: Entity, entity: Entity, change: ActorChange) {
    match change {
        ActorChange::Place { actors, pose } => {
            for actor in actors {
                // Both samples take the pose, so the move does not interpolate.
                commands.queue(move |world: &mut World| {
                    if let Some(mut samples) = world.get_mut::<TransformSamples>(actor) {
                        samples.previous = pose;
                        samples.current = Transform {
                            scale: samples.current.scale,
                            ..pose
                        };
                        samples.previous.scale = samples.current.scale;
                    }
                });
            }
        }
        ActorChange::Lift { actors, height } => {
            for actor in actors {
                // Both samples take the height, so the move does not interpolate.
                commands.queue(move |world: &mut World| {
                    if let Some(mut samples) = world.get_mut::<TransformSamples>(actor) {
                        samples.previous.translation.y = height;
                        samples.current.translation.y = height;
                    }
                });
            }
        }
        ActorChange::Suppress { actors, suppressed } => {
            for actor in actors {
                commands.queue(move |world: &mut World| {
                    if let Some(mut display) = world.get_mut::<ActorDisplay>(actor) {
                        display.suppressed = suppressed;
                    }
                });
            }
        }
        ActorChange::Fade { actors, recipe } => {
            if !actors.is_empty() {
                commands.spawn((TintFadeLease::new(root, actors, recipe), ChildOf(entity)));
            }
        }
        ActorChange::Lease {
            kind,
            actors,
            ticks,
        } => {
            if actors.is_empty() {
                return;
            }
            match kind {
                ActorLeaseKind::Hide => commands.spawn((
                    HiddenActors {
                        root,
                        actors,
                        age: 0,
                        ticks,
                    },
                    ChildOf(entity),
                )),
                ActorLeaseKind::HoldMotion => commands.spawn((
                    HeldMotion {
                        root,
                        actors,
                        age: 0,
                        ticks,
                    },
                    ChildOf(entity),
                )),
                ActorLeaseKind::FreezeStatus => commands.spawn((
                    FrozenStatus {
                        root,
                        actors,
                        age: 0,
                        ticks,
                    },
                    ChildOf(entity),
                )),
                // The original sets a display flag; no task waits for it.
                ActorLeaseKind::HidePointer => commands.spawn((
                    PointerHold {
                        root,
                        actors,
                        age: 0,
                        ticks,
                    },
                    EffectDetached,
                    ChildOf(entity),
                )),
            };
        }
        ActorChange::Grow {
            actors,
            step,
            ticks,
        } => {
            if !actors.is_empty() {
                commands.spawn((
                    ScaleGrowth {
                        actors,
                        step,
                        remaining: ticks,
                    },
                    ChildOf(entity),
                ));
            }
        }
        ActorChange::VanishLeased {
            actors,
            fade,
            ticks,
        } => {
            commands.queue(move |world: &mut World| {
                vanish_leased(world, entity, root, actors, fade, ticks)
            });
        }
        ActorChange::Visibility {
            actors,
            ticks,
            direction,
        } => {
            // The action scope owns the fade, so it completes after the effect ends.
            commands.queue(move |world: &mut World| {
                fade_visibility(world, entity, actors, ticks, direction)
            });
        }
        ActorChange::AppearLeased { ticks } => {
            commands.queue(move |world: &mut World| {
                let leases: Vec<Entity> = world
                    .get::<Children>(entity)
                    .map(|children| children.iter().collect())
                    .unwrap_or_default();
                let actors: Vec<Entity> = leases
                    .into_iter()
                    .filter_map(|lease| world.get::<VanishedActors>(lease))
                    .flat_map(|lease| lease.actors.iter().cloned())
                    .collect();
                fade_visibility(world, entity, actors, ticks, VisibilityDirection::Appear)
            });
        }
    }
}

/// Starts vanish fades of the visible `actors` and a [`VanishedActors`] lease beneath `invocation`.
///
/// Actors that are suppressed at birth or lack presentation components stay
/// out of the fade and the lease. Without remaining actors nothing starts.
fn vanish_leased(
    world: &mut World,
    invocation: Entity,
    root: Entity,
    actors: Vec<Entity>,
    fade: u8,
    ticks: u16,
) {
    let visible: Vec<Entity> = actors
        .into_iter()
        .filter(|actor| {
            world
                .get::<ActorDisplay>(*actor)
                .is_some_and(|display| !display.suppressed)
        })
        .collect();
    if visible.is_empty() || world.get_entity(invocation).is_err() {
        return;
    }
    fade_visibility(
        world,
        invocation,
        visible.clone(),
        fade,
        VisibilityDirection::Disappear,
    );
    world.spawn((
        VanishedActors {
            root,
            actors: visible,
            age: 0,
            ticks,
        },
        ChildOf(invocation),
    ));
}

/// Starts visibility fades of `actors` under the action scope that owns `invocation`.
///
/// Each fade marks its actor translucent, as the actor stream's disappear and
/// appear requests do. Actors without presentation components are skipped. A
/// zero duration or a missing scope starts nothing.
fn fade_visibility(
    world: &mut World,
    invocation: Entity,
    actors: Vec<Entity>,
    ticks: u8,
    direction: VisibilityDirection,
) {
    let Some(duration) = NonZeroU8::new(ticks) else {
        return;
    };
    let Some(scope) = world
        .get::<ChildOf>(invocation)
        .map(|parent| parent.parent())
    else {
        return;
    };
    for actor in actors {
        let Ok(mut entity) = world.get_entity_mut(actor) else {
            continue;
        };
        let Ok(fade) = entity
            .get_components_mut::<(&mut ActorTint, &mut ActorDisplay)>()
            .map(|(mut tint, mut display)| {
                ModelVisibilityFade::new(actor, direction, duration, &mut tint, &mut display)
            })
        else {
            continue;
        };
        world.spawn((fade, ChildOf(scope)));
    }
}
