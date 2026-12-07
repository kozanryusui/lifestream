//! Advances actor byte cursors through immediate control instructions.
//!
//! The fixed driver supplies actor status and idle selection. This interpreter
//! owns byte scans and wait semantics and emits motion, placement and owner requests.
//! The driver binds motion assets and publishes poses on the fixed clock.

use super::{
    internal::InternalInstruction,
    state::{ActorWait, MotionPhase, ProgramCursor, ProgramPhase, WaitPreset},
};
use crate::actor::substream;

use anyhow::{bail, Context, Result};
use lifestream_formats::battle::{
    actor_byte, decode_actor_instruction, scan_actor_marker, ActorControl, ActorInstruction,
    ActorMotion as MotionInstruction, ActorMovement, ActorPresentation, ActorScripts, StreamSlot,
};

/// Selects an actor body clip and its starting phase.
pub(in crate::actor) struct MotionSelection {
    /// Body motion slot supplied by the instruction.
    pub(in crate::actor) slot: u8,
    /// Number of 15 Hz frames advanced before the next ordinary update.
    pub(in crate::actor) advance: u8,
}

/// Describes the outcome of an actor instruction.
pub(in crate::actor) enum ProgramYield {
    /// Copies the executing actor's displayed X/Z into its home position.
    LatchHome,
    /// Makes the executing actor's model eligible for display again.
    RestoreDisplay,
    /// Continues fetching during the current visual update.
    Continue,
    /// Applies a placement request before the following instruction.
    Movement {
        /// Movement operation supplied by the instruction arena.
        operation: ActorMovement,
    },
    /// Applies a presentation request before the following instruction.
    Presentation {
        /// Presentation operation supplied by the instruction arena.
        operation: ActorPresentation,
    },
    /// Applies an effect or camera request before fetching resumes.
    Control {
        /// Operation whose state belongs to the action's runtime owner.
        operation: ActorControl,
    },
    /// Selects a finite clip on the actor's bound motion bank.
    Motion {
        /// Clip and phase supplied by instruction execution.
        selection: MotionSelection,
        /// Motion-owned request that closes the camera instruction gate.
        camera_gate: bool,
    },
    /// Starts a render substream and continues fetching.
    RenderStream {
        /// Substream bytes from the selected entry, at most [`substream::SUBSTREAM_REACH`] long.
        bytes: Vec<u8>,
    },
    /// Releases the actor and continues fetching from its idle stream.
    Release,
    /// Releases the actor and resumes after this instruction on the next update.
    Ready,
    /// Retains the instruction until the next visual update.
    Wait,
    /// Releases the actor while retaining its cursor and pose.
    Hold,
    /// Releases the actor at an effect wait that ends its stream and retains its pose.
    End,
}

/// Resolves a model-table stream to its member-relative entry.
pub(in crate::actor) fn stream_entry(scripts: &ActorScripts, stream: u8) -> Result<usize> {
    match scripts.streams.get(usize::from(stream)) {
        Some(StreamSlot::Entry { offset }) => Ok(*offset),
        Some(StreamSlot::Absent) => bail!("actor stream {stream} is absent"),
        Some(StreamSlot::Empty) => bail!("actor stream {stream} is empty"),
        None => bail!("actor stream {stream} exceeds the model table"),
    }
}

