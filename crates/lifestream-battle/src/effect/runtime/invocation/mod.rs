//! Executes effect entries against captured placement and visual asset bindings.
//!
//! Entry owners resolve assets before starting an invocation beneath a visual
//! scope. Fixed execution emits meshes, sprites, sounds and result cues in operation order.
//! Construction checks every bound asset; operations check the bindings they
//! reference when they bind.
//! Root return releases execution state and retains the owner and presentation tails.
//! Scope removal cancels the hierarchy. Faults log, cancel children and retain a
//! terminal diagnostic for the caller.

mod anchors;

mod application;
mod batch;

/// Captured placement and actor bindings selected before invocation.
pub(crate) use anchors::{AnchorSample, CapturedAnchors, EffectPlacement, SharedAnchors};

use self::anchors::{ActorPoints, AnchorSampler, ModelBinding};
use super::{
    binding::{EffectInputs, EffectResults},
    completion::EffectReturned,
    deadline::EffectDeadline,
    result::EffectPrimaryDrained,
    EffectCursor,
};
use crate::{
    actor::{
        auxiliary, program::ActorProgram, ActorMotion, ModelAssets, MotionJoint, MotionPlayback,
        PointBindings,
    },
    arena::{fade::ArenaFade, motion::StageMotion, AuxiliaryStageParent, StageTracks},
    camera::{
        modifier::{focal::CameraFocal, pan::CameraPan, CameraModifier},
        scene::CameraRig,
    },
    catalog::BATTLE_SCALE,
    combatant::{ActorIdentity, ActorSource},
    effect::{
        asset::{joints::JointGeometry, script::EffectTexture},
        behavior::{EffectRecipient, EffectSource, LivingActor, TickInputs},
        capture::{CaptureBindings, CaptureInputs},
        common::{impacts::ImpactCatalog, FlashAssets},
        lightning, line, marker,
        mesh::{self, MeshPart},
        particle::{
            field::{FieldBindings, FieldFollower, ParticleField},
            ParticlePosition,
        },
        point, polygon,
        recipe::{
            EffectOperation, JointAssetId, MeshAssetId, ModelAssetId, SpriteAssetId, TextureAssetId,
        },
        schema::EffectDefinition,
        screen, screen_layer,
        sprite::{sequence, SpriteFrame, SpriteLead, SpriteModulation, ViewLocked},
        trail,
    },
    presentation::{
        action::{ActionPlayback, PlaybackFault},
        cue::ResultDelivery,
        fault::PresentationFault,
        flash, impact, sound,
    },
    shadow::ShadowShape,
    status::transitions::PendingDeath,
    turn::clock::TimerHolds,
};
use lifestream_render::model::ModelMaterial;

use anyhow::{anyhow, ensure, Context as ContextExt, Error, Result};
use bevy::prelude::*;
use log::{error, warn};
use rand::{rngs::SmallRng, SeedableRng};
use std::{array, collections::BTreeMap, mem, panic::Location, sync::Arc};

/// Resolves definition-local visual assets to catalog-owned geometry and materials.
pub(crate) struct EffectBindings {
    /// Catalog-owned standalone images and pixel dimensions keyed by texture identity.
    pub textures: BTreeMap<TextureAssetId, EffectTexture>,
    /// Catalog-owned frames keyed by bank and palette, in 15 Hz display order.
    pub frames: BTreeMap<(SpriteAssetId, u8), Arc<[SpriteFrame]>>,
    /// Catalog-owned static mesh parts keyed by definition-local identity.
    pub meshes: BTreeMap<MeshAssetId, Arc<[MeshPart]>>,
    /// Catalog-owned auxiliary packages keyed by definition-local identity.
    pub models: BTreeMap<ModelAssetId, Arc<ModelAssets>>,
    /// Catalog-owned jointed geometry keyed by definition-local identity.
    pub joints: BTreeMap<JointAssetId, Arc<JointGeometry>>,
}

