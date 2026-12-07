//! Emits expanding ground flashes from alternating actor model points.
//!
//! Actor execution or an effect invocation captures scale and ownership. Four
//! fixed emitter updates sample alternating attachment selectors, then leave
//! independent sprite tails under the owner: the action scope for actor
//! execution, the effect invocation for effects. Emission continues during
//! visual pause.

use crate::{
    actor::{
        program::{ActorProgram, ProgramId},
        ActorAttachments, ModelPoints,
    },
    catalog::BATTLE_SCALE,
    effect::{
        common::FlashAssets,
        runtime::result::EffectDetached,
        sprite::{Billboard, SpriteAnimation, SpriteGrowth},
    },
    presentation::{
        action::{ActionPlayback, PlaybackFault},
        fault::PresentationFault,
        TransformSamples,
    },
};
use lifestream_render::layer::SceneLayer;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::battle::ActorPresentation;
use log::{error, warn};

/// Selects the owner that started a ground flash emitter.
enum FlashOwner {
    /// Actor execution; replacing the actor invocation retires the emitter.
    Program(
        /// Scheduling invocation identity authoritative until replacement or scope teardown.
        ProgramId,
    ),
    /// An effect invocation, which is the emitter's parent and owns its sprites.
    Effect {
        /// Birth-selected combat actor whose attachments the emitter samples.
        actor: Entity,
        /// Scene root supplying the flash assets and pause state.
        root: Entity,
    },
}

/// Retains four attachment samples and the actor's captured sprite scale.
#[derive(Component)]
pub(crate) struct GroundFlashEmitter {
    /// Scheduling owner authoritative until replacement or owner teardown.
    owner: FlashOwner,
    /// Next zero-based 15 Hz emission age, within zero through three.
    pub age: u8,
    /// Scheduling-sampled dimensionless X/Y placement scale.
    pub scale: Vec2,
}

/// Selects the attachment sample consumed by an emitter update.
enum GroundSample {
    /// Retires an emitter whose actor invocation has been replaced.
    Replaced,
    /// Consumes an absent attachment without creating a sprite.
    Absent,
    /// Creates a sprite at the sampled ground position.
    Anchor {
        /// Actor-sampled Bevy battle world position with Y forced to zero.
        position: Vec3,
    },
}

/// Captures ground-flash scale during actor execution without changing actor pose.
///
/// The scope owns the emitter and its sprite tails. Placement scale must be finite.
pub(crate) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    owner: &ProgramId,
    operation: &ActorPresentation,
    pose: &TransformSamples,
) -> Result<bool> {
    if !matches!(operation, ActorPresentation::GroundFlash) {
        return Ok(false);
    }
    let scale = pose.current.scale.truncate();
    ensure!(scale.is_finite(), "ground-flash scale is non-finite");
    commands.spawn((
        GroundFlashEmitter {
            owner: FlashOwner::Program(*owner),
            age: 0,
            scale,
        },
        ChildOf(scope),
    ));
    Ok(true)
}

/// Starts a ground flash emitter for `actor` beneath an effect invocation.
///
/// `scale` is the actor's dimensionless X/Y placement scale captured at birth;
/// it must be finite. The invocation owns the emitter and its sprite tails, so
/// effect cancellation removes both.
pub(crate) fn start_for_effect(
    commands: &mut Commands,
    root: Entity,
    owner: Entity,
    actor: Entity,
    scale: Vec2,
) {
    commands.spawn((
        GroundFlashEmitter {
            owner: FlashOwner::Effect { actor, root },
            age: 0,
            scale,
        },
        ChildOf(owner),
    ));
}

