//! Prepares combat actor changes, staging tracks and common actor visuals.
//!
//! Preparation selects the affected actors at birth through [`selection`].
//! Submission applies [`ActorChange`] values to actor presentation; staging
//! tracks and actor visuals start their own controllers.

use super::{
    anchors::{self, AnchorSampler, CapturedAnchors},
    selection, BatchInputs, PreparedOperation,
};
use crate::{
    actor::staging::pose::{self as staging, FollowBinding},
    combatant::{ActorIdentity, ActorSource},
    effect::{
        position::PositionBinding,
        recipe::{
            ActorFadeRecipe, ActorGrowth, ActorHeight, ActorLease, ActorLeaseKind, ActorPlacement,
            ActorSuppression, ActorVisibility, ActorVisual, EffectAnchor, FadeActors,
            StageCoincident, StageFollow, StageRecipe,
        },
    },
    presentation::appearance::VisibilityDirection,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Contains a change of birth-captured combat actors, listed in formation identity order.
pub(in crate::effect::runtime::invocation) enum ActorChange {
    /// Writes the base placement of the actors.
    Place {
        /// Birth-captured combat entities.
        actors: Vec<Entity>,
        /// Definition-owned base pose in Bevy world units and axes.
        pose: Transform,
    },
    /// Writes the base height of the actors.
    Lift {
        /// Birth-captured combat entities.
        actors: Vec<Entity>,
        /// Definition-owned base height in Bevy world units.
        height: f32,
    },
    /// Writes the display suppression of the actors.
    Suppress {
        /// Birth-captured combat entities.
        actors: Vec<Entity>,
        /// Definition-owned suppression.
        suppressed: bool,
    },
    /// Mixes the actors toward a color under finite effect ownership.
    Fade {
        /// Birth-captured combat entities.
        actors: Vec<Entity>,
        /// Definition-owned fade word writes for each battle frame and the mix color.
        recipe: ActorFadeRecipe,
    },
    /// Hides, holds or freezes the actors under finite effect ownership.
    Lease {
        /// Definition-owned lease effect.
        kind: ActorLeaseKind,
        /// Birth-captured combat entities.
        actors: Vec<Entity>,
        /// Definition-owned lifetime in eligible battle frames.
        ticks: u16,
    },
    /// Changes the model scale of the actors persistently.
    Grow {
        /// Birth-captured combat entities.
        actors: Vec<Entity>,
        /// Definition-owned dimensionless scale change per eligible battle frame.
        step: f32,
        /// Definition-owned number of steps.
        ticks: u16,
    },
    /// Fades the actors out or in persistently under action scope ownership.
    Visibility {
        /// Birth-captured combat entities.
        actors: Vec<Entity>,
        /// Definition-owned fade duration in battle frames.
        ticks: u8,
        /// Definition-owned fade direction.
        direction: VisibilityDirection,
    },
    /// Fades the actors out under a lease that restores them when it ends early.
    VanishLeased {
        /// Birth-captured combat entities.
        actors: Vec<Entity>,
        /// Definition-owned fade duration in battle frames.
        fade: u8,
        /// Definition-owned lease cap in eligible battle frames.
        ticks: u16,
    },
    /// Fades in the actors that the invocation's vanish leases hold.
    AppearLeased {
        /// Definition-owned fade duration in battle frames.
        ticks: u8,
    },
}

/// Selects the formation actors of an actor fade.
pub(super) fn fade(
    actors: &FadeActors,
    fade: &ActorFadeRecipe,
    sampler: &AnchorSampler,
    identities: &Query<(Entity, &ActorIdentity)>,
) -> Result<PreparedOperation> {
    let recipients: &[Entity] = match actors {
        FadeActors::All | FadeActors::Index(_) => &[],
        FadeActors::Recipients | FadeActors::Others => {
            &sampler
                .results
                .context("actor fade recipient bindings are absent")?
                .bindings
                .recipients
        }
    };
    let mut selected: Vec<_> = identities
        .iter()
        .filter(|(_, identity)| {
            matches!(
                identity.source,
                ActorSource::Party { .. } | ActorSource::Enemy { .. }
            )
        })
        .filter(|(entity, identity)| match actors {
            FadeActors::All => true,
            FadeActors::Recipients => recipients.contains(entity),
            FadeActors::Others => !recipients.contains(entity),
            FadeActors::Index(index) => identity.source.original_index() == Some(*index),
        })
        .map(|(entity, identity)| (identity.id.value, entity))
        .collect();
    selected.sort_unstable_by_key(|(id, _)| *id);
    Ok(PreparedOperation::Actors(ActorChange::Fade {
        actors: selected.into_iter().map(|(_, entity)| entity).collect(),
        recipe: fade.clone(),
    }))
}

/// Selects the actors of a finite actor lease.
pub(super) fn lease(
    kind: &ActorLeaseKind,
    lease: &ActorLease,
    sampler: &AnchorSampler,
    identities: &Query<(Entity, &ActorIdentity)>,
) -> Result<PreparedOperation> {
    let births = selection::resolve(&lease.selection, &lease.coincident, sampler, identities)?;
    Ok(PreparedOperation::Actors(ActorChange::Lease {
        kind: *kind,
        actors: births.into_iter().map(|birth| birth.entity).collect(),
        ticks: lease.ticks,
    }))
}

/// Selects the actors of a persistent scale change.
pub(super) fn grow(
    recipe: &ActorGrowth,
    sampler: &AnchorSampler,
    identities: &Query<(Entity, &ActorIdentity)>,
) -> Result<PreparedOperation> {
    let births = selection::resolve(
        &recipe.selection,
        &StageCoincident::Exclude,
        sampler,
        identities,
    )?;
    Ok(PreparedOperation::Actors(ActorChange::Grow {
        actors: births.into_iter().map(|birth| birth.entity).collect(),
        step: recipe.step,
        ticks: recipe.ticks,
    }))
}

/// Selects the actors of a visibility fade.
pub(super) fn visibility(
    visibility: &ActorVisibility,
    sampler: &AnchorSampler,
    identities: &Query<(Entity, &ActorIdentity)>,
) -> Result<PreparedOperation> {
    let (fade, direction, lease) = match visibility {
        ActorVisibility::Vanish { fade, lease } => (fade, VisibilityDirection::Disappear, lease),
        ActorVisibility::Appear(fade) => (fade, VisibilityDirection::Appear, &None),
        ActorVisibility::AppearLeased { ticks } => {
            return Ok(PreparedOperation::Actors(ActorChange::AppearLeased {
                ticks: *ticks,
            }));
        }
    };
    let births = selection::resolve(&fade.selection, &fade.coincident, sampler, identities)?;
    let actors = births.into_iter().map(|birth| birth.entity).collect();
    Ok(PreparedOperation::Actors(match lease {
        Some(ticks) => ActorChange::VanishLeased {
            actors,
            fade: fade.ticks,
            ticks: *ticks,
        },
        None => ActorChange::Visibility {
            actors,
            ticks: fade.ticks,
            direction,
        },
    }))
}

/// Selects the actors of a base height change.
pub(super) fn lift(
    recipe: &ActorHeight,
    sampler: &AnchorSampler,
    identities: &Query<(Entity, &ActorIdentity)>,
) -> Result<PreparedOperation> {
    let births = selection::resolve(
        &recipe.selection,
        &StageCoincident::Exclude,
        sampler,
        identities,
    )?;
    Ok(PreparedOperation::Actors(ActorChange::Lift {
        actors: births.into_iter().map(|birth| birth.entity).collect(),
        height: recipe.height,
    }))
}

/// Selects the actors of a display suppression change.
pub(super) fn suppress(
    recipe: &ActorSuppression,
    sampler: &AnchorSampler,
    identities: &Query<(Entity, &ActorIdentity)>,
) -> Result<PreparedOperation> {
    let births = selection::resolve(
        &recipe.selection,
        &StageCoincident::Exclude,
        sampler,
        identities,
    )?;
    Ok(PreparedOperation::Actors(ActorChange::Suppress {
        actors: births.into_iter().map(|birth| birth.entity).collect(),
        suppressed: recipe.suppressed,
    }))
}

/// Selects the actors of a base placement change.
pub(super) fn place(
    recipe: &ActorPlacement,
    sampler: &AnchorSampler,
    identities: &Query<(Entity, &ActorIdentity)>,
) -> Result<PreparedOperation> {
    let births = selection::resolve(
        &recipe.selection,
        &StageCoincident::Exclude,
        sampler,
        identities,
    )?;
    Ok(PreparedOperation::Actors(ActorChange::Place {
        actors: births.into_iter().map(|birth| birth.entity).collect(),
        pose: Transform {
            translation: recipe.translation,
            rotation: recipe.rotation,
            ..Transform::IDENTITY
        },
    }))
}

/// Binds the origin, follow points and actors of finite pose tracks.
pub(super) fn stage(
    recipe: &StageRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
    inputs: &BatchInputs,
) -> Result<PreparedOperation> {
    let mut recipe = recipe.clone();
    recipe.rotation =
        anchors::orientation(&recipe.anchor, saved, sampler.recipient)? * recipe.rotation;
    let origin = sampler.sample(&recipe.anchor, saved, random)?.0.anchor;
    // A follow point's birth position replaces the anchor position as the origin.
    let follow = match &recipe.follow {
        StageFollow::Off => None,
        StageFollow::Point(anchor) => Some((anchor, None)),
        StageFollow::Blend { from, to, weight } => Some((from, Some((to, *weight)))),
    };
    let follow = match follow {
        None => None,
        Some((from, to)) => {
            let mut bind = |anchor: &EffectAnchor| -> Result<(PositionBinding, Vec3)> {
                let (binding, position) = sampler.bind_position(anchor, saved, random, 1)?;
                ensure!(
                    matches!(binding, PositionBinding::Actor { .. }),
                    "actor staging follow requires a live actor point"
                );
                Ok((binding, position))
            };
            let (from, start) = bind(from)?;
            let (to, birth) = match to {
                Some((to, weight)) => {
                    let (to, end) = bind(to)?;
                    (Some((to, weight)), start.lerp(end, weight))
                }
                None => (None, start),
            };
            Some(FollowBinding { from, to, birth })
        }
    };
    let origin = follow.as_ref().map_or(origin, |follow| follow.birth);
    let births = selection::resolve(
        &recipe.selection,
        &recipe.coincident,
        sampler,
        inputs.identities,
    )?;
    Ok(PreparedOperation::StageActors(staging::bind(
        inputs.root,
        &recipe,
        origin,
        follow,
        &births,
    )?))
}

/// Samples the placement of a common actor visual.
pub(super) fn visual(
    visual: &ActorVisual,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
    identities: &Query<(Entity, &ActorIdentity)>,
) -> Result<PreparedOperation> {
    match visual {
        ActorVisual::Impact {
            visual,
            scale,
            anchor,
            mirror,
        } => {
            let (mut placement, _) = sampler.sample(anchor, saved, random)?;
            // The row multiplier scales the table's camera-plane offsets and sprite scales
            // alike; a negative X scale mirrors both.
            placement.offset = Vec3::ZERO;
            placement.roll = 0.0;
            placement.scale = Vec2::new(if *mirror { -*scale } else { *scale }, *scale);
            Ok(PreparedOperation::Impact {
                visual: *visual,
                placement,
            })
        }
        ActorVisual::GroundFlash(selection) => {
            let births =
                selection::resolve(selection, &StageCoincident::Exclude, sampler, identities)?;
            births
                .into_iter()
                .map(|birth| {
                    let scale = birth.pose.scale.truncate();
                    ensure!(scale.is_finite(), "ground flash scale is non-finite");
                    Ok((birth.entity, scale))
                })
                .collect::<Result<Vec<_>>>()
                .map(PreparedOperation::GroundFlash)
        }
        ActorVisual::Spark {
            anchor,
            offset,
            scale,
        } => {
            let (sampled, _) = sampler.sample(anchor, saved, random)?;
            let anchor = sampled.anchor + *offset;
            ensure!(anchor.is_finite(), "actor spark position is non-finite");
            Ok(PreparedOperation::Spark {
                anchor,
                scale: *scale,
            })
        }
        ActorVisual::Gunfire {
            actor,
            point,
            offset,
            start,
            window,
        } => {
            let entity = identities
                .iter()
                .find(|(_, identity)| match &identity.source {
                    ActorSource::Party { slot, .. } => slot.index() as u16 == *actor,
                    ActorSource::Enemy { slot, .. } => 4 + u16::from(*slot) == *actor,
                    ActorSource::Preview => false,
                })
                .map(|(entity, _)| entity)
                .with_context(|| format!("gun-fire actor {actor} is absent"))?;
            Ok(PreparedOperation::Gunfire {
                actor: entity,
                point: *point,
                offset: *offset,
                start: *start,
                window: *window,
            })
        }
    }
}
