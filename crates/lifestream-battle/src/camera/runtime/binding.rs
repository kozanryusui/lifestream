//! Binds camera attachment recipes to action actors and published model points.
//!
//! Instruction execution resolves actor identities and selector slots once.
//! Motion workers retain point identities and sample fixed positions afterward.
//! Eye offsets use actor factors and optional facing; focus offsets apply height
//! only for snapshot operations. A snapshot of the target center uses the
//! horizontal midpoint of the targets' X/Z bounds at ground level with the raw
//! offset, like the original's actor 15.

use super::super::{actor::ActorCamera, scene::vector};
use crate::{
    actor::{appearance::status::StatusScale, placement::ActorHome, ActorAttachments, ModelPoints},
    combatant::{ActorId, BattleRoster},
    presentation::{
        action::{ActionPlayback, PlaybackBindings},
        TransformSamples,
    },
};

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::{CameraActor, CameraLane, CameraPoint};

/// Queries camera metadata and authoritative actor placement samples.
pub(super) type CameraActors<'w, 's> = Query<
    'w,
    's,
    (
        &'static ActorCamera,
        &'static ActorAttachments,
        &'static ModelPoints,
        &'static ActorHome,
        &'static TransformSamples,
        Option<&'static StatusScale>,
    ),
>;

/// Supplies action-owned identity and occurrence lookups during instruction binding.
pub(super) struct CameraBindings<'a> {
    /// Action scope's immutable resolution and result occurrence order.
    pub playback: &'a ActionPlayback,
    /// Action scope's acting actor and distinct target placements.
    pub actors: &'a PlaybackBindings,
    /// Scene-owned actor identities retained until teardown.
    pub roster: &'a BattleRoster,
}

impl CameraBindings<'_> {
    /// Resolves an actor source into occupied placements, retaining mapped occurrence identity.
    fn entities(&self, actor: &CameraActor, selected: &CameraSubject) -> Result<Vec<Entity>> {
        let entities = match actor {
            CameraActor::Acting => vec![self.actors.acting],
            CameraActor::Selected => match selected {
                CameraSubject::Actor(entity) => vec![*entity],
                CameraSubject::Targets => self.actors.targets.clone(),
            },
            CameraActor::Explicit(index) => {
                let id = ActorId {
                    value: u16::try_from(*index).context("camera actor index is negative")?,
                };
                vec![*self
                    .roster
                    .actors
                    .get(&id)
                    .context("camera actor is absent")?]
            }
            CameraActor::Mapped(index) => {
                let index =
                    usize::try_from(*index).context("camera occurrence slot is negative")?;
                let outcome = self
                    .playback
                    .resolved
                    .outcome
                    .as_ref()
                    .map_err(|failure| anyhow!("{failure}"))?;
                let hit = outcome
                    .groups
                    .iter()
                    .flat_map(|group| &group.hits)
                    .nth(index)
                    .context("camera occurrence slot is absent")?;
                vec![*self
                    .roster
                    .actors
                    .get(&hit.target)
                    .context("camera occurrence actor is absent")?]
            }
        };
        ensure!(
            !entities.is_empty() && entities.len() <= 10,
            "camera subject requires 1..=10 actors"
        );
        Ok(entities)
    }
}

/// Selects the camera's current actor subject.
pub(super) enum CameraSubject {
    /// Uses an occupied scene placement.
    Actor(
        /// Scene-owned actor placement retained until selection changes.
        Entity,
    ),
    /// Averages the action's distinct target placements.
    Targets,
}

/// Selects how actor metadata transforms a bound coordinate offset.
pub(super) enum PointMode {
    /// Applies eye dimension factors and optional actor-facing rotation.
    Eye {
        /// Instruction-owned rotation policy retained by the motion worker.
        facing: FacingMode,
    },
    /// Applies focus offsets with optional model-header height adjustment.
    Focus {
        /// Snapshot operations apply height; live tracking omits it.
        height: bool,
    },
    /// Adds the raw offset to the midpoint of the targets' X/Z bounds at Y zero.
    ///
    /// Snapshot operations on the target center use it; the offset keeps its
    /// scale and axes on both lanes.
    Center,
}

/// Selects the orientation source used by eye offsets.
pub(super) enum FacingMode {
    /// Leaves scaled offsets in scene axes.
    None,
    /// Rotates with the actor's formation/physical facing.
    Physical,
    /// Rotates with the actor's current displayed facing.
    Displayed,
}

/// Retains an actor and attachment point selected at instruction execution.
pub(super) struct BoundPoint {
    /// Scene-owned placement sampled throughout the worker's lifetime.
    actor: Entity,
    /// Model-owned zero-based point identity captured from the attachment selector.
    point: usize,
}

/// Supplies a bound actor-relative coordinate recipe for snapshot or live sampling.
pub struct PointRecipe {
    /// Instruction-bound actor points in distinct target order, required to be nonempty.
    points: Vec<BoundPoint>,
    /// Instruction-converted offset in Bevy scene axes and world units.
    offset: Vec3,
    /// Instruction-owned adjustment policy retained throughout the motion.
    mode: PointMode,
}