/// Pairs effect entries with the bound assets they use.
///
/// Construction checks immutable asset bounds once. Scene catalogs and
/// inspection retain this pair; invocations borrow its entries and asset handles.
#[derive(Clone)]
pub(crate) struct Effect {
    /// Effect-owned entries checked against its assets; callers must preserve this pairing.
    pub(crate) definition: Arc<EffectDefinition>,
    /// Immutable geometry and materials that satisfy every entry.
    bindings: Arc<EffectBindings>,
}

impl Effect {
    /// Checks immutable asset requirements before publishing the effect.
    pub fn new(definition: Arc<EffectDefinition>, bindings: Arc<EffectBindings>) -> Result<Self> {
        check(&definition, &bindings)?;
        Ok(Self {
            definition,
            bindings,
        })
    }
}

/// Identifies the authored bank and palette of a spawned sprite sequence.
///
/// [`advance`] inserts this at birth. Inspection consumes it until sequence
/// retirement or owner cancellation; frame selection preserves the identity.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Component, Clone)]
pub(crate) struct SpriteOrigin {
    /// Definition-owned sprite bank selected by this birth.
    pub asset: SpriteAssetId,
    /// Definition-owned palette binding retained throughout sequence playback.
    pub palette: u8,
    /// Behavior source line that started the birth.
    pub site: &'static Location<'static>,
    /// Executor-captured actor point or invocation placement retained until retirement.
    pub anchor: AnchorSample,
}

/// Retains the visual bindings and randomness of an effect invocation.
///
/// Entry owners create this component with an [`EffectCursor`] that owns the
/// entry's flow. Fixed execution holds during scene pause or pending action
/// cancellation and removes it after root return or execution failure. Emitted
/// sequences and sound voices belong to its entity and retain their own clocks. The entity
/// remains authoritative for [`EffectReturned`] until its caller removes it.
#[derive(Component)]
pub(crate) struct EffectInvocation {
    /// Scene root supplying pause and playback-fault state until root return.
    root: Entity,
    /// Catalog-owned bank and palette bindings checked before invocation birth.
    bindings: Arc<EffectBindings>,
    /// Invocation-owned visual generator consumed only by eligible fixed births.
    random: SmallRng,
    /// Living targets of the effect start, captured on the first executed tick.
    living: Option<Vec<LivingActor>>,
}

/// Marks an invocation that released its action's continuation hold.
///
/// [`advance`] inserts this after the batch of the tick that reports
/// [`Flow::Release`](crate::effect::behavior::Flow::Release) or root return.
/// [`super::result::hold`] stops counting the invocation as a running root,
/// later births become [`super::result::EffectDetached`] parts, and
/// [`super::result::abort`] no longer cancels the action for its faults.
/// The marker stays until owner removal.
#[derive(Component)]
pub(crate) struct EffectReleased;

/// Marks an aborted effect whose execution and presentation children have been cancelled.
///
/// [`advance`] logs the failure and inserts this after removing execution state.
/// Callers treat it as terminal when waiting for completion and retain the
/// diagnostic until owner removal. It never holds an invocation's flow.
#[derive(Component)]
pub(crate) struct EffectFault {
    /// Executor-produced terminal diagnostic retained until owner removal.
    pub description: String,
}

/// Binds live inputs and creates an invocation before its birth update.
///
/// Placement uses captured world position and camera-local offsets;
/// X/Y scale also transforms authored offsets. Call after sequence clocks advance
/// and before this tick's [`advance`] so emitted sprites display frame zero.
/// [`EffectInputs::Action`] binds every required result slot and retains source
/// authority; its running root holds action continuation until return. The
/// owner receives an [`EffectDeadline`] that bounds its lifetime.
pub(crate) fn spawn(
    commands: &mut Commands,
    root: Entity,
    scope: Entity,
    effect: &Effect,
    entry: &str,
    inputs: EffectInputs,
) -> Result<Entity> {
    let (placement, results) = match inputs {
        EffectInputs::Visual { placement } => (placement, None),
        EffectInputs::Action { placement, results } => (placement, Some(results)),
    };
    let captured = &placement.captured;
    ensure!(
        captured.anchor.is_finite()
            && captured.offset.is_finite()
            && captured.radial.is_finite()
            && captured.roll.is_finite()
            && captured.scale.is_finite(),
        "effect invocation placement is non-finite"
    );
    let cursor = EffectCursor::new(effect.definition.entry(entry)?);
    let owner = commands
        .spawn((
            EffectInvocation {
                root,
                bindings: effect.bindings.clone(),
                // Seeding from the placement fixes the effect's visual sequence, so inspector
                // captures repeat and combat draws stay independent of presentation.
                random: SmallRng::seed_from_u64(placement.seed),
                living: None,
            },
            placement,
            CapturedAnchors::default(),
            FieldBindings::default(),
            CaptureBindings::default(),
            cursor,
            EffectDeadline {
                root,
                label: format!("{} entry {entry}", effect.definition.name),
                age: 0,
                settled: None,
            },
            Transform::default(),
            Visibility::Inherited,
            ChildOf(scope),
        ))
        .id();
    if let Some(bindings) = results {
        commands
            .entity(owner)
            .insert(EffectResults { scope, bindings });
    }
    Ok(owner)
}

