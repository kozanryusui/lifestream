//! Captures visual positions from invocation placement, actor points and named visual poses.
//!
//! Callers bind scene entities before execution. Each visual birth samples after
//! fixed model-point publication and retains its position throughout playback.
//! Required missing points fault the batch before visual entities are spawned.
//! Auxiliary instance slots select live entities. Shared slots live on the
//! battle scene in [`SharedAnchors`] and outlast the invocation that writes them. Models without extent metadata
//! use zero camera-ray displacement; attachment selectors require their metadata.

use crate::{
    actor::{placement::ActorExtent, ActorAttachments, ModelPoints, PointPose},
    effect::{
        mesh::ViewCover,
        position::PositionBinding,
        recipe::{
            AnchorRadial, AnchorSlot, AnchorSource, ContinuityKey, EffectAnchor, FrameSlot,
            MeshSample, ModelSlot, PointSelection, SharedSlot, VisualSlot,
        },
        runtime::binding::EffectResults,
        sprite::Billboard,
    },
    presentation::TransformSamples,
};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{collections::BTreeMap, sync::Arc};

/// Retains captured placements and named visual poses for an invocation's fixed operations.
///
/// Execution updates captures while resolving its batch. Later operations read
/// the saved values until the invocation owner is removed. Failure cancels the
/// invocation and its children.
/// Visual poses remain available during their clip's display ticks; later reads fault.
#[derive(Component, Clone, Default)]
pub(crate) struct CapturedAnchors {
    /// Invocation-owned rigid world transforms indexed by recipient context and frame slot.
    pub(super) frames: BTreeMap<(Option<usize>, FrameSlot), Transform>,
    /// Invocation-owned placements indexed by recipient context and authored slot.
    pub(super) anchors: BTreeMap<(Option<usize>, AnchorSlot), (Billboard, AnchorSample)>,
    /// Invocation-owned world paths in Bevy units indexed by recipient context and authored slot.
    pub(super) paths: BTreeMap<(Option<usize>, AnchorSlot), Arc<[Vec3]>>,
    /// Invocation-owned visual clips indexed by recipient context and definition slot.
    pub(super) visuals: BTreeMap<(Option<usize>, VisualSlot), VisualAnchor>,
    /// Last poses of keyed draws indexed by recipient context and continuity key.
    pub(super) continuity: BTreeMap<(Option<usize>, ContinuityKey), ContinuityRecord>,
    /// Cursor-supplied age of the current emission batch, in unpaused battle frames.
    pub(super) age: u32,
    /// Invocation-owned auxiliary entities indexed by recipient context and model slot.
    pub(super) models: BTreeMap<(Option<usize>, ModelSlot), ModelBinding>,
    /// Scene-owned battle camera transform of the current fixed tick, in Bevy world units; absent without a camera rig.
    pub(super) camera: Option<Transform>,
    /// Shares that the current batch wrote, in write order; the executor publishes them after the batch binds.
    ///
    /// Later operations of the batch read the last write of a slot before the scene's [`SharedAnchors`].
    pub(super) published: Vec<(SharedSlot, (Billboard, AnchorSample))>,
    /// Copy of the scene's shared effect control word that the current batch reads and writes.
    pub(super) flags: u32,
    /// Set when the current batch wrote [`CapturedAnchors::flags`]; the executor publishes it after the batch binds.
    pub(super) flags_written: bool,
}

/// Retains the last pose of a keyed draw for the draw that continues it.
#[derive(Clone)]
pub(crate) struct ContinuityRecord {
    /// Invocation age of the battle frame that shows the pose, in unpaused battle frames.
    pub(super) shown: u32,
    /// Pose shown on that battle frame.
    pub(super) pose: ContinuityPose,
}

/// Selects the pose form of a keyed draw.
#[derive(Clone)]
pub(crate) enum ContinuityPose {
    /// Sprite placement whose anchor is in Bevy world units.
    Sprite(Billboard),
    /// Mesh clip sample whose translation is in Bevy world units.
    Mesh(MeshSample),
    /// Camera-placed mesh clip sample in camera axes and its source in Bevy world units.
    Camera {
        /// Clip sample in the camera basis at the source.
        sample: MeshSample,
        /// Source position in Bevy world units.
        source: Vec3,
    },
}