/// Executes a model or engine instruction and advances its wrapping cursor.
///
/// The driver applies placement requests before fetching the following instruction.
/// `small` is true while the actor has [`lifestream_formats::StatusEffect::Small`] at the action
/// boundary. `enemy` is true for actors in enemy lanes 4 through 9.
#[allow(clippy::too_many_arguments)]
pub(in crate::actor) fn execute(
    scripts: &ActorScripts,
    cursor: &mut ProgramCursor,
    wait: &mut ActorWait,
    wait_preset: &mut WaitPreset,
    preset: &mut MotionPhase,
    phase: &mut ProgramPhase,
    idle: u8,
    small: bool,
    enemy: bool,
) -> Result<ProgramYield> {
    let pc = cursor.pc;
    let instruction = if let Some(internal) = cursor.internal {
        let instruction = internal
            .get(usize::from(pc))
            .context("internal actor instruction is absent")?;
        cursor.pc = pc.wrapping_add(1);
        match instruction {
            InternalInstruction::Actor(instruction) => instruction.clone(),
            InternalInstruction::LatchHome => return Ok(ProgramYield::LatchHome),
            InternalInstruction::RestoreDisplay => return Ok(ProgramYield::RestoreDisplay),
        }
    } else {
        let instruction = decode_actor_instruction(&scripts.bytes, cursor.entry, pc)?;
        cursor.pc = instruction.next_pc;
        instruction.instruction
    };
    let selection = match instruction {
        ActorInstruction::PlayMotion { motion } => {
            preset.preset = 0;
            Some((motion, 0))
        }
        ActorInstruction::Motion {
            operation: MotionInstruction::AdvancePreset { motion },
        } => Some((motion, preset.preset)),
        ActorInstruction::Motion {
            operation: MotionInstruction::SetCameraGate { motion },
        } => {
            return Ok(ProgramYield::Motion {
                selection: MotionSelection {
                    slot: motion,
                    advance: preset.preset,
                },
                camera_gate: true,
            });
        }
        ActorInstruction::Motion {
            operation: MotionInstruction::AdvancePhase { motion, .. },
        } => {
            phase.value = phase.value.wrapping_add(3);
            preset.preset = phase.value & 0x0f;
            Some((motion, preset.preset))
        }
        ActorInstruction::Control { operation } => {
            match operation {
                ActorControl::Noop | ActorControl::LoopAnchor | ActorControl::StatusMarker => {}
                ActorControl::SetWait { duration } => wait.remaining = duration,
                ActorControl::SetWaitPreset { duration } => wait_preset.duration = duration,
                ActorControl::WaitPreset => wait.remaining = wait_preset.duration,
                ActorControl::Wait if wait.remaining != 0 => {
                    wait.remaining -= 1;
                    cursor.pc = pc;
                    return Ok(ProgramYield::Wait);
                }
                ActorControl::Wait => {}
                ActorControl::LoopMarker => {
                    cursor.pc = scan_actor_marker(&scripts.bytes, cursor.entry, 0, 0xc9)?;
                }
                ActorControl::SkipStatusBranch if small => {
                    cursor.pc = scan_actor_marker(&scripts.bytes, cursor.entry, cursor.pc, 0xb2)?;
                }
                ActorControl::SkipStatusBranch => {}
                // Enemies skip through the next raw `0xcd`; party and auxiliary actors continue.
                ActorControl::SkipEnemyBranch if enemy => {
                    cursor.pc = scan_actor_marker(&scripts.bytes, cursor.entry, cursor.pc, 0xcd)?;
                }
                ActorControl::SkipEnemyBranch => {}
                ActorControl::StartEffect if cursor.continuation.is_some() => {
                    if let Some(stream) = cursor.continuation.take() {
                        cursor.entry = stream_entry(scripts, stream)?;
                        cursor.stream = stream;
                        cursor.pc = 0;
                    }
                    return Ok(ProgramYield::Control {
                        operation: ActorControl::StartEffect,
                    });
                }
                operation @ (ActorControl::WaitEffects
                | ActorControl::RetryPreparation
                | ActorControl::PrepareEffect
                | ActorControl::StartEffect
                | ActorControl::StartAlternateEffect
                | ActorControl::StartEffectAfterDelay { .. }
                | ActorControl::ReplaceEffect { .. }
                | ActorControl::ReplacePartyModel { .. }
                | ActorControl::StartChild { .. }
                | ActorControl::ReleaseCameraGate) => {
                    return Ok(ProgramYield::Control { operation });
                }
                ActorControl::StartRenderStream { stream } => {
                    return Ok(ProgramYield::RenderStream {
                        bytes: substream::select(scripts, stream)?,
                    });
                }
                ActorControl::Hold => {
                    cursor.pc = pc;
                    return Ok(ProgramYield::Hold);
                }
                ActorControl::ReturnIdle | ActorControl::ReturnIdleAlternate => {
                    wait.remaining = 0;
                    cursor.stream = idle;
                    cursor.entry = stream_entry(scripts, idle)?;
                    cursor.internal = None;
                    cursor.pc = 0;
                    return Ok(ProgramYield::Release);
                }
                ActorControl::RestartIfToken => {
                    if wait.remaining == 0 && actor_byte(&scripts.bytes, cursor.entry, cursor.pc)? == 0xc0 {
                        cursor.stream = idle;
                        cursor.entry = stream_entry(scripts, idle)?;
                        cursor.pc = 0;
                        preset.preset = 0;
                    }
                }
                operation => bail!("actor control {operation:?} requires its runtime owner at stream {}, PC {pc:#x}", cursor.stream),
            }
            None
        }
        ActorInstruction::Movement { operation } => {
            return Ok(ProgramYield::Movement { operation })
        }
        ActorInstruction::Presentation { operation } => {
            return Ok(ProgramYield::Presentation { operation })
        }
    };

    if let Some((slot, advance)) = selection {
        return Ok(ProgramYield::Motion {
            selection: MotionSelection { slot, advance },
            camera_gate: false,
        });
    }
    Ok(ProgramYield::Continue)
}

/// Resumes a control request after its owner reports readiness.
///
/// A busy preparation retry resumes after the first loop marker. Other
/// waits retain the current instruction until the next actor update.
/// Successful effect readiness releases the actor and yields with the advanced cursor.
pub(in crate::actor) fn resume_control(
    scripts: &ActorScripts,
    cursor: &mut ProgramCursor,
    operation: &ActorControl,
    ready: bool,
) -> Result<ProgramYield> {
    if ready {
        return Ok(if matches!(operation, ActorControl::WaitEffects) {
            ProgramYield::Ready
        } else {
            ProgramYield::Continue
        });
    }
    if matches!(operation, ActorControl::RetryPreparation) {
        cursor.pc = if let Some(internal) = cursor.internal {
            let marker = internal
                .iter()
                .position(|instruction| {
                    matches!(
                        instruction,
                        InternalInstruction::Actor(ActorInstruction::Control {
                            operation: ActorControl::LoopAnchor
                        })
                    )
                })
                .context("internal actor response has no preparation loop marker")?;
            u8::try_from(marker + 1).context("internal actor loop marker exceeds cursor range")?
        } else {
            scan_actor_marker(&scripts.bytes, cursor.entry, 0, 0xc9)?
        };
        return Ok(ProgramYield::Continue);
    }
    cursor.pc = cursor.pc.wrapping_sub(1);
    Ok(ProgramYield::Wait)
}
