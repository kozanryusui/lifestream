//! Changes actor tint and pose through finite disappearance workers.
//!
//! Requests select model- or instruction-owned disappearance behavior. Workers update actor tint
//! on the fixed clock, then apply mode-selected cleanup and hide the actor. Action
//! scopes own workers; actor tint stays authoritative until another owner changes it.

use super::{ActorShake, DisappearanceRequest, DisappearanceSelection};
use crate::{
    actor::{
        appearance::{
            ActorDisplay, ActorMotionOffset, ActorTint, DisappearanceMode, ModelAppearance,
            TintPass,
        },
        placement::ActorHome,
    },
    catalog::BATTLE_SCALE,
    presentation::{
        action::{ActionPlayback, PlaybackFault},
        sound::{SoundAnchor, SoundRequest, VoiceMode, VoiceSlot},
        TransformSamples,
    },
    turn::clock::TimerHolds,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use log::error;
use std::collections::BTreeSet;
use std::f32::consts::FRAC_PI_8;

/// Native animation Y steps indexed by the spin worker's remaining mutation count.
const SPIN_Y_STEPS: [i16; 15] = [
    0, -160, -160, -160, -150, -150, -150, -140, -140, -140, -130, -130, -120, -110, -100,
];

/// Selects the pose mutation and terminal restoration policy for a fade.
enum FadePose {
    /// Retains pose until cleanup restores formation position and scale.
    Reset,
    /// Expands X/Z and contracts Y until cleanup restores formation position and scale.
    Stretch,
    /// Raises and rotates the animation root, preserving its offsets at cleanup.
    Spin,
    /// Rotates animation-root Y, preserving its offset at cleanup.
    Turn,
    /// Collapses X and rotates base yaw, retaining the terminal pose.
    Flatten,
    /// Collapses Z and raises base position, retaining the terminal pose.
    Rise,
    /// Restores formation placement and forces terminal red and tint weight.
    Long,
}

/// Retains an actor's disappearance through its terminal display update.
///
/// [`spawn`] creates the worker; [`advance`] consumes its count until cleanup or scope teardown.
#[derive(Component)]
pub(crate) struct DisappearanceFade {
    /// Scene-owned actor whose tint and terminal placement this worker controls.
    pub actor: Entity,
    /// Worker-owned mutation count in battle frames; observing zero finishes on the next update.
    pub remaining: u8,
    /// Worker-owned normalized RGB and tint-weight increments per 15 Hz mutation.
    color_step: Vec4,
    /// Worker-owned pose behavior authoritative through cleanup.
    pose: FadePose,
}

/// Starts color, scale and animation-root disappearances after actor execution in [`FixedUpdate`].
///
/// Concurrent requests for an already fading actor are consumed without restarting
/// the worker. Inactive model modes consume setup without creating a finishing
/// worker. Long fades create an independently timed shake under the same scope.
pub(crate) fn spawn(
    mut commands: Commands,
    requests: Query<(Entity, &DisappearanceRequest, &ChildOf)>,
    scopes: Query<(&ActionPlayback, &ChildOf)>,
    faults: Query<&PlaybackFault>,
    workers: Query<&DisappearanceFade>,
    mut actors: Query<(&ModelAppearance, &mut ActorTint, &mut TransformSamples)>,
) {
    let mut active: BTreeSet<_> = workers.iter().map(|worker| worker.actor).collect();
    for (entity, request, parent) in &requests {
        let Ok((action, root)) = scopes.get(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        if faults.get(root.parent()).is_ok() {
            continue;
        }
        if active.contains(&request.actor) {
            commands.entity(entity).despawn();
            continue;
        }
        let prepared = (|| -> Result<_> {
            let (appearance, mut tint, mut pose) = actors
                .get_mut(request.actor)
                .context("disappearance actor presentation is absent")?;
            let (mode, sound) = match &request.selection {
                DisappearanceSelection::Model => (&appearance.disappearance, true),
                DisappearanceSelection::Explicit { mode, sound } => (mode, *sound),
                DisappearanceSelection::Ready => (&DisappearanceMode::Spin, true),
            };
            let (mut initial, remaining, mut color_step, behavior) = match mode {
                DisappearanceMode::Red
                | DisappearanceMode::Stretch
                | DisappearanceMode::Spin
                | DisappearanceMode::Turn => (
                    // Raw red 0xf8 and fade 0x800 give tint 248/255 and weight 128/255.
                    Vec4::new(248.0 / 255.0, 0.0, 0.0, 128.0 / 255.0),
                    14,
                    Vec4::new(-16.0, 0.0, 0.0, 8.0) / 255.0,
                    match mode {
                        DisappearanceMode::Stretch => FadePose::Stretch,
                        DisappearanceMode::Spin => FadePose::Spin,
                        DisappearanceMode::Turn => FadePose::Turn,
                        _ => FadePose::Reset,
                    },
                ),
                DisappearanceMode::Flatten | DisappearanceMode::Rise => (
                    Vec4::new(128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 0.0),
                    16,
                    Vec4::new(-8.0, -8.0, -8.0, 8.0) / 255.0,
                    if matches!(mode, DisappearanceMode::Flatten) {
                        FadePose::Flatten
                    } else {
                        FadePose::Rise
                    },
                ),
                DisappearanceMode::Inactive { .. } => {
                    pose.current.scale = Vec3::ONE;
                    return Ok(None);
                }
                DisappearanceMode::LongFade => (
                    Vec4::new(1.0, 0.0, 0.0, 128.0 / 255.0),
                    63,
                    Vec4::new(-4.0, 0.0, 0.0, 2.0) / 255.0,
                    FadePose::Long,
                ),
            };
            // The ready spin starts with red 0, and the spin decrements red only while nonzero.
            if matches!(request.selection, DisappearanceSelection::Ready) {
                initial.x = 0.0;
                color_step.x = 0.0;
            }
            tint.previous = initial;
            tint.current = initial;
            tint.pass = TintPass::Fade;
            pose.current.scale = Vec3::ONE;
            let origin_z = pose.current.translation.z;
            Ok(Some((remaining, color_step, behavior, sound, origin_z)))
        })();
        match prepared {
            Ok(prepared) => {
                if let Some((remaining, color_step, pose, sound, origin_z)) = prepared {
                    let long = matches!(pose, FadePose::Long);
                    if long {
                        commands.spawn((
                            ActorShake {
                                actor: request.actor,
                                origin_z,
                                remaining: 64,
                            },
                            ChildOf(parent.parent()),
                        ));
                    }
                    commands.spawn((
                        DisappearanceFade {
                            actor: request.actor,
                            remaining,
                            color_step,
                            pose,
                        },
                        ChildOf(parent.parent()),
                    ));
                    if sound {
                        commands.spawn((
                            SoundRequest {
                                anchor: SoundAnchor::Actor {
                                    actor: request.actor,
                                },
                                sound: if long { 0x1c0 } else { 0x16 },
                                mode: VoiceMode::Once,
                                // The fade sound plays on channel 3.
                                slot: VoiceSlot::Channel(SoundChannel::Channel3),
                            },
                            ChildOf(parent.parent()),
                        ));
                    }
                    active.insert(request.actor);
                }
                commands.entity(entity).despawn();
            }
            Err(failure) => {
                let description = format!("actor disappearance failed: {failure:#}");
                error!("{description}");
                commands.entity(root.parent()).insert(PlaybackFault {
                    action: action.resolved.id,
                    description,
                });
            }
        }
    }
}

/// Mutates actor fades and poses after disappearance spawning in [`FixedUpdate`].
///
/// The birth update performs the first mutation. The selected count precedes
/// cleanup on the update that observes zero. Battle pause and playback faults
/// hold the worker. Terminal visibility also hides the actor's
/// shadow when its later ground update consumes the actor's visibility.
pub(crate) fn advance(
    mut commands: Commands,
    scopes: Query<&ChildOf, With<ActionPlayback>>,
    faults: Query<&PlaybackFault>,
    holds: Query<&TimerHolds>,
    mut workers: Query<(Entity, &mut DisappearanceFade, &ChildOf)>,
    mut actors: Query<(
        &ActorHome,
        &mut TransformSamples,
        &mut ActorTint,
        &mut ActorDisplay,
        &mut ActorMotionOffset,
    )>,
) {
    for (entity, mut worker, parent) in &mut workers {
        let Ok(root) = scopes.get(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        // Battle pause holds every disappearance worker with the actor animation pool.
        if faults.get(root.parent()).is_ok()
            || holds.get(root.parent()).is_ok_and(|holds| holds.paused)
        {
            continue;
        }
        let Ok((home, mut pose, mut tint, mut display, mut offset)) = actors.get_mut(worker.actor)
        else {
            commands.entity(entity).despawn();
            continue;
        };
        if worker.remaining == 0 {
            if matches!(
                worker.pose,
                FadePose::Reset
                    | FadePose::Stretch
                    | FadePose::Spin
                    | FadePose::Turn
                    | FadePose::Long
            ) {
                pose.current.translation = home.position;
                pose.current.scale = Vec3::ONE;
            }
            if matches!(worker.pose, FadePose::Long) {
                tint.current = Vec4::new(0.0, 0.0, 0.0, 1.0);
            }
            display.eligible = false;
            tint.pass = TintPass::Darken;
            commands.entity(entity).despawn();
        } else {
            tint.current += worker.color_step;
            match worker.pose {
                FadePose::Reset | FadePose::Long => {}
                FadePose::Stretch => {
                    // Each native Q12 axis step 0x100 / 0x1000 is a dimensionless 1/16.
                    pose.current.scale += Vec3::new(1.0, -1.0, 1.0) / 16.0;
                }
                FadePose::Flatten => {
                    pose.current.scale = Vec3::new(0.0, 1.0, 1.0);
                    // Native yaw 0x100 is 1/16 turn, with reversed Bevy Y rotation.
                    pose.current.rotation *= Quat::from_rotation_y(-FRAC_PI_8);
                }
                FadePose::Spin => {
                    if let Some(step) = SPIN_Y_STEPS.get(usize::from(worker.remaining)) {
                        // Native negative Y converts to upward Bevy displacement at scale0.01.
                        offset.translation.y -= f32::from(*step) * BATTLE_SCALE;
                    }
                    // Source Euler increments 22.5 degrees convert to radians with Y/Z reversed.
                    offset.rotation += Vec3::new(FRAC_PI_8, -FRAC_PI_8, -FRAC_PI_8);
                }
                FadePose::Turn => offset.rotation.y -= FRAC_PI_8,
                FadePose::Rise => {
                    pose.current.scale = Vec3::new(1.0, 1.0, 0.0);
                    // Native Y -=0x80 maps through (x,-y,-z) at scale0.01 to +1.28 upward.
                    pose.current.translation.y += 128.0 * BATTLE_SCALE;
                }
            }
            worker.remaining -= 1;
        }
    }
}