/// Samples ground-flash anchors after model-point publication in [`FixedUpdate`].
///
/// Birth samples the first point. Four emitter updates alternate attachment slots
/// 11/12; an absent selector consumes the age without a sprite. Replaced actor
/// invocations retire their emitters. Dependency failures retain the emitter and
/// fault its action, or cancel its effect invocation.
pub(crate) fn advance(
    mut commands: Commands,
    scopes: Query<(&ActionPlayback, &ChildOf)>,
    roots: Query<(&FlashAssets, Option<&PlaybackFault>)>,
    actors: Query<(&ActorProgram, &ActorAttachments, &ModelPoints)>,
    mut emitters: Query<(Entity, &mut GroundFlashEmitter, &ChildOf)>,
) {
    for (entity, mut emitter, parent) in &mut emitters {
        let owner = parent.parent();
        // Actor execution reports failures to its action; effects report them to the invocation.
        let (actor, root, action) = match &emitter.owner {
            FlashOwner::Program(program) => {
                let Ok((action, root)) = scopes.get(owner) else {
                    commands.entity(entity).despawn();
                    continue;
                };
                (program.actor, root.parent(), Some(action))
            }
            FlashOwner::Effect { actor, root } => (*actor, *root, None),
        };
        let report = |commands: &mut Commands, description: String| {
            error!("{description}");
            match action {
                Some(action) => {
                    commands.entity(root).insert(PlaybackFault {
                        action: action.resolved.id,
                        description,
                    });
                }
                None => {
                    commands
                        .entity(owner)
                        .insert(PresentationFault { description });
                }
            }
        };
        let (assets, fault) = match roots.get(root) {
            Ok(values) => values,
            Err(failure) => {
                report(
                    &mut commands,
                    format!("actor ground-flash assets are absent: {failure:?}"),
                );
                continue;
            }
        };
        if fault.is_some() {
            continue;
        }
        let prepared = (|| -> Result<_> {
            let (program, attachments, points) = actors
                .get(actor)
                .context("ground-flash actor presentation is absent")?;
            if let FlashOwner::Program(owner) = &emitter.owner {
                if program.id != *owner {
                    return Ok(GroundSample::Replaced);
                }
            }
            let selector = attachments
                .selectors
                .get(11 + usize::from(emitter.age & 1))
                .context("ground-flash attachment slot is absent")?;
            let Some(index) = selector else {
                return Ok(GroundSample::Absent);
            };
            let fixed = points
                .fixed
                .as_ref()
                .context("ground-flash model points are absent")?;
            // Some enemy headers select a point past the hierarchy, where the original
            // reads stale data. That birth is skipped like a negative selector.
            let Some(point) = fixed.get(*index) else {
                warn!(
                    "Ground-flash model point {index} exceeds {} points; birth skipped",
                    fixed.len()
                );
                return Ok(GroundSample::Absent);
            };
            let mut anchor = point.translation();
            ensure!(anchor.is_finite(), "ground-flash anchor is non-finite");
            anchor.y = 0.0;
            ensure!(
                !assets.frames.is_empty(),
                "ground-flash sprite sequence is empty"
            );
            Ok(GroundSample::Anchor { position: anchor })
        })();
        match prepared {
            Ok(GroundSample::Replaced) => {
                commands.entity(entity).despawn();
            }
            Ok(sample) => {
                if let GroundSample::Anchor { position: anchor } = sample {
                    if let Some(frame) = assets.frames.first() {
                        commands.spawn((
                            Mesh3d(frame.clone()),
                            MeshMaterial3d(assets.material.clone()),
                            SpriteAnimation {
                                root,
                                frames: assets.frames.clone(),
                                frame: 0,
                            },
                            SpriteGrowth {
                                previous: emitter.scale,
                                current: emitter.scale,
                                step: emitter.scale / 8.0,
                            },
                            Billboard {
                                anchor,
                                // Native view Z subtracts captured Q12 scale/16; Bevy view Z reverses direction.
                                offset: Vec3::new(
                                    0.0,
                                    0.0,
                                    emitter.scale.y * (4096.0 / 16.0) * BATTLE_SCALE,
                                ),
                                radial: 0.0,
                                roll: 0.0,
                                scale: Vec2::ONE,
                            },
                            Transform::default(),
                            Visibility::default(),
                            RenderLayers::layer(SceneLayer::Battle.id()),
                            // The flash sprites run in the actor callback pool,
                            // so an effect owner does not hold its action for them.
                            EffectDetached,
                            ChildOf(owner),
                        ));
                    }
                }
                emitter.age = emitter.age.saturating_add(1);
                if emitter.age >= 4 {
                    commands.entity(entity).despawn();
                }
            }
            Err(failure) => {
                report(
                    &mut commands,
                    format!("actor ground flash failed: {failure:#}"),
                );
            }
        }
    }
}