impl CapturedAnchors {
    /// Returns the pose that a keyed draw born in the current batch continues from.
    ///
    /// The predecessor must show its last pose on the battle frame before the
    /// current batch.
    pub(super) fn continued(
        &self,
        recipient: Option<usize>,
        key: &ContinuityKey,
    ) -> Option<&ContinuityPose> {
        self.continuity
            .get(&(recipient, *key))
            .filter(|record| record.shown.checked_add(1) == Some(self.age))
            .map(|record| &record.pose)
    }
}

/// Retains battle-scoped placements and the control word that effects share across invocations.
///
/// The effect executor inserts this on the battle scene root at the first
/// [`EffectOperation::ShareAnchor`](crate::effect::recipe::EffectOperation::ShareAnchor)
/// and updates it after each batch that shares placement. Every invocation of
/// the scene reads it through [`AnchorSource::Shared`]. A write replaces the
/// slot's earlier value; the values stay until the scene root despawns.
#[derive(Component, Clone, Default)]
pub(crate) struct SharedAnchors {
    /// Scene-owned placements indexed by definition slot, with the sample of the writing invocation.
    pub(super) slots: BTreeMap<SharedSlot, (Billboard, AnchorSample)>,
    /// Scene-owned effect control word that [`EffectOperation::ShareFlags`](crate::effect::recipe::EffectOperation::ShareFlags) writes; zero until the first write.
    pub(super) flags: u32,
}

impl CapturedAnchors {
    /// Returns the published auxiliary entity in a model slot.
    ///
    /// Recipient-local slots take precedence over global slots. A slot whose
    /// instance changes in the current fixed batch has no published points yet
    /// and returns an error, as does an absent slot.
    pub(crate) fn live_model(&self, recipient: Option<usize>, slot: &ModelSlot) -> Result<Entity> {
        let binding = self
            .models
            .get(&(recipient, *slot))
            .or_else(|| self.models.get(&(None, *slot)))
            .context("effect model slot is absent")?;
        let ModelBinding::Live(entity) = binding else {
            bail!("effect model points require a later fixed update after slot changes");
        };
        Ok(*entity)
    }
}

/// Retains a model slot while a fixed batch changes its instance.
#[derive(Clone)]
pub(super) enum ModelBinding {
    /// Selects the hierarchy published by an earlier fixed batch.
    Live(
        /// Invocation-owned placement whose points must exist when sampled.
        Entity,
    ),
    /// Blocks sampling until the current birth or removal batch finishes.
    Pending(
        /// Previous hierarchy canceled when the pending operation submits.
        Option<Entity>,
    ),
}

/// Reads the model points, extents, attachments and poses of scene actors.
pub(super) type ActorPoints<'w, 's> = Query<
    'w,
    's,
    (
        &'static ModelPoints,
        Option<&'static ActorExtent>,
        Option<&'static ActorAttachments>,
        &'static TransformSamples,
    ),
>;

/// Holds the inputs that anchor sampling reads for an operation of a fixed batch.
///
/// The executor builds a sampler for each started operation after fixed actor
/// publication. Callers pass the invocation's current [`CapturedAnchors`] and
/// visual random stream to each sample.
pub(super) struct AnchorSampler<'a> {
    /// Invocation placement and bound actor slots.
    pub placement: &'a EffectPlacement,
    /// Scene actors whose published points and poses anchors read.
    pub actors: &'a ActorPoints<'a, 'a>,
    /// Recipient branch of the operation; absence selects invocation-wide slots.
    pub recipient: Option<usize>,
    /// Action result bindings; absent for visual invocations.
    pub results: Option<&'a EffectResults>,
    /// Scene-owned shared anchors as they stood before the batch.
    pub shared: &'a BTreeMap<SharedSlot, (Billboard, AnchorSample)>,
}

