//! Prepares effect emissions before a fixed batch creates child entities.
//!
//! Invocation bindings resolve sprite assets and actor positions. Preparation
//! captures sound positions and sprite origins; a failed operand cancels the
//! batch before any operation reaches presentation.
//!
//! [`prepare`] dispatches each operation to the module of its family. Every
//! preparation reads anchors through an [`AnchorSampler`] and the scene inputs
//! of [`BatchInputs`].

mod actors;
mod capture;
mod field;
mod frame;
mod lightning;
mod line;
mod mesh;
mod model;
mod particle;
mod point;
mod polygon;
mod reveal;
mod screen;
mod selection;
mod shard;
mod sound;
mod sprite;
mod trail;

/// Supplies the actor changes that [`PreparedOperation::Actors`] carries.
pub(super) use actors::ActorChange;
/// Supplies the sprite births that [`PreparedOperation::Sprites`] carries.
pub(super) use sprite::PreparedSprite;

use super::{
    anchors::{self, AnchorSampler, CapturedAnchors, ContinuityPose, ContinuityRecord},
    EffectBindings,
};
use crate::{
    actor::{auxiliary::AuxiliaryPlayback, staging::pose::StagedActor, ModelAssets},
    arena::fade::{Backdrop, FadeTarget},
    camera::words::{CameraAttachment, WordCamera},
    combatant::ActorIdentity,
    effect::{
        capture::{CaptureBirth, CaptureInputs},
        lightning::{Lightning, LightningBirth},
        line::LineOrigin,
        marker::MarkerBirth,
        mesh::{fragment::FragmentBirth, MeshAlternateBinding, MeshPart, MeshPlacement, ViewCover},
        particle::field::FieldSample,
        polygon::PolygonOrigin,
        position::PositionBinding,
        recipe::{
            ArenaFadeRecipe, ArenaTarget, CameraRecipe, EffectOperation, FieldRecipe, FieldSlot,
            FocalRecipe, LineRecipe, LockRelease, MeshSample, ModelSlot, OverlayRamp, PanRecipe,
            PointRecipe, PolygonRecipe, TrailRecipe,
        },
        runtime::EffectStep,
        screen_layer::ScreenLayerBirth,
        shard::ShardBirth,
        sprite::Billboard,
        trail::{quads::QuadTrailBirth, TrailInput},
    },
    presentation::{
        action::ActionPlayback,
        cue::{PendingReveal, ResultDelivery},
        sound::SoundRequest,
    },
};
use lifestream_render::model::ModelMaterial;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::GunfireWindow;
use lifestream_types::SoundChannel;
use rand::rngs::SmallRng;
use std::{num::NonZeroU8, sync::Arc};

/// Holds the invocation and scene inputs that operation preparation reads during a fixed batch.
pub(super) struct BatchInputs<'a> {
    /// Catalog-owned assets of the invocation's effect.
    pub bindings: &'a EffectBindings,
    /// Scene actors with their formation identities.
    pub identities: &'a Query<'a, 'a, (Entity, &'static ActorIdentity)>,
    /// Action scopes whose results reveal cues address.
    pub scopes: &'a Query<'a, 'a, (&'static ActionPlayback, &'static mut ResultDelivery)>,
    /// Scene render inputs that image captures and image slots read.
    pub capture_inputs: &'a CaptureInputs<'a, 'a>,
    /// Live lightning graphs whose endpoints operations sample.
    pub graphs: &'a Query<'a, 'a, (&'static Lightning, &'static ChildOf)>,
    /// Battle scene root of the invocation.
    pub root: Entity,
    /// Invocation owner entity.
    pub owner: Entity,
    /// Scene mesh assets that geometry snapshots read.
    pub meshes: &'a Assets<Mesh>,
    /// Scene material assets that image captures read.
    pub materials: &'a Assets<ModelMaterial>,
}

