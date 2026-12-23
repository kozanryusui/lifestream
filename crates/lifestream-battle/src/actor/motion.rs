//! Converts packed actor poses and advances their fixed-clock playback.
//!
//! Asset preparation owns coordinate conversion. Playback components select a
//! frame at 15 Hz; joint bindings publish samples consumed by battle presentation.
//! Development playback loops clips. Scripted playback publishes each frame before
//! advancing its counter and retains the final pose for the next interpreter pass.
//! Displayed statuses control idle cadence; other selected motions advance normally.
//! Effect-owned motion holds stop a combat actor's frame advancement.

use super::{
    appearance::status::StatusScale,
    pose::IdlePose,
    program::{ActorProgram, AnimationBinding, ReleaseLevel},
    staging::{FrozenStatus, HeldMotion},
};
use crate::rotation::euler_yxz;
use crate::{
    catalog::BATTLE_SCALE,
    presentation::{resources::DisplayedActor, TransformSamples},
    turn::clock::TimerHolds,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::PackedMotion;
use lifestream_formats::StatusEffect;
use log::{error, trace};

/// Supplies engine-space poses for a selected actor motion.
#[derive(Asset, TypePath)]
pub(crate) struct ActorMotion {
    /// Ordered 15 Hz frames owned by the motion asset; must be nonempty.
    pub frames: Vec<ActorPose>,
}

/// Supplies a root displacement and source-ordered joint rotations.
#[derive(Clone)]
pub(crate) struct ActorPose {
    /// Parent-local root displacement in Bevy battle world units.
    pub translation: Vec3,
    /// Unit rotations including implicit root at index zero, in Bevy model space.
    pub rotations: Vec<Quat>,
    /// Joint Euler XYZ angles including the root at index zero, in `0x1000` units per turn on native axes.
    ///
    /// Negative decoded words gain `0x1000`, so each lane is at least zero.
    pub angles: Vec<IVec3>,
}

/// Selects a motion frame for a scene-owned animation root.
///
/// Scene construction initializes frame zero. Fixed execution publishes poses and
/// advances the selected clock. Script execution replaces the motion and clock.
#[derive(Component)]
pub(crate) struct MotionPlayback {
    /// Motion asset authoritative until the root is despawned.
    pub motion: Handle<ActorMotion>,
    /// Model-owned body motion index associated with the selected asset.
    pub slot: usize,
    /// Current zero-based frame, maintained within the motion's frame list.
    pub frame: usize,
    /// Playback policy and next-frame state consumed by fixed advancement.
    pub clock: MotionClock,
}

/// Retains scene-wide idle cadence phase until actor teardown.
#[derive(Component, Default)]
pub(crate) struct MotionTick {
    /// Motion-owned wrapping 15 Hz ordinal, advanced once per unpaused fixed pass.
    tick: u8,
}

/// Holds an auxiliary player's fixed pose clock during explicit battle pause.
///
/// Auxiliary execution writes the flag before motion advancement. The player
/// retains its motion and next-frame state while the flag remains set.
#[derive(Component)]
pub(crate) struct MotionPause {
    /// Auxiliary-owned pause latch authoritative for the current fixed update.
    pub paused: bool,
}

/// Defines how fixed advancement selects the published pose.
#[derive(Debug)]
pub(crate) enum MotionClock {
    /// Retains the published pose while instruction execution waits or holds.
    Held,
    /// Repeats the selected clip, advancing before publishing each pose.
    Loop,
    /// Publishes a finite clip and holds its last pose after completion.
    Once {
        /// Next zero-based 15 Hz frame, clamped to the clip's last frame.
        next_frame: usize,
        /// Completion latch set after the last frame is published, until reselection.
        finished: bool,
    },
}

/// Binds a transform to its animation root and motion joint.
///
/// Scene construction supplies the binding. Fixed playback consumes its index and
/// offset throughout the model instance's lifetime.
#[derive(Component)]
pub(crate) struct MotionJoint {
    /// Scene-owned playback entity; removed with the joint hierarchy.
    pub player: Entity,
    /// Alternate track on the player's frame clock; absence selects the body motion.
    pub track: Option<Handle<ActorMotion>>,
    /// Motion joint index including implicit root at zero.
    pub index: usize,
    /// Skeleton-owned parent-local offset in Bevy battle world units.
    pub offset: Vec3,
    /// Whether the joint turns a symmetric ring that jumps back without a visible turn.
    pub ring: bool,
}

/// Converts a complete motion at the supplied skeleton size.
///
/// A motion with only the root joint gives every skeleton joint a zero rotation,
/// so the parts keep the root orientation (Killbin, enemy 232).
pub(super) fn prepare(source: &PackedMotion, joints: usize) -> Result<ActorMotion> {
    let count = joints
        .checked_add(1)
        .context("motion joint count overflow")?;
    let root_only = source.joint_count == 1;
    ensure!(
        root_only || usize::try_from(source.joint_count)? == count,
        "motion joint count differs from skeleton"
    );
    let decoded = source.decode()?;
    let mut frames = Vec::with_capacity(decoded.len());
    for pose in decoded {
        let [x, y, z] = pose.root_translation;
        // Split motion decoding and hierarchy construction each reverse native root Y.
        // Their combined translation maps through the battle basis (x, -y, -z).
        let translation = Vec3::new(f32::from(x), -f32::from(y), -f32::from(z)) * BATTLE_SCALE;
        // Decoding adds 0x1000 to negative words only; larger words stay unchanged.
        let mut angles: Vec<IVec3> = pose
            .joint_rotations
            .iter()
            .map(|rotation| {
                IVec3::from_array(rotation.map(|axis| {
                    let axis = i32::from(axis);
                    if axis < 0 {
                        axis + 0x1000
                    } else {
                        axis
                    }
                }))
            })
            .collect();
        let mut rotations: Vec<Quat> = pose
            .joint_rotations
            .into_iter()
            .map(|[x, y, z]| euler_yxz(Vec3::new(f32::from(x), f32::from(y), f32::from(z))))
            .collect();
        if root_only {
            rotations.resize(count, Quat::IDENTITY);
            angles.resize(count, IVec3::ZERO);
        }
        frames.push(ActorPose {
            translation,
            rotations,
            angles,
        });
    }
    ensure!(!frames.is_empty(), "actor motion has no frames");
    Ok(ActorMotion { frames })
}

/// Advances motion clocks in FixedUpdate and publishes joint samples.
///
/// Finite completion becomes visible to the following actor interpreter pass.
/// Presentation interpolates the published samples without advancing these clocks.
/// Displayed Haste doubles idle advancement; Slow alternates ticks. Stop, Petrify
/// and Paralysis hold idle poses. Explicit scene pause preserves all motion clocks.
/// Status cadence requires startup idle or an invocation that has returned to idle.
/// Actors that a [`HeldMotion`] or [`FrozenStatus`] lease selects keep their frame
/// and next-frame state, so instruction waits on motion completion continue to wait.
/// Small and effect growth scale body and weapon roots from their asset poses before interpolation.
/// Missing or empty clips abort active playback, log and hold the last pose so
/// motion completion waits resume on the following fixed update.
/// `RUST_LOG=battle_motion=trace` logs the published frame of each player per update.
pub(crate) fn advance(
    motions: Res<Assets<ActorMotion>>,
    mut scenes: Query<(&mut MotionTick, Option<&TimerHolds>)>,
    actors: Query<(
        &AnimationBinding,
        &IdlePose,
        &DisplayedActor,
        Option<&ActorProgram>,
        Option<&StatusScale>,
    )>,
    mut players: Query<(Entity, &mut MotionPlayback, Option<&MotionPause>)>,
    mut joints: Query<(&MotionJoint, &mut TransformSamples)>,
    holds: Query<&HeldMotion>,
    freezes: Query<&FrozenStatus>,
    bindings: Query<&AnimationBinding>,
) {
    let held: Vec<Entity> = holds
        .iter()
        .flat_map(|hold| hold.actors.iter())
        .chain(freezes.iter().flat_map(|freeze| freeze.actors.iter()))
        .filter_map(|actor| bindings.get(*actor).ok().map(|binding| binding.player))
        .collect();
    let (paused, slow_step) = if let Ok((mut clock, holds)) = scenes.single_mut() {
        let paused = holds.is_some_and(|holds| holds.paused);
        if !paused {
            clock.tick = clock.tick.wrapping_add(1);
        }
        (paused, clock.tick & 1 != 0)
    } else {
        (false, true)
    };
    for (entity, mut player, pause) in &mut players {
        if paused || pause.is_some_and(|pause| pause.paused) || held.contains(&entity) {
            continue;
        }
        let Some(motion) = motions
            .get(&player.motion)
            .filter(|motion| !motion.frames.is_empty())
        else {
            if !matches!(player.clock, MotionClock::Held) {
                error!(
                    "Battle actor motion aborted: clip {:?} is missing or empty",
                    player.motion.id()
                );
                // Holding releases the motion completion wait on the following fixed update.
                player.clock = MotionClock::Held;
            }
            continue;
        };
        let last = motion.frames.len().saturating_sub(1);
        let idle_statuses = actors
            .iter()
            .find_map(|(binding, idle, displayed, program, _)| {
                // The cadence follows the idle stream, which can select any motion slot.
                // Actors without a program show the startup idle stream 0. Reactions can
                // select the idle stream before releasing; they must finish their invocation.
                (binding.player == entity
                    && program.map_or(idle.selector == 0, |program| {
                        program.release == ReleaseLevel::Completed
                            && program.cursor.stream == idle.selector
                    }))
                .then_some(&displayed.snapshot.statuses)
            });
        let steps = match idle_statuses {
            Some(statuses)
                if [
                    StatusEffect::Stop,
                    StatusEffect::Petrify,
                    StatusEffect::Paralysis,
                ]
                .iter()
                .any(|effect| statuses.contains(effect)) =>
            {
                0
            }
            Some(statuses) if statuses.contains(&StatusEffect::Slow) => u8::from(slow_step),
            Some(statuses) if statuses.contains(&StatusEffect::Haste) => 2,
            _ => 1,
        };
        if steps == 0 {
            continue;
        }
        let held_frame = player.frame;
        let published = match &mut player.clock {
            MotionClock::Held => Some(held_frame),
            MotionClock::Loop => None,
            MotionClock::Once {
                next_frame,
                finished,
            } => {
                let frame = next_frame.saturating_add(usize::from(steps - 1)).min(last);
                // Publishing precedes completion so the interpreter resumes after the final pose.
                *finished = frame == last;
                *next_frame = frame.saturating_add(1).min(last);
                Some(frame)
            }
        };
        player.frame = published.unwrap_or_else(|| {
            let mut frame = player.frame;
            for _ in 0..steps {
                frame = if frame >= last { 0 } else { frame + 1 };
            }
            frame
        });
        trace!(
            target: "battle_motion",
            "player {entity} motion {:?} frame {}",
            player.motion.id(),
            player.frame
        );
    }
    for (binding, mut samples) in &mut joints {
        let Ok((_, player, pause)) = players.get(binding.player) else {
            continue;
        };
        if paused || pause.is_some_and(|pause| pause.paused) || held.contains(&binding.player) {
            samples.previous = samples.current;
            continue;
        }
        let Some(pose) = motions
            .get(binding.track.as_ref().unwrap_or(&player.motion))
            .and_then(|motion| motion.frames.get(player.frame))
        else {
            continue;
        };
        let Some(rotation) = pose.rotations.get(binding.index) else {
            continue;
        };
        let earlier = shortest(samples.current.rotation * samples.previous.rotation.inverse());
        samples.previous = samples.current;
        let scale = actors
            .iter()
            .find_map(|(actor, _, _, _, scale)| {
                (actor.player == binding.player)
                    .then_some(scale.map_or(1.0, |scale| scale.current + scale.growth))
            })
            .unwrap_or(1.0);
        samples.current = Transform {
            translation: if binding.index == 0 {
                pose.translation * scale
            } else {
                binding.offset
            },
            rotation: *rotation,
            scale: if binding.index == 0 {
                Vec3::splat(scale)
            } else {
                Vec3::ONE
            },
        };
        // The original shows each frame without blending. The card ring of
        // Joker and Death Dealer turns 104 units a frame and returns from 311
        // to 0, which the symmetric ring shows the same. A step that reverses
        // the previous step and is more than twice as large is such a jump, so
        // it shows without interpolation instead of turning backward. Other
        // joints reverse as part of their motion and always interpolate.
        let step = shortest(*rotation * samples.previous.rotation.inverse());
        if binding.ring
            && earlier.length() > REVERSAL_MIN_STEP
            && earlier.dot(step) < 0.0
            && step.length() > 2.0 * earlier.length()
        {
            trace!(
                target: "battle_motion",
                "player {} joint {} reverses at frame {}",
                binding.player,
                binding.index,
                player.frame
            );
            samples.previous = samples.current;
        }
        // Root translations are 16-bit words that wrap, such as Motor Ball's
        // drive-in (enemy 71, stream 3). A step of more than half the word
        // range is a wrap: the pose jumps to the far side and the frames in
        // between never show, so the step has no interpolation.
        let step = (samples.current.translation - samples.previous.translation).abs();
        if binding.index == 0 && step.max_element() > ROOT_WRAP_STEP * BATTLE_SCALE * scale {
            trace!(
                target: "battle_motion",
                "player {} root wraps at frame {}: step {step}",
                binding.player,
                player.frame
            );
            samples.previous = samples.current;
        }
    }
}

/// Smallest previous joint step, in radians, that a reversal check compares against.
const REVERSAL_MIN_STEP: f32 = 0.01;

/// Returns the rotation vector of the shorter turn of a unit quaternion, in radians.
fn shortest(rotation: Quat) -> Vec3 {
    let rotation = if rotation.w < 0.0 {
        -rotation
    } else {
        rotation
    };
    rotation.to_scaled_axis()
}

/// Root translation step, in native units, above which a frame step is a 16-bit wrap.
///
/// Half the word range: `0x10000 / 2 = 0x8000`.
const ROOT_WRAP_STEP: f32 = 32768.0;