impl AnchorSampler<'_> {
    /// Binds a position source after fixed actor publication.
    ///
    /// Saved anchors remain fixed. Actor indices and random point choices latch at
    /// birth; later updates follow that point. Visual and anchor paths must cover every
    /// emission tick and remain owned by the controller after the invocation returns.
    pub(super) fn bind_position(
        &self,
        anchor: &EffectAnchor,
        saved: &CapturedAnchors,
        random: &mut SmallRng,
        ticks: u16,
    ) -> Result<(PositionBinding, Vec3)> {
        let recipient = self.recipient;
        let (captured, sampled) = self.sample(anchor, saved, random)?;
        let point = match (&anchor.source, sampled) {
            (
                AnchorSource::ActorPoint { .. }
                | AnchorSource::ModelPoint { .. }
                | AnchorSource::RecipientPoint { .. }
                | AnchorSource::SourcePoint { .. }
                | AnchorSource::SourceLocal { .. },
                AnchorSample::ActorPoint { actor, point },
            ) => PositionBinding::Actor {
                entity: actor,
                point,
                local: match &anchor.source {
                    AnchorSource::ModelPoint { local, .. }
                    | AnchorSource::ActorPoint { local, .. }
                    | AnchorSource::SourceLocal { local, .. } => *local,
                    _ => Vec3::ZERO,
                },
                ground: anchor.ground,
            },
            (AnchorSource::Visual { slot, point }, AnchorSample::Visual { age, .. }) => {
                let visual = saved
                    .visuals
                    .get(&(recipient, *slot))
                    .context("effect position visual is absent")?;
                let poses = visual
                    .samples
                    .get(age as usize..age as usize + usize::from(ticks))
                    .context("effect controller exceeds its visual path")?;
                let values = poses
                    .iter()
                    .map(|pose| {
                        let mut value = visual.origin + pose.transform.transform_point(*point);
                        if anchor.ground {
                            value.y = 0.0;
                        }
                        value
                    })
                    .collect::<Vec<_>>();
                ensure!(
                    values.iter().all(|value| value.is_finite()),
                    "effect position path is non-finite"
                );
                PositionBinding::Path(values.into())
            }
            (AnchorSource::Path(slot), _) => {
                let path = saved
                    .paths
                    .get(&(recipient, *slot))
                    .context("effect path slot is absent")?;
                ensure!(
                    path.len() >= usize::from(ticks),
                    "effect controller exceeds its path"
                );
                let values = path
                    .iter()
                    .map(|value| {
                        let mut value = *value;
                        if anchor.ground {
                            value.y = 0.0;
                        }
                        value
                    })
                    .collect::<Vec<_>>();
                PositionBinding::Path(values.into())
            }
            _ => PositionBinding::Fixed(captured.anchor),
        };
        Ok((point, captured.anchor))
    }
}

/// Retains a named visual's fixed poses while its invocation can emit attachments.
#[derive(Clone)]
pub(super) struct VisualAnchor {
    /// Cursor-captured birth age in unpaused battle frames.
    pub birth: u32,
    /// Birth-captured world origin in Bevy battle units.
    pub origin: Vec3,
    /// Visual-owned fixed poses also consumed by its mesh controller; the final pose remains available for fragment handoff.
    pub samples: Arc<[MeshSample]>,
}

/// Supplies captured placement and actor slots throughout an effect owner's lifetime.
///
/// Invocation callers produce these bindings. Fixed execution samples them until
/// root return; inspection can read them until cancellation or owner removal.
#[derive(Component)]
pub(crate) struct EffectPlacement {
    /// Caller-captured world position, camera-local offsets and dimensionless scale.
    pub captured: Billboard,
    /// Caller-bound scene actor entities indexed by definition-local actor slot.
    pub actors: Vec<Entity>,
    /// Caller-selected bit-pattern seed for invocation-owned visual randomness.
    pub seed: u64,
}

/// Identifies the position source captured by a visual birth.
#[derive(Clone, Debug)]
pub(crate) enum AnchorSample {
    /// Retains the invocation's captured position.
    Invocation,
    /// Locks the birth to the rendered camera.
    View {
        /// Scaling of the camera-local image selected by the sprite recipe.
        cover: Option<ViewCover>,
    },
    /// Retains the fixed visual age sampled by this birth.
    Visual {
        /// Executor-sampled visual age in unpaused battle frames.
        age: u32,
    },
    /// Retains the actor and actual point chosen on the birth update.
    ActorPoint {
        /// Caller-bound scene actor entity retained for birth diagnostics.
        actor: Entity,
        /// Executor-selected model point or weapon root.
        point: PointPose,
    },
}

/// Samples placement orientation from a captured frame, preserving world axes for other anchors.
pub(super) fn orientation(
    anchor: &EffectAnchor,
    saved: &CapturedAnchors,
    recipient: Option<usize>,
) -> Result<Quat> {
    let AnchorSource::Frame { slot, .. } = &anchor.source else {
        return Ok(Quat::IDENTITY);
    };
    frame_rotation(slot, saved, recipient)
}