/// Contains an emission whose assets and captured inputs are ready for submission.
pub(super) enum PreparedOperation {
    /// Sets the scene's battle lock, or its selection part, under effect ownership.
    LockBattle {
        /// Whether the lock also stops the battle timers.
        timers: bool,
        /// Definition-owned battle frames until release, counted after the owner's drainage when `drained` is set.
        ticks: u16,
        /// Definition-owned choice to count `ticks` from the effect owner's drainage.
        drained: bool,
    },
    /// Selects the scene's formation camera pose.
    FormationPose(
        /// Definition-owned zero-based pose index.
        usize,
    ),
    /// Changes the placement, display or visibility of captured combat actors.
    Actors(
        /// Birth-captured actors and the change.
        ActorChange,
    ),
    /// Starts finite pose tracks for captured combat actors.
    StageActors(
        /// Birth-owned world poses and actor identities.
        Vec<StagedActor>,
    ),
    /// Starts a birth-sampled typed camera controller.
    WordCamera(
        /// Birth-owned lane state and world-space view endpoints.
        WordCamera,
    ),
    /// Starts bounded triangle clips from a shape snapshot.
    Fragments(
        /// Birth-owned geometry, material and finite samples for each face.
        Vec<FragmentBirth>,
    ),
    /// Starts a frozen source renderer and publishes an image slot.
    CaptureImage {
        /// Birth-owned view, source geometry and rendering bounds.
        birth: CaptureBirth,
        /// Birth-bound recipient occurrence; absence selects global scope.
        recipient: Option<usize>,
    },
    /// Starts a birth-generated lightning graph with a bound world origin.
    Lightning(
        /// Birth-owned topology and finite controller state.
        LightningBirth,
    ),
    /// Darkens, tints or modulates the arena or replaces it with a backdrop under finite effect ownership.
    ArenaFade {
        /// Definition-owned weights for each battle frame and the color.
        recipe: ArenaFadeRecipe,
        /// Definition-owned stage change: a mix, a modulation or a backdrop region and depth.
        target: FadeTarget,
    },
    /// Follows an actor point with a fixed-size screen quad.
    ScreenMarker(
        /// Birth-selected actor point, texture coordinates and recipe.
        MarkerBirth,
    ),
    /// Raises or fades the scene's white screen overlay.
    ScreenOverlay(
        /// Definition-owned ramp direction and duration.
        OverlayRamp,
    ),
    /// Starts a finite auxiliary model at its sampled world origin.
    Model {
        /// Definition-owned destination within the invocation's recipient branch.
        slot: ModelSlot,
        /// Catalog-owned package retained by the auxiliary controller.
        model: Arc<ModelAssets>,
        /// Birth-captured stream, lifetime and Bevy world placement.
        playback: AuxiliaryPlayback,
        /// Birth-bound recipient occurrence; absence selects global scope.
        recipient: Option<usize>,
    },
    /// Cancels the current auxiliary hierarchy in a slot.
    RemoveModel {
        /// Definition-owned destination within the invocation's recipient branch.
        slot: ModelSlot,
        /// Cursor-bound recipient occurrence; absence selects global scope.
        recipient: Option<usize>,
    },
    /// Starts a finite force controller with bound position and phase inputs.
    Field {
        /// Definition-owned slot, lifetime and ordered phases.
        recipe: FieldRecipe,
        /// Birth-bound source followed during spatial phases.
        source: Option<PositionBinding>,
        /// Birth-resolved center and forces in Bevy world axes.
        sample: FieldSample,
        /// Birth-bound recipient occurrence; absence selects global scope.
        recipient: Option<usize>,
    },
    /// Rebinds a live field without replacing its existing followers.
    FieldSource {
        /// Definition-owned field slot with recipient-local precedence.
        slot: FieldSlot,
        /// Birth-bound live actor point followed on subsequent field updates.
        source: PositionBinding,
        /// Cursor-bound recipient occurrence; absence selects global scope.
        recipient: Option<usize>,
    },
    /// Starts a finite trail with bound sources and its first section.
    Trail {
        /// Definition-owned history bounds and display profile.
        recipe: TrailRecipe,
        /// Birth-bound fixed captures, actor points or visual paths.
        input: TrailInput,
        /// Birth-captured edges in Bevy world units; centerlines duplicate their center.
        initial: [Vec3; 2],
    },
    /// Starts a quad trail with bound anchors, texture and birth sample.
    QuadTrail(
        /// Birth-bound recipe, anchors, sample and texture.
        QuadTrailBirth,
    ),
    /// Starts a finite line pool with a bound origin.
    Lines {
        /// Behavior-owned segments, width, blend and depth policy.
        recipe: LineRecipe,
        /// Birth-bound world origin or camera-relative space.
        origin: LineOrigin,
    },
    /// Starts a shard pool with its draw-zero faces.
    Shards(
        /// Birth-bound faces, surfaces, path and image.
        ShardBirth,
    ),
    /// Adds a screen color on each battle frame from a finite list.
    ScreenColors(
        /// Definition-owned normalized display RGB, one per battle frame.
        Arc<[Vec3]>,
    ),
    /// Hides the stage behind a black backdrop until scene teardown.
    StageBlackout,
    /// Starts or restarts the scene's persistent white screen overlay.
    ScreenWhiteout(
        /// Definition-owned rise duration in battle frames.
        NonZeroU8,
    ),
    /// Changes the music volume.
    MusicVolume {
        /// Definition-owned duration in 60 Hz sound driver ticks.
        ticks: u16,
        /// Definition-owned target volume in sound driver units.
        target: u16,
    },
    /// Starts a finite polygon pool with a bound origin.
    Polygons {
        /// Behavior-owned polygons, blend and depth policy.
        recipe: PolygonRecipe,
        /// Birth-bound world origin or camera-local space.
        origin: PolygonOrigin,
    },
    /// Starts a finite screen layer with its bound anchor and texture.
    ScreenLayer(
        /// Birth-bound recipe, anchor and texture.
        ScreenLayerBirth,
    ),
    /// Starts a finite screen point pool at a sampled anchor.
    Points {
        /// Behavior-owned points, shape, blend, motion and retirement.
        recipe: PointRecipe,
        /// Birth-sampled anchor position in Bevy world units.
        origin: Vec3,
        /// Birth-sampled unit rotation from anchor axes to Bevy world axes.
        rotation: Quat,
        /// Birth-bound recipient occurrence that selects recipient-local field slots.
        recipient: Option<usize>,
        /// Birth-resolved captured image for a textured pool.
        image: Option<Handle<Image>>,
    },
    /// Starts a finite additive camera offset and view rotation track.
    Camera(
        /// Definition-owned world-space offsets, rotations and duration ready for camera presentation.
        CameraRecipe,
    ),
    /// Starts a finite focal-length track.
    Focal(
        /// Definition-owned focal endpoints and duration ready for camera presentation.
        FocalRecipe,
    ),
    /// Starts a finite view pan track.
    Pan(
        /// Definition-owned scene rotations ready for camera presentation.
        PanRecipe,
    ),
    /// Starts a common impact table row under the invocation.
    Impact {
        /// Definition-owned table row in `0x00..=0x47`.
        visual: u8,
        /// Birth-sampled anchor, negative actor extent and row multiplier.
        placement: Billboard,
    },
    /// Starts a ground flash emitter for each captured actor.
    GroundFlash(
        /// Birth-captured actors and their dimensionless X/Y placement scales.
        Vec<(Entity, Vec2)>,
    ),
    /// Starts a gun-fire emitter at a model point of a captured actor.
    Gunfire {
        /// Birth-resolved actor.
        actor: Entity,
        /// Definition-owned model point index.
        point: usize,
        /// Definition-owned flash offset in native battle units.
        offset: i16,
        /// Definition-owned first eligible emitter age in battle frames.
        start: u8,
        /// Definition-owned emission length and debris choice.
        window: GunfireWindow,
    },
    /// Draws the `SEFFECT1` flash sprite at a fixed point.
    Spark {
        /// Birth-sampled position in Bevy world units.
        anchor: Vec3,
        /// Definition-owned dimensionless camera-plane X/Y scale.
        scale: Vec2,
    },
    /// Commits captured placement without creating presentation entities.
    Capture,
    /// Transfers a bound occurrence to the action's presentation queue.
    Reveal {
        /// Action-owned scope receiving the accepted presentation cue.
        scope: Entity,
        /// Bound occurrence and source identity retained until delivery.
        reveal: PendingReveal,
    },
    /// Starts a finite mesh clip with captured world placement.
    Mesh {
        /// Definition-owned samples and asset identity retained for this birth.
        samples: Arc<[MeshSample]>,
        /// Catalog-owned geometry and material templates resolved before submission.
        parts: Arc<[MeshPart]>,
        /// Birth-captured position in Bevy world units.
        anchor: Vec3,
        /// Birth-bound endpoints whose fixed updates follow actor publication.
        placement: Option<MeshPlacement>,
        /// Definition-owned alternate image and ages; absence keeps the birth material.
        alternate: Option<MeshAlternateBinding>,
        /// Predecessor's last pose relative to `anchor`, shown before the first sample.
        lead: Option<MeshSample>,
        /// Definition-owned view scaling of the clip; absence keeps the authored size.
        cover: Option<ViewCover>,
    },
    /// Starts sprite sequences with optional particle motion.
    Sprites {
        /// Prepared births in authored order, bounded by the tick work budget.
        sprites: Vec<PreparedSprite>,
        /// Birth-bound recipient context used to resolve particle field slots.
        recipient: Option<usize>,
    },
    /// Queues a sound under the invocation's cancellation scope.
    Sound {
        /// Cue-captured sound identifier and stereo position source.
        request: SoundRequest,
    },
    /// Ends the playback of a sound channel.
    StopSound(
        /// Definition-owned sound channel.
        SoundChannel,
    ),
}

