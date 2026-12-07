//! Advances camera instruction streams and their finite coordinate workers.
//!
//! Each action lane retains fetching state, offset modes and creation-ordered
//! motions. Instructions bind native operands on first execution. Wait counters
//! and worker durations advance at 15 Hz; terminal lanes retain coordinates until
//! every worker finishes. Invalid work returns a camera cancellation error.

use super::{
    binding::{self, CameraActors, CameraBindings, CameraSubject},
    motion::{self, CameraMotion},
};
use lifestream_fixed::Angle;

use crate::{
    camera::scene::{vector, CameraCatalog, CameraRig},
    catalog::BATTLE_SCALE,
    combatant::ActorId,
    turn::clock::TimerHolds,
};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::{CameraInstruction, CameraLane, CameraScript};
use std::{mem, sync::Arc};

/// Retains coordinate and instruction ownership for an eye or focus lane.
pub(crate) struct LaneState {
    /// Catalog-owned typed instructions retained throughout this action lane.
    pub script: Arc<CameraScript>,
    /// Lane-owned next instruction index, checked before fetching.
    pub pc: usize,
    /// Lane-owned signed wait counter in battle frames; zero permits fetching.
    ///
    /// Waits decrement with 16-bit wrapping, so a negative load holds the lane
    /// for about 65,500 updates, which outlasts every action camera.
    pub wait: i16,
    /// Lane-owned authoritative coordinate in Bevy battle world units.
    pub position: Vec3,
    /// Lane-owned interpolation and offset latches retained until mode instructions.
    mode: LaneMode,
    /// Lane-owned finite motions in creation order, bounded to sixteen.
    pub motions: Vec<CameraMotion>,
    /// Lane-owned terminal fetching latch; workers can remain active afterward.
    pub terminal: bool,
    /// Screen-flash request latched by a flash instruction until the camera system consumes it.
    pub flash: bool,
    /// Cut request latched when an instruction sets the coordinate directly or
    /// starts a tracking worker, until the camera system consumes it.
    ///
    /// The original draws each battle frame without interpolation, so a direct
    /// set is a hard cut; presentation must not blend from the previous view.
    pub cut: bool,
}

/// Retains lane interpolation and coordinate adjustment policy.
#[derive(Default)]
struct LaneMode {
    /// Lane-owned motion curve; true selects linear interpolation.
    linear: bool,
    /// Lane-owned eye offset rotation gate, authoritative until another facing instruction.
    facing: bool,
    /// Focus-owned destination-Y-zero latch, set by mapped actor motion until lane replacement.
    focus_ground: bool,
}

impl LaneState {
    /// Starts lane execution from the currently published coordinate.
    pub fn new(script: &CameraScript, position: Vec3) -> Self {
        Self {
            script: Arc::new(script.clone()),
            pc: 0,
            wait: 0,
            position,
            mode: LaneMode::default(),
            motions: Vec::new(),
            terminal: false,
            flash: false,
            cut: false,
        }
    }

    /// Moves the lane out and leaves a terminal lane without motions at the same coordinate.
    pub fn take(&mut self) -> Self {
        let rest = Self {
            script: self.script.clone(),
            pc: self.pc,
            wait: self.wait,
            position: self.position,
            mode: LaneMode::default(),
            motions: Vec::new(),
            terminal: true,
            flash: false,
            cut: false,
        };
        mem::replace(self, rest)
    }
}