/// Binds archive selectors to scene entities before motion starts.
pub(super) fn bind(
    point: &CameraPoint,
    lane: &CameraLane,
    facing: bool,
    tracking: bool,
    selected: &CameraSubject,
    bindings: &CameraBindings,
    actors: &CameraActors,
) -> Result<PointRecipe> {
    let entities = bindings.entities(&point.actor, selected)?;
    let attachment =
        usize::try_from(point.attachment).context("camera attachment slot is negative")?;
    let mut points = Vec::new();
    for actor in entities {
        let (_, selectors, ..) = actors
            .get(actor)
            .context("camera actor metadata is absent")?;
        let point = selectors
            .selectors
            .get(attachment)
            .cloned()
            .flatten()
            .context("camera attachment selector is absent")?;
        points.push(BoundPoint { actor, point });
    }
    let center = !tracking
        && matches!(point.actor, CameraActor::Selected)
        && matches!(selected, CameraSubject::Targets);
    let mode = match lane {
        _ if center => PointMode::Center,
        CameraLane::Eye => PointMode::Eye {
            // The acting and explicit actors rotate with their physical facing;
            // the selected and mapped actors with their displayed facing.
            facing: if !facing {
                FacingMode::None
            } else if matches!(point.actor, CameraActor::Acting | CameraActor::Explicit(_)) {
                FacingMode::Physical
            } else {
                FacingMode::Displayed
            },
        },
        CameraLane::Focus => PointMode::Focus { height: !tracking },
    };
    Ok(PointRecipe {
        points,
        offset: vector(&point.offset),
        mode,
    })
}

/// Samples bound model points and transformed offsets after fixed actor publication.
pub(super) fn sample(recipe: &PointRecipe, actors: &CameraActors) -> Result<Vec3> {
    ensure!(
        !recipe.points.is_empty(),
        "camera bound point list is empty"
    );
    if matches!(recipe.mode, PointMode::Center) {
        // Bounds midpoint of the current positions; Bevy X/Z keep the native
        // order up to the Z sign, so the midpoint maps directly.
        let mut minimum = Vec2::splat(f32::INFINITY);
        let mut maximum = Vec2::splat(f32::NEG_INFINITY);
        for bound in &recipe.points {
            let (_, _, _, _, pose, _) = actors
                .get(bound.actor)
                .context("camera bound actor is absent")?;
            let position = pose.current.translation.xz();
            minimum = minimum.min(position);
            maximum = maximum.max(position);
        }
        let middle = (minimum + maximum) * 0.5;
        let result = Vec3::new(middle.x, 0.0, middle.y) + recipe.offset;
        ensure!(result.is_finite(), "camera target center is non-finite");
        return Ok(result);
    }
    let mut result = Vec3::ZERO;
    for bound in &recipe.points {
        let (camera, _, points, home, pose, scale) = actors
            .get(bound.actor)
            .context("camera bound actor is absent")?;
        let anchor = points
            .fixed
            .as_ref()
            .and_then(|points| points.get(bound.point))
            .context("camera bound model point is absent")?
            .translation();
        let mut offset = recipe.offset;
        match &recipe.mode {
            PointMode::Eye { facing } => {
                // An actor below its ordinary scale halves each Q8 factor, with
                // a floor of 0x100 (1.0), even for factors that start below it.
                let shrunk = scale.is_some_and(|scale| scale.current + scale.growth < 1.0);
                let factors = if shrunk {
                    ((camera.factors * 128.0).floor() / 256.0).max(Vec3::ONE)
                } else {
                    camera.factors
                };
                offset *= factors;
                offset = match facing {
                    FacingMode::None => offset,
                    FacingMode::Physical => home.facing * offset,
                    FacingMode::Displayed => pose.current.rotation * offset,
                };
            }
            PointMode::Focus { height: true } => offset.y += camera.height,
            PointMode::Focus { height: false } | PointMode::Center => {}
        }
        ensure!(
            anchor.is_finite() && offset.is_finite(),
            "camera point is non-finite"
        );
        result += (anchor + offset) / recipe.points.len() as f32;
    }
    ensure!(result.is_finite(), "camera point center is non-finite");
    Ok(result)
}

/// Samples the selected actor's header anchor in Bevy battle world coordinates.
pub(super) fn anchor(
    slot: i8,
    lane: &CameraLane,
    selected: &CameraSubject,
    bindings: &CameraBindings,
    actors: &CameraActors,
) -> Result<Vec3> {
    let slot = usize::try_from(slot).context("camera header anchor is negative")?;
    let entities = bindings.entities(&CameraActor::Selected, selected)?;
    let mut result = Vec3::ZERO;
    for entity in &entities {
        let (camera, _, _, _, pose, _) = actors
            .get(*entity)
            .context("camera header actor metadata is absent")?;
        let anchor = camera
            .anchors
            .get(slot)
            .context("camera header anchor exceeds model records")?;
        let mut position = if *lane == CameraLane::Eye {
            anchor.eye
        } else {
            anchor.focus
        };
        position.x += pose.current.translation.x;
        position.z += pose.current.translation.z;
        if slot != 0 {
            position.y += pose.current.translation.y;
        }
        ensure!(position.is_finite(), "camera header anchor is non-finite");
        result += position / entities.len() as f32;
    }
    ensure!(result.is_finite(), "camera header center is non-finite");
    Ok(result)
}