/// Resolves an emitted step after fixed actor publication without creating entities.
///
/// `sampler` must select the step's recipient branch. Operations that capture
/// slots write `saved`; later steps of the batch read those writes.
pub(super) fn prepare(
    step: EffectStep,
    inputs: &BatchInputs,
    sampler: &AnchorSampler,
    saved: &mut CapturedAnchors,
    random: &mut SmallRng,
) -> Result<PreparedOperation> {
    let EffectStep {
        operation,
        site,
        emission,
        detached: _,
    } = step;
    let birth_index = emission.birth_index;
    let bindings = inputs.bindings;
    let result = (|| -> Result<_> {
        Ok(match &operation {
            EffectOperation::CaptureFrame(recipe) => {
                frame::prepare(recipe, sampler, saved, random)?
            }
            EffectOperation::CaptureAnchor { slot, anchor } => {
                let captured = sampler.sample(anchor, saved, random)?;
                saved.anchors.insert((sampler.recipient, *slot), captured);
                PreparedOperation::Capture
            }
            EffectOperation::ShareAnchor { slot, anchor } => {
                let captured = sampler.sample(anchor, saved, random)?;
                // Later operations of this batch read the new value; the scene receives it after the batch binds.
                saved.published.push((*slot, captured));
                PreparedOperation::Capture
            }
            EffectOperation::ShareFlags { set, clear } => {
                // Later operations of this batch read the new word; the scene receives it after the batch binds.
                saved.flags = (saved.flags & !clear) | set;
                saved.flags_written = true;
                PreparedOperation::Capture
            }
            EffectOperation::CapturePath {
                slot,
                origin,
                offsets,
            } => {
                let (origin, _) = sampler.sample(origin, saved, random)?;
                let path = offsets
                    .iter()
                    .map(|offset| origin.anchor + *offset)
                    .collect::<Vec<_>>();
                saved.paths.insert((sampler.recipient, *slot), path.into());
                PreparedOperation::Capture
            }
            EffectOperation::CaptureLightning {
                slot,
                branch,
                ticks,
            } => {
                let point = inputs
                    .graphs
                    .iter()
                    .find(|(_, parent)| parent.parent() == inputs.owner)
                    .map(|(graph, _)| graph)
                    .context("lightning graph is absent")?
                    .tip(*branch)
                    .context("lightning branch births no tip sprite")?;
                ensure!(point.is_finite(), "lightning endpoint is non-finite");
                saved.paths.insert(
                    (sampler.recipient, *slot),
                    vec![point; usize::from(*ticks)].into(),
                );
                PreparedOperation::Capture
            }
            EffectOperation::CaptureImage(recipe) => {
                capture::prepare(recipe, sampler, saved, random, inputs)?
            }
            EffectOperation::Lightning(recipe) => {
                lightning::prepare(recipe, sampler, saved, random, bindings)?
            }
            EffectOperation::ArenaFade { recipe, target } => PreparedOperation::ArenaFade {
                recipe: recipe.clone(),
                target: match target {
                    ArenaTarget::Mix => FadeTarget::Mix,
                    ArenaTarget::Modulate => FadeTarget::Modulate,
                    ArenaTarget::Backdrop { extent, depth } => FadeTarget::Backdrop(Backdrop {
                        extent: extent.as_vec2(),
                        depth: *depth,
                    }),
                    ArenaTarget::HideMeshes(meshes) => FadeTarget::HideMeshes(meshes.clone()),
                },
            },
            EffectOperation::ActorFade { actors, fade } => {
                actors::fade(actors, fade, sampler, inputs.identities)?
            }
            EffectOperation::LeaseActors { kind, lease } => {
                actors::lease(kind, lease, sampler, inputs.identities)?
            }
            EffectOperation::GrowActors(recipe) => {
                actors::grow(recipe, sampler, inputs.identities)?
            }
            EffectOperation::ActorVisibility(visibility) => {
                actors::visibility(visibility, sampler, inputs.identities)?
            }
            EffectOperation::LiftActors(recipe) => {
                actors::lift(recipe, sampler, inputs.identities)?
            }
            EffectOperation::SuppressActors(recipe) => {
                actors::suppress(recipe, sampler, inputs.identities)?
            }
            EffectOperation::PlaceActors(recipe) => {
                actors::place(recipe, sampler, inputs.identities)?
            }
            EffectOperation::StageActors(recipe) => {
                actors::stage(recipe, sampler, saved, random, inputs)?
            }
            EffectOperation::ActorVisual(visual) => {
                actors::visual(visual, sampler, saved, random, inputs.identities)?
            }
            EffectOperation::ScreenMarker(recipe) => {
                screen::marker(recipe, sampler, saved, random, bindings)?
            }
            EffectOperation::ScreenLayer(recipe) => {
                screen::layer(recipe, sampler, saved, random, bindings)?
            }
            EffectOperation::ScreenOverlay(ramp) => PreparedOperation::ScreenOverlay(ramp.clone()),
            EffectOperation::ScreenWhiteout { updates } => {
                PreparedOperation::ScreenWhiteout(*updates)
            }
            EffectOperation::StageBlackout => PreparedOperation::StageBlackout,
            EffectOperation::ScreenColors(colors) => {
                PreparedOperation::ScreenColors(colors.clone())
            }
            EffectOperation::MusicVolume { ticks, target } => PreparedOperation::MusicVolume {
                ticks: *ticks,
                target: *target,
            },
            EffectOperation::FormationPose { index } => PreparedOperation::FormationPose(*index),
            EffectOperation::LockBattle(release) => match release {
                LockRelease::Ticks(ticks) => PreparedOperation::LockBattle {
                    timers: true,
                    ticks: *ticks,
                    drained: false,
                },
                LockRelease::Drained { tail } => PreparedOperation::LockBattle {
                    timers: true,
                    ticks: *tail,
                    drained: true,
                },
            },
            EffectOperation::LockSelection { ticks } => PreparedOperation::LockBattle {
                timers: false,
                ticks: *ticks,
                drained: false,
            },
            // Starting a branch operation removes the wrapper.
            EffectOperation::Detached(_) => bail!("effect operation is still wrapped as detached"),
            EffectOperation::Model(recipe) => {
                model::prepare(recipe, sampler, saved, random, bindings)?
            }
            EffectOperation::RemoveModel(slot) => model::remove(slot, sampler.recipient, saved)?,
            EffectOperation::Field(recipe) => field::prepare(recipe, sampler, saved, random)?,
            EffectOperation::FieldSource { slot, anchor } => {
                field::source(slot, anchor, sampler, saved, random)?
            }
            EffectOperation::Trail(recipe) => trail::prepare(recipe, sampler, saved, random)?,
            EffectOperation::QuadTrail(recipe) => {
                trail::prepare_quads(recipe, sampler, saved, random, bindings)?
            }
            EffectOperation::Lines(recipe) => line::prepare(recipe, sampler, saved, random)?,
            EffectOperation::Points(recipe) => {
                point::prepare(recipe, sampler, saved, random, inputs)?
            }
            EffectOperation::Shards(recipe) => {
                shard::prepare(recipe, bindings, inputs.identities, sampler.actors, random)?
            }
            EffectOperation::Polygons(recipe) => polygon::prepare(recipe, sampler, saved, random)?,
            EffectOperation::WordCamera(recipe) => {
                let recipe = recipe.clone();
                let (binding, origin) =
                    sampler.bind_position(&recipe.anchor, saved, random, recipe.ticks)?;
                // Birth-update attachments read the points published before this batch.
                let points = |target: &CameraAttachment| -> Result<Vec3> {
                    let entity = saved.live_model(sampler.recipient, &target.model)?;
                    let (model, ..) = sampler
                        .actors
                        .get(entity)
                        .context("camera attachment model is absent")?;
                    let point = model
                        .fixed_pose(&target.point)
                        .context("camera attachment point is not published")?
                        .translation();
                    ensure!(point.is_finite(), "camera attachment point is non-finite");
                    Ok(point)
                };
                PreparedOperation::WordCamera(WordCamera::new(
                    inputs.root,
                    Transform {
                        translation: origin,
                        rotation: anchors::orientation(&recipe.anchor, saved, sampler.recipient)?,
                        scale: Vec3::ONE,
                    },
                    recipe.follow.then_some(binding),
                    recipe,
                    sampler.recipient,
                    &points,
                )?)
            }
            EffectOperation::Camera(recipe) => PreparedOperation::Camera(recipe.clone()),
            EffectOperation::Focal(recipe) => PreparedOperation::Focal(*recipe),
            EffectOperation::Pan(recipe) => PreparedOperation::Pan(recipe.clone()),
            EffectOperation::Fragments(recipe) => {
                mesh::fragments::prepare(recipe, sampler, saved, random, inputs)?
            }
            EffectOperation::Mesh(recipe) => {
                mesh::clip::prepare(recipe, sampler, saved, random, birth_index, inputs)?
            }
            EffectOperation::RevealResult(_)
            | EffectOperation::RevealRecipient
            | EffectOperation::RetireRecipient
            | EffectOperation::ReleaseRecipient => {
                reveal::prepare(&operation, sampler, inputs.scopes)?
            }
            EffectOperation::Sprite(recipe) => {
                sprite::prepare(recipe, birth_index, site, sampler, saved, random, bindings)?
            }
            EffectOperation::ParticleBurst(recipe) => {
                sprite::check(&recipe.sprite, bindings)?;
                let mut sprites = particle::prepare(
                    recipe.clone(),
                    birth_index,
                    site,
                    sampler,
                    saved,
                    bindings,
                    random,
                    inputs.meshes,
                )?;
                if let Some(key) = &recipe.continuity {
                    ensure!(
                        sprites.len() <= 1,
                        "a keyed particle burst has more than one particle"
                    );
                    if let Some(sprite) = sprites.first_mut() {
                        if let Some(ContinuityPose::Sprite(placement)) =
                            saved.continued(sampler.recipient, key)
                        {
                            sprite.lead = Some(placement.clone());
                        }
                        saved.continuity.insert(
                            (sampler.recipient, *key),
                            ContinuityRecord {
                                shown: saved.age,
                                pose: ContinuityPose::Sprite(sprite.placement.clone()),
                            },
                        );
                    }
                }
                PreparedOperation::Sprites {
                    sprites,
                    recipient: sampler.recipient,
                }
            }
            EffectOperation::Sound { voice, recipe } => {
                sound::prepare(voice, recipe, sampler, saved, random)?
            }
            EffectOperation::StopSound(channel) => PreparedOperation::StopSound(*channel),
        })
    })();
    result.with_context(|| format!("effect operation failed at {site}"))
}