/// Fetches bounded instructions before either lane's motion workers publish coordinates.
///
/// Visual-control instructions write the battle timer hold in `holds` when present.
/// Actor-bound instructions fail without action `bindings`.
pub(super) fn fetch(
    lane: &mut LaneState,
    selected: &mut CameraSubject,
    rig: &mut CameraRig,
    holds: &mut Option<Mut<TimerHolds>>,
    catalog: &CameraCatalog,
    bindings: Option<&CameraBindings>,
    actors: &CameraActors,
) -> Result<()> {
    let start = lane.position;
    if !lane.terminal {
        let script = lane.script.clone();
        let mut budget = 1024;
        while !lane.terminal {
            ensure!(budget != 0, "camera instruction budget exhausted");
            budget -= 1;
            let entry = script
                .entries
                .get(lane.pc)
                .context("camera instruction counter exceeds script")?;
            lane.pc += 1;
            let mut yield_now = false;
            let mut motion = None;
            let is_eye = script.lane == CameraLane::Eye;
            match &entry.instruction {
                CameraInstruction::Published => {
                    lane.position = if is_eye { rig.pose.eye } else { rig.pose.focus }
                }
                CameraInstruction::Interpolation { linear } => lane.mode.linear = *linear,
                CameraInstruction::Facing { enabled } => lane.mode.facing = *enabled,
                CameraInstruction::FormationPose { index } => {
                    let index =
                        usize::try_from(*index).context("camera formation pose is negative")?;
                    catalog
                        .poses
                        .get(index)
                        .context("camera formation pose exceeds catalog")?
                        .transform()?;
                    rig.formation = index;
                }
                CameraInstruction::SelectEnemy { enabled: true } => {
                    let id = ActorId { value: 3 };
                    *selected = CameraSubject::Actor(
                        *bindings
                            .context("camera enemy selection requires an action")?
                            .roster
                            .actors
                            .get(&id)
                            .context("camera selected enemy is absent")?,
                    );
                }
                CameraInstruction::SelectEnemy { enabled: false } => {}
                CameraInstruction::SelectTargetCenter => *selected = CameraSubject::Targets,
                CameraInstruction::Formation | CameraInstruction::FormationMotion { .. } => {
                    let pose = catalog
                        .poses
                        .get(rig.formation)
                        .context("camera formation pose is absent")?;
                    let destination = if is_eye { pose.eye } else { pose.focus };
                    match &entry.instruction {
                        CameraInstruction::Formation => lane.position = destination,
                        CameraInstruction::FormationMotion { duration } => {
                            motion = Some(CameraMotion::Move {
                                source: lane.position,
                                destination,
                                elapsed: 0,
                                duration: positive(*duration)?,
                                linear: lane.mode.linear,
                            })
                        }
                        _ => {}
                    }
                }
                CameraInstruction::Absolute { position } => lane.position = vector(position),
                CameraInstruction::AbsoluteMotion {
                    destination,
                    duration,
                } => {
                    motion = Some(CameraMotion::Move {
                        source: lane.position,
                        destination: vector(destination),
                        elapsed: 0,
                        duration: positive(*duration)?,
                        linear: lane.mode.linear,
                    })
                }
                CameraInstruction::SetPoint { point }
                | CameraInstruction::Motion { point, .. }
                | CameraInstruction::Tracking { point, .. } => {
                    let tracking = matches!(entry.instruction, CameraInstruction::Tracking { .. });
                    let recipe = binding::bind(
                        point,
                        &script.lane,
                        lane.mode.facing,
                        tracking,
                        selected,
                        bindings.context("camera actor point requires an action")?,
                        actors,
                    )?;
                    match &entry.instruction {
                        CameraInstruction::SetPoint { .. } => {
                            lane.position = binding::sample(&recipe, actors)?;
                            yield_now = true;
                        }
                        CameraInstruction::Motion {
                            duration,
                            ground_focus,
                            ..
                        } => {
                            let duration = positive(i16::from(*duration))?;
                            if *ground_focus {
                                lane.mode.focus_ground = true;
                            }
                            let mut destination = binding::sample(&recipe, actors)?;
                            if !is_eye && lane.mode.focus_ground {
                                destination.y = 0.0;
                            }
                            motion = Some(CameraMotion::Move {
                                source: lane.position,
                                destination,
                                elapsed: 0,
                                duration,
                                linear: lane.mode.linear,
                            });
                        }
                        CameraInstruction::Tracking { duration, .. } => {
                            // A nonpositive duration wraps through the 16-bit range, so the
                            // worker tracks until the next camera replaces it (camera 118
                            // uses -101).
                            // The worker writes the tracked point on its first update.
                            lane.cut = true;
                            motion = Some(match u16::try_from(*duration) {
                                Ok(remaining) if remaining != 0 => {
                                    CameraMotion::Track { recipe, remaining }
                                }
                                _ => CameraMotion::Follow { recipe },
                            })
                        }
                        _ => {}
                    }
                }
                CameraInstruction::ActorAnchor { slot, duration } => {
                    motion = Some(CameraMotion::Move {
                        source: lane.position,
                        destination: binding::anchor(
                            *slot,
                            &script.lane,
                            selected,
                            bindings.context("camera actor anchor requires an action")?,
                            actors,
                        )?,
                        elapsed: 0,
                        duration: positive(*duration)?,
                        linear: lane.mode.linear,
                    });
                }
                CameraInstruction::Spiral {
                    angular_step,
                    radius,
                    angle,
                    radius_step,
                    vertical_step,
                    duration,
                } => {
                    // Q12 sine times radius >>9 yields radius * (4096/512) native units.
                    motion = Some(CameraMotion::Spiral {
                        angle: f32::from(*angle) * Angle::RADIANS_PER_UNIT,
                        angular_step: f32::from(*angular_step) * Angle::RADIANS_PER_UNIT,
                        radius: f32::from(*radius) * 8.0 * BATTLE_SCALE,
                        radius_step: f32::from(*radius_step) * 8.0 * BATTLE_SCALE,
                        vertical_step: -f32::from(*vertical_step) * BATTLE_SCALE,
                        remaining: positive(*duration)?,
                    });
                }
                CameraInstruction::LoadWait { duration } => lane.wait = *duration,
                CameraInstruction::Wait if lane.wait != 0 => {
                    lane.wait = lane.wait.wrapping_sub(1);
                    lane.pc -= 1;
                    yield_now = true;
                }
                CameraInstruction::Wait => {}
                CameraInstruction::Restart { enabled: true } if lane.wait == 0 => lane.pc = 0,
                CameraInstruction::Restart { .. } => {}
                CameraInstruction::Hold => lane.terminal = true,
                // A stop byte ends the fetch pass; the next update continues after it.
                CameraInstruction::Stop { .. } => yield_now = true,
                CameraInstruction::Flash => lane.flash = true,
                // Visual-control byte 0 holds the battle timers while nonzero.
                CameraInstruction::VisualControl { index, value } => {
                    if *index == 0 {
                        if let Some(holds) = holds.as_deref_mut() {
                            holds.visual = *value != 0;
                        }
                    }
                }
                operation => bail!(
                    "camera {:?} operation {operation:?} at {:#x} is unsupported",
                    script.lane,
                    entry.offset
                ),
            }
            if let Some(motion) = motion {
                ensure!(
                    lane.motions.len() < 16,
                    "camera lane motion capacity exhausted"
                );
                lane.motions.push(motion);
            }
            if yield_now {
                break;
            }
        }
    }
    ensure!(
        lane.position.is_finite(),
        "camera lane position is non-finite"
    );
    // Instructions move the coordinate only through direct sets; workers move it later.
    if lane.position.distance_squared(start) > CUT_DISTANCE * CUT_DISTANCE {
        lane.cut = true;
    }
    Ok(())
}

/// Publishes finite workers in creation order after both lanes finish instruction fetching.
pub(super) fn advance_motions(
    lane: &mut LaneState,
    actors: &CameraActors,
    focus: Vec3,
) -> Result<()> {
    let mut index = 0;
    while index < lane.motions.len() {
        let motion = lane
            .motions
            .get_mut(index)
            .context("camera motion is absent")?;
        // A one-frame move places the destination at once, like a direct set.
        if matches!(motion, CameraMotion::Move { duration: 1, .. }) {
            lane.cut = true;
        }
        if motion::advance(motion, &mut lane.position, actors, focus)? {
            lane.motions.remove(index);
        } else {
            index += 1;
        }
    }
    ensure!(
        lane.position.is_finite(),
        "camera lane position is non-finite"
    );
    Ok(())
}

/// Bevy battle world distance above which a direct coordinate set counts as a cut.
const CUT_DISTANCE: f32 = 1.0e-4;

/// Checks a signed camera motion duration before creating a worker.
fn positive(duration: i16) -> Result<u16> {
    let duration = u16::try_from(duration).context("camera motion duration is negative")?;
    ensure!(duration != 0, "camera motion duration is zero");
    Ok(duration)
}