/// Checks every bound asset before publishing the effect.
///
/// Textures require nonzero dimensions, sprite banks 1..=4096 frames with at
/// most 64 parts per frame, and static meshes 1..=64 material-bound parts.
fn check(definition: &EffectDefinition, bindings: &EffectBindings) -> Result<()> {
    for (asset, texture) in &bindings.textures {
        ensure!(
            texture.size.x > 0 && texture.size.y > 0,
            "effect {} texture {} dimensions are empty",
            definition.name,
            asset.0
        );
    }
    for (asset, parts) in &bindings.meshes {
        ensure!(
            !parts.is_empty() && parts.len() <= 64,
            "effect {} mesh {} requires 1..=64 parts",
            definition.name,
            asset.0
        );
    }
    for ((asset, palette), frames) in &bindings.frames {
        ensure!(
            !frames.is_empty() && frames.len() <= 4096,
            "effect {} sprite bank {} palette {palette} requires 1..=4096 frames",
            definition.name,
            asset.0
        );
        ensure!(
            frames.iter().all(|frame| frame.parts.len() <= 64),
            "effect {} sprite bank {} palette {palette} exceeds 64 parts per frame",
            definition.name,
            asset.0
        );
    }
    Ok(())
}

/// Executes invocation batches after actor publication in [`FixedUpdate`].
///
/// Birth executes age zero. Pause and pending scene cancellation hold flow.
/// Asset and occurrence lookup finish before submitting the batch. Accepted
/// result cues retain action-owned delivery and duplicate suppression. Root return retires the
/// execution state while emitted sequences continue under the retained owner.
/// Failure logs and cancels execution and all emitted children; the owner retains
/// [`EffectFault`] so completion consumers can distinguish abortion from return.
/// Each batch reads the scene's [`SharedAnchors`] and control word as they
/// stand after earlier invocations of this pass; the shares of an accepted
/// batch update them before the next invocation runs. Faulted batches share nothing.
/// Actor placement samples, the formation list and stage phases are sampled
/// once per pass, because actors and stage tracks do not change during it.
pub(crate) fn advance(
    mut output: application::EffectOutput,
    mut roots: Query<(
        Option<&TimerHolds>,
        Option<&PlaybackFault>,
        Option<&mut SharedAnchors>,
        Has<AuxiliaryStageParent>,
        Option<&StageTracks>,
    )>,
    tracks: Query<&StageMotion>,
    actors: ActorPoints,
    shadows: Query<&ShadowShape>,
    programs: Query<&ActorProgram>,
    dying: Query<(), With<PendingDeath>>,
    identities: Query<(Entity, &'static ActorIdentity)>,
    rigs: Query<&CameraRig>,
    motions: Res<Assets<ActorMotion>>,
    bindings: Query<&PointBindings>,
    joints: Query<&MotionJoint>,
    players: Query<&MotionPlayback>,
    mut invocations: Query<(
        Entity,
        &mut EffectInvocation,
        &EffectPlacement,
        &mut EffectCursor,
        Option<&EffectResults>,
        Option<&mut CapturedAnchors>,
        &mut FieldBindings,
        Option<&EffectDeadline>,
        Has<EffectPrimaryDrained>,
    )>,
) {
    // Scene roots that receive their first shares in this pass, before their component inserts.
    let mut first_shares: BTreeMap<Entity, SharedAnchors> = BTreeMap::new();
    let no_shares = BTreeMap::new();
    // Placement samples by actor entity; absent entries have no checked attachment.
    let mut samples: BTreeMap<Entity, Option<EffectRecipient>> = BTreeMap::new();
    let mut formation: Option<Vec<EffectRecipient>> = None;
    let mut stage_angles: BTreeMap<Entity, Vec<Option<i16>>> = BTreeMap::new();
    for (
        entity,
        mut invocation,
        placement,
        mut cursor,
        results,
        mut captures,
        mut fields,
        deadline,
        drained,
    ) in &mut invocations
    {
        let Ok((holds, scene_fault, mut shared, auxiliary_on_stage, stage_tracks)) =
            roots.get_mut(invocation.root)
        else {
            output.commands.entity(entity).despawn();
            continue;
        };
        if scene_fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        let invocation = &mut *invocation;
        let root = invocation.root;
        let released = cursor.released();
        let batch = (|| -> Result<_> {
            // Failure cancels the invocation, so captured state needs no rollback copy.
            let saved = captures
                .as_deref_mut()
                .context("effect captured anchor storage is absent")?;
            saved.published.clear();
            saved.flags = match (&shared, first_shares.get(&root)) {
                (Some(shared), _) => shared.flags,
                (None, Some(pending)) => pending.flags,
                (None, None) => 0,
            };
            saved.flags_written = false;
            let (dice, follow_up, outcomes) = if let Some(results) = results {
                let (playback, _) = output
                    .scopes
                    .get(results.scope)
                    .context("effect action scope is absent")?;
                ensure!(
                    playback.source == results.bindings.source,
                    "effect source belongs to another action"
                );
                // A released effect lets the acting actor start its next action.
                // A source that dies from its own action, such as Death
                // Sentence, starts its death program while the effect plays on.
                ensure!(
                    released
                        || dying.contains(results.bindings.source.actor)
                        || programs
                            .get(results.bindings.source.actor)
                            .is_ok_and(|program| program.id == results.bindings.source),
                    "effect source invocation was replaced"
                );
                let outcome = playback.resolved.outcome.as_ref();
                (
                    outcome.map_or(&[][..], |result| result.dice.as_slice()),
                    outcome
                        .ok()
                        .and_then(|result| result.follow_up.as_ref())
                        .is_some_and(|follow_up| !follow_up.targets.is_empty()),
                    match outcome {
                        Ok(result) => results.bindings.outcomes(result)?,
                        Err(_) => Vec::new(),
                    },
                )
            } else {
                (&[][..], false, Vec::new())
            };
            saved.age = cursor.age;
            saved.camera = rigs
                .get(root)
                .ok()
                .and_then(|rig| rig.pose.transform().ok());
            let origin = results.map(|results| results.bindings.origin);
            let source = origin.and_then(|origin| {
                let (points, extent, attachments, pose) = actors.get(origin).ok()?;
                let point = attachments?.selectors.first()?.as_ref()?;
                let published = points.fixed.as_ref()?;
                let selectors = &attachments?.selectors;
                Some((
                    EffectSource {
                        position: published.get(*point)?.translation(),
                        placement: pose.current.translation,
                        rotation: pose.current.rotation,
                        attachments: array::from_fn(|index| {
                            selectors
                                .get(index)
                                .cloned()
                                .flatten()
                                .and_then(|point| published.get(point))
                                .map(|point| point.translation())
                        }),
                        extent: extent.map_or(0.0, |extent| extent.distance),
                    },
                    published.as_slice(),
                ))
            });
            let (source, source_frames) = match source {
                Some((source, frames)) => (Some(source), frames),
                None => (None, &[][..]),
            };
            // Joint angles resolve only when a behavior reads them.
            let source_angles = |index: usize| -> Option<IVec3> {
                let origin = origin?;
                let (_, _, attachments, _) = actors.get(origin).ok()?;
                let point = attachments?.selectors.get(index).cloned().flatten()?;
                let binding = bindings.get(origin).ok()?;
                let joint = joints.get(binding.joints.get(point)?.entity).ok()?;
                let player = players.get(joint.player).ok()?;
                motions
                    .get(joint.track.as_ref().unwrap_or(&player.motion))?
                    .frames
                    .get(player.frame)?
                    .angles
                    .get(joint.index)
                    .cloned()
            };
            let mut sample = |actor: &Entity| {
                samples
                    .entry(*actor)
                    .or_insert_with(|| sample_actor(*actor, &actors, &shadows, &identities))
                    .clone()
            };
            let recipient_points = results.map_or_else(Vec::new, |results| {
                results
                    .bindings
                    .recipients
                    .iter()
                    .map(&mut sample)
                    .collect()
            });
            let actor_points = placement.actors.iter().map(&mut sample).collect();
            let formation = formation.get_or_insert_with(|| {
                let mut formation: Vec<EffectRecipient> = identities
                    .iter()
                    .filter_map(|(entity, _)| sample(&entity))
                    .collect();
                formation.sort_by_key(|actor| actor.identity);
                formation
            });
            // The living targets of the effect start do not change while it runs.
            let living = invocation.living.get_or_insert_with(|| {
                results.map_or_else(Vec::new, |results| {
                    results
                        .bindings
                        .living
                        .iter()
                        .map(|actor| LivingActor {
                            party: identities.get(*actor).is_ok_and(|(_, identity)| {
                                matches!(identity.source, ActorSource::Party { .. })
                            }),
                            recipient: results
                                .bindings
                                .recipients
                                .iter()
                                .position(|recipient| recipient == actor),
                        })
                        .collect()
                })
            });
            let stage_angles = stage_angles.entry(root).or_insert_with(|| {
                stage_tracks.map_or_else(Vec::new, |stage_tracks| {
                    stage_tracks
                        .0
                        .iter()
                        .map(|track| tracks.get(*track).ok().and_then(StageMotion::angle))
                        .collect()
                })
            });
            let steps = cursor.advance(
                TickInputs {
                    recipients: results.map_or(0, |results| results.bindings.recipients.len()),
                    outcomes,
                    source_only: results.is_some_and(|results| {
                        results
                            .bindings
                            .recipients
                            .iter()
                            .all(|recipient| *recipient == results.bindings.origin)
                    }),
                    follow_up,
                    actor_points,
                    formation,
                    dice,
                    origin: placement.captured.anchor,
                    source_angles: source
                        .is_some()
                        .then_some(&source_angles as &dyn Fn(usize) -> Option<IVec3>),
                    source,
                    source_frames,
                    recipient_points,
                    living,
                    camera: rigs.get(root).ok().map(|rig| &rig.pose),
                    auxiliary_on_stage,
                    stage_angles,
                    shared_flags: saved.flags,
                    drained,
                },
                &mut invocation.random,
            )?;
            ensure!(
                !released
                    || !steps.iter().any(|step| {
                        matches!(
                            step.operation,
                            EffectOperation::RevealResult(_)
                                | EffectOperation::RevealRecipient
                                | EffectOperation::RetireRecipient
                                | EffectOperation::ReleaseRecipient
                        )
                    }),
                "effect reveals a result after releasing its action"
            );
            let inputs = batch::BatchInputs {
                bindings: &invocation.bindings,
                identities: &identities,
                scopes: &output.scopes,
                capture_inputs: &output.capture_inputs,
                graphs: &output.graphs,
                root,
                owner: entity,
                meshes: &output.meshes,
                materials: &output.materials,
            };
            let shared = match (&shared, first_shares.get(&root)) {
                (Some(shared), _) => &shared.slots,
                (None, Some(pending)) => &pending.slots,
                (None, None) => &no_shares,
            };
            steps
                .into_iter()
                .map(|step| {
                    // Parts that start after the release do not hold the action.
                    let detached = step.detached || released;
                    let sampler = AnchorSampler {
                        placement,
                        actors: &actors,
                        recipient: step.emission.recipient,
                        results,
                        shared,
                    };
                    let prepared =
                        batch::prepare(step, &inputs, &sampler, saved, &mut invocation.random)?;
                    Ok((detached, prepared))
                })
                .collect::<Result<Vec<_>>>()
        })();
        for wait in mem::take(&mut cursor.expired_waits) {
            warn!(
                "Battle effect {} stopped waiting for {wait} after its timeout",
                deadline.map_or("without a deadline", |deadline| deadline.label.as_str())
            );
        }
        let batch = match batch {
            Ok(batch) => batch,
            Err(error) => {
                abort(&mut output.commands, entity, error);
                continue;
            }
        };
        let accepted = output.apply(batch, root, entity, captures.as_deref_mut(), &mut fields);
        let (published, flags) = captures
            .as_deref_mut()
            .map(|saved| {
                let flags = saved.flags_written.then_some(saved.flags);
                (mem::take(&mut saved.published), flags)
            })
            .unwrap_or_default();
        if accepted && (!published.is_empty() || flags.is_some()) {
            match shared.as_deref_mut() {
                Some(shared) => {
                    shared.slots.extend(published);
                    if let Some(flags) = flags {
                        shared.flags = flags;
                    }
                }
                None => {
                    let pending = first_shares.entry(root).or_default();
                    pending.slots.extend(published);
                    if let Some(flags) = flags {
                        pending.flags = flags;
                    }
                    output.commands.entity(root).insert(pending.clone());
                }
            }
        }
        if accepted && cursor.released() && !released {
            output.commands.entity(entity).insert(EffectReleased);
        }
        if accepted && cursor.finished() {
            output
                .commands
                .entity(entity)
                .remove::<(EffectInvocation, EffectCursor)>()
                .insert(EffectReturned);
        }
    }
}

/// Cancels child presentation failures before effect execution and display publication.
///
/// Returned effects retain presentation ownership, so child faults also cancel
/// their remaining tails. Owner teardown releases staging in this fixed update.
pub(crate) fn abort_children(
    mut commands: Commands,
    owners: Query<(Entity, &PresentationFault), With<EffectPlacement>>,
) {
    for (entity, fault) in &owners {
        abort(&mut commands, entity, anyhow!("{}", fault.description));
    }
}

/// Samples an actor's placement for behaviors during a fixed pass.
///
/// Actors without a checked first attachment or without a formation source,
/// such as the development viewer's preview models, supply no placement.
fn sample_actor(
    actor: Entity,
    actors: &ActorPoints,
    shadows: &Query<&ShadowShape>,
    identities: &Query<(Entity, &ActorIdentity)>,
) -> Option<EffectRecipient> {
    let (points, extent, attachments, pose) = actors.get(actor).ok()?;
    let point = attachments?.selectors.first()?.as_ref()?;
    let published = points.fixed.as_ref()?;
    let selectors = &attachments?.selectors;
    let attachments = array::from_fn(|index| {
        selectors
            .get(index)
            .cloned()
            .flatten()
            .and_then(|point| published.get(point))
            .map(|point| point.translation())
    });
    let scaled_extent = match extent {
        Some(extent) => extent.world_distance(points).ok()?,
        None => 0.0,
    };
    Some(EffectRecipient {
        attachments,
        points: published.len(),
        position: published.get(*point)?.translation(),
        placement: pose.current.translation,
        rotation: pose.current.rotation,
        extent: extent.map_or(0.0, |extent| extent.distance),
        scaled_extent,
        shadow: shadows.get(actor).map_or(Vec2::ZERO, |shadow| shadow.scale),
        heights: published.iter().fold(
            Vec2::new(f32::INFINITY, f32::NEG_INFINITY),
            |heights, point| {
                let y = point.translation().y;
                Vec2::new(heights.x.min(y), heights.y.max(y))
            },
        ),
        identity: identities
            .get(actor)
            .ok()
            .and_then(|(_, identity)| identity.source.original_index())?,
    })
}

/// Logs a failure and cancels the owner's execution and child hierarchy.
fn abort(commands: &mut Commands, entity: Entity, failure: Error) {
    let description = format!("{failure:#}");
    error!("Battle effect aborted: {description}");
    commands
        .entity(entity)
        .despawn_children()
        .remove::<(
            EffectInvocation,
            EffectCursor,
            EffectReturned,
            PresentationFault,
            CaptureBindings,
        )>()
        .insert(EffectFault { description });
}
