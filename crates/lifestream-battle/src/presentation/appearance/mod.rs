//! Routes disappearance and model visibility requests from actor presentation.
//!
//! Actor execution reads displayed status boundaries, so a future lethal hit
//! cannot hide a recipient before its result cue. Action scopes own disappearance
//! requests until the appearance worker consumes them or teardown cancels them.
//! Model visibility requests start on the following actor pass.

mod fade;
mod shake;
mod visibility;

pub(crate) use fade::{advance, spawn, DisappearanceFade};
pub(crate) use shake::{advance as advance_shakes, ActorShake};
use visibility::ModelVisibilityRequest;
pub(crate) use visibility::{
    advance as advance_visibility, spawn as spawn_visibility, ModelVisibilityFade,
    VisibilityDirection,
};

use super::resources::DisplayedActor;
use crate::actor::appearance::DisappearanceMode;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorPresentation;

/// Selects disappearance behavior and its sound cue owner.
pub(super) enum DisappearanceSelection {
    /// Uses model-selected behavior and enables its initialization sound.
    Model,
    /// Uses actor-instruction behavior and its supplied sound control.
    Explicit {
        /// Instruction-selected disappearance mode authoritative through worker creation.
        mode: DisappearanceMode,
        /// Instruction-selected initialization cue enable flag.
        sound: bool,
    },
    /// Uses the spin disappearance with its cue and without the red tint.
    Ready,
}

/// Requests an actor's disappearance presentation under its action scope.
#[derive(Component)]
pub(crate) struct DisappearanceRequest {
    /// Scene-owned recipient whose tint and pose receive disappearance mutations.
    pub actor: Entity,
    /// Request-owned mode and sound selection consumed during worker creation.
    pub(super) selection: DisappearanceSelection,
}

/// Schedules model visibility and model-selected, Death-qualified, explicit or ready-spin disappearances.
///
/// Death qualification reads [`DisplayedActor::final_death`], which the
/// recipient's last fatal hit of an action publishes. Other recipients finish
/// qualified requests without creating disappearance work, so an enemy killed
/// by an early hit of a multi-hit action keeps reacting until its last hit.
pub(crate) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    actor: Entity,
    operation: &ActorPresentation,
    displayed: Option<&DisplayedActor>,
) -> Result<bool> {
    let direction = match operation {
        ActorPresentation::Appear => Some(VisibilityDirection::Appear),
        ActorPresentation::Disappear => Some(VisibilityDirection::Disappear),
        _ => None,
    };
    if let Some(direction) = direction {
        commands.spawn((ModelVisibilityRequest { actor, direction }, ChildOf(scope)));
        return Ok(true);
    }
    let selection = match operation {
        ActorPresentation::FormationVisual => DisappearanceSelection::Model,
        ActorPresentation::EligibleFormationVisual => {
            let displayed =
                displayed.context("disappearance eligibility has no displayed status")?;
            if !displayed.final_death {
                return Ok(true);
            }
            DisappearanceSelection::Model
        }
        ActorPresentation::Appearance { mode, sound } => DisappearanceSelection::Explicit {
            mode: DisappearanceMode::from_model(mode),
            sound: *sound != 0,
        },
        ActorPresentation::Ready => DisappearanceSelection::Ready,
        _ => return Ok(false),
    };
    commands.spawn((DisappearanceRequest { actor, selection }, ChildOf(scope)));
    Ok(true)
}
