//! Starts model-relative actor flashes after an unpaused fixed delay.
//!
//! Actor execution captures local position and sprite dimensions. Delay expiry
//! samples formation placement and rotates the local point into battle space.
//! The action scope owns the resulting sprite throughout its finite frame clock.

use crate::{
    actor::program::{ActorProgram, ProgramId},
    catalog::BATTLE_SCALE,
    effect::{
        common::FlashAssets,
        sprite::{Billboard, SpriteAnimation},
    },
    presentation::{
        action::{ActionPlayback, PlaybackFault},
        TransformSamples,
    },
    turn::clock::TimerHolds,
};
use lifestream_render::layer::SceneLayer;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::battle::ActorPresentation;
use log::error;

/// Retains a model-relative point until its actor flash can start.
#[derive(Component)]
pub(crate) struct DelayedActorFlash {
    /// Scheduling invocation identity authoritative until replacement or sprite birth.
    owner: ProgramId,
    /// Worker-owned delay in unpaused battle frames; observing zero starts the sprite.
    pub remaining: u8,
    /// Stream-supplied position in Bevy actor-local battle units, independent of actor scale.
    pub local: Vec3,
    /// Stream-supplied dimensionless camera-plane X/Y scale, retained throughout sprite playback.
    pub scale: Vec2,
    /// Stream-derived distance along the camera-to-anchor ray in Bevy battle world units.
    pub radial: f32,
}

/// Captures model-relative flash operands under the executing action scope.
///
/// Actor placement is sampled on delay expiry. Signed native coordinates convert
/// to Bevy axes and battle units; signed Q12 dimensions convert to scale factors.
pub(super) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    owner: &ProgramId,
    operation: &ActorPresentation,
) -> bool {
    let ActorPresentation::GroundSprite {
        x,
        y,
        z,
        delay,
        scale_x,
        scale_y,
    } = operation
    else {
        return false;
    };
    commands.spawn((
        DelayedActorFlash {
            owner: *owner,
            remaining: *delay,
            local: Vec3::new(f32::from(*x), -f32::from(*y), -f32::from(*z)) * BATTLE_SCALE,
            scale: Vec2::new(f32::from(*scale_x), f32::from(*scale_y)) / 4096.0,
            // Negation widens before the native arithmetic shift, preserving i16::MIN.
            radial: (-i32::from(*scale_x) >> 4) as f32 * BATTLE_SCALE,
        },
        ChildOf(scope),
    ));
    true
}

/// Expires actor flash delays after fixed placement publication in [`FixedUpdate`].
///
/// Visual pause and playback faults hold delay counting. Birth samples actor base
/// rotation and position, leaving the anchor fixed while the camera stays live.
/// Replaced invocations retire pending workers. Failures retain the worker and
/// fault its action before creating a sprite.
pub(crate) fn advance(
    mut commands: Commands,
    scopes: Query<(&ActionPlayback, &ChildOf)>,
    roots: Query<(&FlashAssets, Option<&TimerHolds>, Option<&PlaybackFault>)>,
    actors: Query<(&ActorProgram, &TransformSamples)>,
    mut workers: Query<(Entity, &mut DelayedActorFlash, &ChildOf)>,
) {
    for (entity, mut worker, parent) in &mut workers {
        let Ok((action, root)) = scopes.get(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        let prepared = (|| -> Result<_> {
            let (assets, holds, fault) = roots
                .get(root.parent())
                .context("actor flash assets are absent")?;
            let (program, pose) = actors
                .get(worker.owner.actor)
                .context("actor flash placement is absent")?;
            if program.id != worker.owner {
                commands.entity(entity).despawn();
                return Ok(());
            }
            if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
                return Ok(());
            }
            if worker.remaining != 0 {
                worker.remaining -= 1;
                return Ok(());
            }
            let anchor = pose.current.translation + pose.current.rotation * worker.local;
            ensure!(anchor.is_finite(), "actor flash anchor is non-finite");
            spawn_spark(
                &mut commands,
                root.parent(),
                parent.parent(),
                assets,
                anchor,
                worker.scale,
                worker.radial,
            )?;
            commands.entity(entity).despawn();
            Ok(())
        })();
        if let Err(failure) = prepared {
            let description = format!("delayed actor flash failed: {failure:#}");
            error!("{description}");
            commands.entity(root.parent()).insert(PlaybackFault {
                action: action.resolved.id,
                description,
            });
        }
    }
}

/// Spawns the eight-frame `SEFFECT1` flash sprite at a fixed world point.
///
/// `owner` receives the sprite as a child and holds it until the sprite clock
/// retires it. `scale` is the dimensionless camera-plane X/Y scale and `radial`
/// the signed distance along the camera-to-anchor ray, both in Bevy battle
/// units. An empty flash sequence returns an error before spawning.
pub(crate) fn spawn_spark(
    commands: &mut Commands,
    root: Entity,
    owner: Entity,
    assets: &FlashAssets,
    anchor: Vec3,
    scale: Vec2,
    radial: f32,
) -> Result<()> {
    let frame = assets
        .frames
        .first()
        .context("actor flash sequence is empty")?;
    commands.spawn((
        Mesh3d(frame.clone()),
        MeshMaterial3d(assets.material.clone()),
        SpriteAnimation {
            root,
            frames: assets.frames.clone(),
            frame: 0,
        },
        Billboard {
            anchor,
            offset: Vec3::ZERO,
            radial,
            roll: 0.0,
            scale,
        },
        Transform::default(),
        Visibility::default(),
        RenderLayers::layer(SceneLayer::Battle.id()),
        ChildOf(owner),
    ));
    Ok(())
}