/// Samples a captured frame's world rotation; recipient-local frames take precedence over global frames.
pub(super) fn frame_rotation(
    slot: &FrameSlot,
    saved: &CapturedAnchors,
    recipient: Option<usize>,
) -> Result<Quat> {
    Ok(saved
        .frames
        .get(&(recipient, *slot))
        .or_else(|| saved.frames.get(&(None, *slot)))
        .context("effect coordinate frame is absent")?
        .rotation)
}

impl AnchorSampler<'_> {
    /// Captures a birth's world position after fixed actor publication.
    ///
    /// Random selection consumes the invocation's visual stream after checking the
    /// point list is nonempty. Gameplay randomness and render frequency do not drive it.
    pub(super) fn sample(
        &self,
        anchor: &EffectAnchor,
        saved: &CapturedAnchors,
        random: &mut SmallRng,
    ) -> Result<(Billboard, AnchorSample)> {
        let (placement, actors, recipient, results) =
            (self.placement, self.actors, self.recipient, self.results);
        let mut captured = placement.captured.clone();
        let mut sample = AnchorSample::Invocation;
        if let AnchorSource::Frame { slot, point } = &anchor.source {
            let frame = saved
                .frames
                .get(&(recipient, *slot))
                .or_else(|| saved.frames.get(&(None, *slot)))
                .context("effect coordinate frame is absent")?;
            captured.anchor = frame.transform_point(*point);
            captured.radial = 0.0;
        }
        if let AnchorSource::Shared(slot) = &anchor.source {
            // A share of this batch replaces the scene's value for later operations.
            (captured, sample) = saved
                .published
                .iter()
                .rev()
                .find(|(published, _)| published == slot)
                .map(|(_, value)| value)
                .or_else(|| self.shared.get(slot))
                .with_context(|| {
                    format!("effect shared anchor slot {} has not been shared", slot.0)
                })?
                .clone();
        }
        if let AnchorSource::Captured(slot) = &anchor.source {
            (captured, sample) = saved
                .anchors
                .get(&(recipient, *slot))
                .with_context(|| format!("effect anchor slot {} has not been captured", slot.0))?
                .clone();
        }
        if let AnchorSource::Split { horizontal, height } = &anchor.source {
            let slot = |slot: &AnchorSlot| {
                saved
                    .anchors
                    .get(&(recipient, *slot))
                    .with_context(|| format!("effect anchor slot {} has not been captured", slot.0))
            };
            let height = slot(height)?.0.anchor.y;
            (captured, sample) = slot(horizontal)?.clone();
            captured.anchor.y = height;
        }
        if let AnchorSource::Lower { horizontal, floor } = &anchor.source {
            let slot = |slot: &AnchorSlot| {
                saved
                    .anchors
                    .get(&(recipient, *slot))
                    .with_context(|| format!("effect anchor slot {} has not been captured", slot.0))
            };
            let floor = slot(floor)?.0.anchor.y;
            (captured, sample) = slot(horizontal)?.clone();
            captured.anchor.y = captured.anchor.y.min(floor);
        }
        if let AnchorSource::Path(slot) = &anchor.source {
            captured.anchor = *saved
                .paths
                .get(&(recipient, *slot))
                .and_then(|path| path.first())
                .with_context(|| format!("effect path slot {} has not been captured", slot.0))?;
            captured.radial = 0.0;
        }
        if let AnchorSource::Eye { point } = &anchor.source {
            let camera = saved
                .camera
                .as_ref()
                .context("effect eye anchor requires the battle camera")?;
            captured.anchor = camera.transform_point(*point);
            captured.radial = 0.0;
        }
        if let AnchorSource::View { point }
        | AnchorSource::ViewWide { point }
        | AnchorSource::ViewCover { point } = &anchor.source
        {
            // Rendering replaces the anchor with the camera position each frame.
            captured.anchor = Vec3::ZERO;
            captured.offset = *point;
            captured.radial = 0.0;
            sample = AnchorSample::View {
                cover: match anchor.source {
                    AnchorSource::ViewCover { .. } => Some(ViewCover::Zoom),
                    AnchorSource::ViewWide { .. } => Some(ViewCover::Widen),
                    _ => None,
                },
            };
        }
        if let AnchorSource::Between { from, to, fraction } = &anchor.source {
            let slot = |slot: &AnchorSlot| {
                saved
                    .anchors
                    .get(&(recipient, *slot))
                    .map(|(captured, _)| captured)
                    .with_context(|| format!("effect anchor slot {} has not been captured", slot.0))
            };
            let (from, to) = (slot(from)?, slot(to)?);
            captured = from.clone();
            captured.anchor = from.anchor.lerp(to.anchor, *fraction);
            captured.radial = from.radial + (to.radial - from.radial) * fraction;
        }
        if let AnchorSource::Visual { slot, point } = &anchor.source {
            let visual = saved
                .visuals
                .get(&(recipient, *slot))
                .with_context(|| format!("effect visual slot {} is absent", slot.0))?;
            let age = saved.age.saturating_sub(visual.birth);
            let pose = visual
                .samples
                .get(age as usize)
                .with_context(|| format!("effect visual slot {} has expired", slot.0))?;
            captured.anchor = visual.origin + pose.transform.transform_point(*point);
            captured.radial = 0.0;
            sample = AnchorSample::Visual { age };
        }
        let source = match &anchor.source {
            AnchorSource::ModelPoint { model, point, .. } => {
                Some((saved.live_model(recipient, model)?, point))
            }
            AnchorSource::ActorPoint { actor, point, .. } => Some((
                *placement
                    .actors
                    .get(actor.0)
                    .context("effect actor slot is absent")?,
                point,
            )),
            AnchorSource::RecipientPoint { point } => Some((
                *results
                    .context("effect recipient bindings are absent")?
                    .bindings
                    .recipients
                    .get(recipient.context("effect operation requires a recipient branch")?)
                    .context("effect recipient actor is absent")?,
                point,
            )),
            AnchorSource::LivingPoint { index, point } => Some((
                *results
                    .context("effect living actor bindings are absent")?
                    .bindings
                    .living
                    .get(*index)
                    .context("effect living actor is absent")?,
                point,
            )),
            AnchorSource::SourcePoint { point } | AnchorSource::SourceLocal { point, .. } => {
                Some((
                    results
                        .context("effect source bindings are absent")?
                        .bindings
                        .origin,
                    point,
                ))
            }
            _ => None,
        };
        if let Some((entity, point)) = source {
            let (model, extent, attachments, _) =
                actors.get(entity).context("effect actor is absent")?;
            let points = model
                .fixed
                .as_ref()
                .context("effect actor model points are absent")?;
            ensure!(!points.is_empty(), "effect actor has no model points");
            let point = match point {
                PointSelection::Index(point) => PointPose::Joint(*point),
                PointSelection::Attachment(selector) => PointPose::Joint(
                    attachments
                        .context("effect actor attachment metadata is absent")?
                        .selectors
                        .get(*selector)
                        .cloned()
                        .flatten()
                        .context("effect actor attachment is absent")?,
                ),
                PointSelection::SourceAttachment(selector) => {
                    let origin = results
                        .context("effect source bindings are absent")?
                        .bindings
                        .origin;
                    let (_, _, source_attachments, _) = actors
                        .get(origin)
                        .context("effect source actor is absent")?;
                    let index = source_attachments
                        .context("effect source attachment metadata is absent")?
                        .selectors
                        .get(*selector)
                        .cloned()
                        .flatten()
                        .context("effect source attachment is absent")?;
                    // An index past the anchored actor's points has no defined
                    // point there, so the motion root stands in.
                    PointPose::Joint(if index < points.len() { index } else { 0 })
                }
                PointSelection::Random => PointPose::Joint(random.random_range(0..points.len())),
                PointSelection::Weapon => PointPose::Weapon,
                PointSelection::Placement => PointPose::Placement,
            };
            let pose = model.fixed_pose(&point).with_context(|| {
                format!("effect model point {point:?} is absent for {entity:?}")
            })?;
            captured.anchor = match &anchor.source {
                AnchorSource::ModelPoint { local, .. }
                | AnchorSource::ActorPoint { local, .. }
                | AnchorSource::SourceLocal { local, .. } => pose.transform_point(*local),
                _ => pose.translation(),
            };
            captured.radial = match extent {
                Some(extent) => -extent.world_distance(model)?,
                None => 0.0,
            };
            sample = AnchorSample::ActorPoint {
                actor: entity,
                point,
            };
        }
        if let AnchorRadial::Fixed { distance } = &anchor.radial {
            captured.radial = *distance;
        }
        ensure!(
            captured.anchor.is_finite() && captured.radial.is_finite(),
            "effect anchor is non-finite"
        );
        if anchor.ground {
            captured.anchor.y = 0.0;
        }
        Ok((captured, sample))
    }
}
