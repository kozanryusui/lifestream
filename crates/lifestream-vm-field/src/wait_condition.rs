//! Wait states that can block script execution.
//!
//! Wait processing is grouped by source of truth:
//!
//! - [`LocalWait`] reads per-entity runtime state.
//! - [`GlobalWait`] reads host input, VM-owned global signals, or VM-owned dialog state.
//! - [`RemoteWait`] coordinates remote request flow.

use crate::command::{EntityOperationKind, MovementCommand};
use crate::entity::{EntityIndex, EntitySlot};
use crate::host::{FieldOperation, OperationStatus};
use crate::opcode::Bank;
use crate::script::{ScriptIndex, ScriptPriority};
use crate::vm::ReadyVm;
use lifestream_types::WindowId;

/// Wait condition stored on an execution context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitCondition {
    /// Wait based on state local to the waiting entity.
    Local(LocalWait),
    /// Wait based on global input, VM signals, or dialog state.
    Global(GlobalWait),
    /// Wait based on remote request lifecycle.
    Remote(RemoteWait),
}

/// Local entity-scoped waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalWait {
    /// Wait for a fixed number of field frames.
    Frames {
        /// Remaining duration in field frames.
        remaining: u16,
        /// Program counter of the `WAIT` opcode that armed this wait.
        retry_pc: usize,
    },
    /// Wait for movement completion notification on the current entity context.
    Movement {
        /// Target selected by the MOVE-family opcode that armed this wait.
        target: MoveWaitTarget,
        /// Program counter of the opcode that starts or resumes this movement.
        retry_pc: usize,
    },
    /// Wait for jump completion notification on the current entity context.
    Jump {
        /// Target selected by the JUMP opcode that armed this wait.
        target: JumpWaitTarget,
        /// Program counter of the opcode that starts or resumes this jump.
        retry_pc: usize,
    },
    /// Wait for display-offset completion on the current entity context.
    DisplayOffset,
    /// Wait for ladder-climb completion notification on the current entity context.
    Ladder {
        /// Program counter of the opcode that starts or resumes this ladder climb.
        retry_pc: usize,
    },
    /// Wait for turn completion notification on the current entity context.
    Turn,
    /// Wait for animation completion notification on the current entity context.
    Animation {
        /// Program counter of the blocking one-shot opcode that restarts its clip
        /// after an `ANIMB` break; `None` for `ANIMW`.
        retry_pc: Option<usize>,
    },
    /// Wait for KAWAI animation/effect completion on the current entity context.
    KawaiAnimation,
}

/// Target recorded for a MOVE-family wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MoveWaitTarget {
    /// Fixed field-world coordinate target.
    Position {
        /// Target X coordinate in field units.
        x: i16,
        /// Target Y coordinate in field units.
        y: i16,
    },
    /// Dynamic entity target.
    Entity {
        /// VM entity that the movement follows.
        entity: EntityIndex,
    },
}

/// Target recorded for a JUMP wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct JumpWaitTarget {
    /// Target X coordinate in field units.
    pub(crate) x: i16,
    /// Target Y coordinate in field units.
    pub(crate) y: i16,
    /// Target walkmesh triangle id in raw field data units.
    pub(crate) walkmesh: u16,
}

/// Global waits that read host input, VM-owned signal state, or dialog state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlobalWait {
    /// Wait for a dialog window slot to become closed.
    DialogClosed {
        /// Window slot that the wait observes.
        window: WindowId,
        /// Opcode start that runs again when a window reset removes the
        /// window, or [`None`] when the reset ends the wait.
        retry_pc: Option<usize>,
    },
    /// Wait for an [`FieldOpcode::Ask`](crate::opcode::FieldOpcode::Ask) dialog selection.
    ///
    /// The wait writes the selected row to script memory and restores the
    /// movement-control state captured when the [`FieldOpcode::Ask`](crate::opcode::FieldOpcode::Ask)
    /// opcode armed the wait.
    AskSelection {
        /// Window that owns the active [`FieldOpcode::Ask`](crate::opcode::FieldOpcode::Ask) dialog.
        window: WindowId,
        /// Bank used to write the raw selection.
        bank: Bank,
        /// Address used to write the raw selection.
        address: u8,
        /// Opcode start that runs again when a window reset removes the window.
        retry_pc: usize,
    },
    /// Wait for camera scroll completion.
    Scroll,
    /// Wait for fade completion.
    Fade,
    /// Wait for a field transition that resets the VM before this wait resolves.
    MapJump,
    /// Wait for movie playback completion.
    MovieComplete,
    /// Wait for menu completion.
    MenuComplete,
    /// Wait for battle completion.
    BattleComplete,
}

/// Remote request lifecycle waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteWait {
    /// Wait until a remote priority accepts a request.
    RequestStart {
        /// Target entity index.
        entity: EntityIndex,
        /// Remote request priority.
        priority: ScriptPriority,
        /// Requested script slot.
        script_slot: ScriptIndex,
        /// Continue waiting for completion after the request is accepted.
        wait_for_completion: bool,
    },
    /// Wait until a remote request priority is no longer busy.
    ScriptComplete {
        /// Target entity index.
        entity: EntityIndex,
        /// Remote request priority.
        priority: ScriptPriority,
    },
}

/// Result of evaluating a wait condition for a scheduler step.
#[derive(Debug, Clone, PartialEq, Eq)]
enum WaitStatus {
    /// The context remains blocked.
    Blocked,
    /// The wait completed and should be cleared.
    Ready,
    /// The wait should stay active but be replaced with updated state.
    Replace(WaitCondition),
}

impl WaitCondition {
    /// Builds a field-frame countdown wait.
    pub const fn frames(frames: u16, retry_pc: usize) -> Self {
        Self::Local(LocalWait::Frames {
            remaining: frames,
            retry_pc,
        })
    }

    /// Builds a movement wait for a MOVE-family target.
    pub(crate) fn movement(target: MoveWaitTarget, retry_pc: usize) -> Self {
        Self::Local(LocalWait::Movement { target, retry_pc })
    }

    /// Builds a jump wait for a JUMP target.
    pub(crate) fn jump(target: JumpWaitTarget, retry_pc: usize) -> Self {
        Self::Local(LocalWait::Jump { target, retry_pc })
    }

    /// Builds a display-offset wait.
    pub const fn display_offset() -> Self {
        Self::Local(LocalWait::DisplayOffset)
    }

    /// Builds a ladder wait.
    pub const fn ladder(retry_pc: usize) -> Self {
        Self::Local(LocalWait::Ladder { retry_pc })
    }

    /// Builds a turn wait.
    pub const fn turn() -> Self {
        Self::Local(LocalWait::Turn)
    }

    /// Builds an animation wait.
    ///
    /// `retry_pc` is the program counter of a blocking one-shot opcode, which
    /// runs again after an `ANIMB` break; `ANIMW` passes `None`.
    pub const fn animation(retry_pc: Option<usize>) -> Self {
        Self::Local(LocalWait::Animation { retry_pc })
    }

    /// Builds a KAWAI wait.
    pub const fn kawai_animation() -> Self {
        Self::Local(LocalWait::KawaiAnimation)
    }

    /// Builds a dialog wait that a window reset ends.
    pub const fn dialog_closed(window: WindowId) -> Self {
        Self::Global(GlobalWait::DialogClosed {
            window,
            retry_pc: None,
        })
    }

    /// Builds a `MESSAGE` dialog wait that a window reset restarts at `retry_pc`.
    pub const fn message_closed(window: WindowId, retry_pc: usize) -> Self {
        Self::Global(GlobalWait::DialogClosed {
            window,
            retry_pc: Some(retry_pc),
        })
    }

    /// Builds an `ASK` selection wait that a window reset restarts at `retry_pc`.
    pub fn ask_selection(window: WindowId, bank: Bank, address: u8, retry_pc: usize) -> Self {
        Self::Global(GlobalWait::AskSelection {
            window,
            bank,
            address,
            retry_pc,
        })
    }

    /// Builds a scroll wait.
    pub const fn scroll() -> Self {
        Self::Global(GlobalWait::Scroll)
    }

    /// Builds a fade wait.
    pub const fn fade() -> Self {
        Self::Global(GlobalWait::Fade)
    }

    /// Builds a map-jump wait.
    pub const fn map_jump() -> Self {
        Self::Global(GlobalWait::MapJump)
    }

    /// Builds a movie-complete wait.
    pub const fn movie_complete() -> Self {
        Self::Global(GlobalWait::MovieComplete)
    }

    /// Builds a menu-complete wait.
    pub const fn menu_complete() -> Self {
        Self::Global(GlobalWait::MenuComplete)
    }

    /// Builds a battle-complete wait.
    pub const fn battle_complete() -> Self {
        Self::Global(GlobalWait::BattleComplete)
    }

    /// Builds a request-start wait.
    pub const fn request_start(
        entity: EntityIndex,
        priority: ScriptPriority,
        script_slot: ScriptIndex,
        wait_for_completion: bool,
    ) -> Self {
        Self::Remote(RemoteWait::RequestStart {
            entity,
            priority,
            script_slot,
            wait_for_completion,
        })
    }

    /// Builds a script-complete wait.
    pub const fn script_complete(entity: EntityIndex, priority: ScriptPriority) -> Self {
        Self::Remote(RemoteWait::ScriptComplete { entity, priority })
    }
}

impl LocalWait {
    /// Returns the host operation kind controlled by this local wait.
    pub(crate) fn operation_kind(&self) -> Option<EntityOperationKind> {
        match self {
            Self::Frames { .. } => None,
            Self::Movement { .. } | Self::Jump { .. } => Some(EntityOperationKind::Movement),
            Self::DisplayOffset => None,
            Self::Ladder { .. } => Some(EntityOperationKind::Ladder),
            Self::Turn => None,
            Self::Animation { .. } => None,
            Self::KawaiAnimation => None,
        }
    }

    /// Evaluates a local wait against entity runtime state.
    ///
    /// Transient completion flags (movement, ladder, turn) are cleared when
    /// the wait consumes them. This prevents a stale `true` from
    /// short-circuiting the next wait of the same kind and avoids the need
    /// for a blanket end-of-tick clear that could race with lower-priority
    /// scripts that have not yet observed the flag.
    fn poll(&self, entity: &mut EntitySlot) -> WaitStatus {
        match self {
            Self::Frames {
                remaining,
                retry_pc,
            } => {
                // Frame waits clear when the countdown reaches 1.
                if *remaining <= 1 {
                    WaitStatus::Ready
                } else {
                    WaitStatus::Replace(WaitCondition::frames(
                        remaining.saturating_sub(1),
                        *retry_pc,
                    ))
                }
            }
            Self::Movement { .. } | Self::Jump { .. } => {
                consume_transient(&mut entity.runtime.completion.movement_complete)
            }
            Self::DisplayOffset => wait_bool(entity.runtime.completion.display_offset_complete),
            Self::Ladder { .. } => {
                consume_transient(&mut entity.runtime.completion.ladder_complete)
            }
            Self::Turn => consume_transient(&mut entity.runtime.completion.turn_complete),
            Self::Animation { .. } => wait_bool(entity.runtime.completion.animation_complete),
            Self::KawaiAnimation => wait_bool(entity.runtime.completion.kawai_complete),
        }
    }
}

fn wait_bool(done: bool) -> WaitStatus {
    if done {
        WaitStatus::Ready
    } else {
        WaitStatus::Blocked
    }
}

/// Evaluates a transient completion flag. When the flag is `true`, resets it
/// to `false` before returning [`WaitStatus::Ready`]. This ensures the flag
/// is consumed exactly once and does not leak into a later wait of the same
/// kind.
fn consume_transient(flag: &mut bool) -> WaitStatus {
    if *flag {
        *flag = false;
        WaitStatus::Ready
    } else {
        WaitStatus::Blocked
    }
}

impl<'a> ReadyVm<'a> {
    /// Checks and processes wait for a priority context.
    ///
    /// Returns `true` when the context remains blocked after processing.
    pub(crate) fn process_wait(
        &mut self,
        entity_idx: EntityIndex,
        priority: ScriptPriority,
    ) -> bool {
        let Some(wait) = self.entity(&entity_idx).wait_at(priority).cloned() else {
            return false;
        };

        let status = match wait {
            WaitCondition::Local(local_wait) => local_wait.poll(self.entity_mut(&entity_idx)),
            WaitCondition::Global(global_wait) => self.process_global_wait(global_wait),
            WaitCondition::Remote(remote_wait) => {
                self.process_remote_wait(remote_wait, entity_idx.clone(), priority)
            }
        };

        self.apply_wait_status(entity_idx, priority, status)
    }

    /// Processes a global wait.
    fn process_global_wait(&mut self, wait: GlobalWait) -> WaitStatus {
        match wait {
            GlobalWait::DialogClosed { window, .. } => {
                wait_bool(!self.runtime.dialog_state().is_window_open(&window))
            }
            GlobalWait::AskSelection {
                window,
                bank,
                address,
                ..
            } => {
                let selection = self
                    .runtime
                    .signals_mut()
                    .ask_selections
                    .get_mut(window.as_index())
                    .and_then(Option::take);

                match selection {
                    Some(selection) => {
                        self.write_u8(bank.id(), address, selection);
                        let enabled = self.runtime.user_control_enabled();
                        self.runtime.set_movement_control_enabled(enabled);
                        self.send_movement(MovementCommand::MovementControl { enabled });
                        WaitStatus::Ready
                    }
                    None => {
                        // The choice keeps movement disabled on every poll, even
                        // after a `UC` of another script enabled it.
                        if self.runtime.movement_control_enabled() {
                            self.runtime.set_movement_control_enabled(false);
                            self.send_movement(MovementCommand::MovementControl { enabled: false });
                        }
                        WaitStatus::Blocked
                    }
                }
            }
            GlobalWait::Scroll => {
                wait_bool(self.host.status(FieldOperation::CameraScroll) == OperationStatus::Done)
            }
            GlobalWait::Fade => {
                wait_bool(self.host.status(FieldOperation::Fade) == OperationStatus::Done)
            }
            GlobalWait::MapJump => WaitStatus::Blocked,
            GlobalWait::MovieComplete => wait_bool(self.runtime.signals().movie_complete),
            GlobalWait::MenuComplete => wait_bool(self.runtime.signals().menu_complete),
            GlobalWait::BattleComplete => wait_bool(self.runtime.signals().battle_complete),
        }
    }

    /// Applies a wait evaluation result to a priority context.
    fn apply_wait_status(
        &mut self,
        entity_idx: EntityIndex,
        priority: ScriptPriority,
        status: WaitStatus,
    ) -> bool {
        match status {
            WaitStatus::Blocked => true,
            WaitStatus::Ready => {
                self.entity_mut(&entity_idx).set_wait_at(priority, None);
                false
            }
            WaitStatus::Replace(wait) => {
                self.entity_mut(&entity_idx)
                    .set_wait_at(priority, Some(wait));
                true
            }
        }
    }

    /// Processes a remote-request wait.
    fn process_remote_wait(
        &mut self,
        wait: RemoteWait,
        entity_idx: EntityIndex,
        _priority: ScriptPriority,
    ) -> WaitStatus {
        match wait {
            RemoteWait::RequestStart {
                entity,
                priority: remote_priority,
                script_slot,
                wait_for_completion,
            } => {
                if !self.try_start_remote_request(
                    entity.clone(),
                    remote_priority,
                    script_slot,
                    entity_idx,
                ) {
                    return WaitStatus::Blocked;
                }

                if wait_for_completion {
                    return WaitStatus::Replace(WaitCondition::script_complete(
                        entity,
                        remote_priority,
                    ));
                }

                WaitStatus::Ready
            }
            RemoteWait::ScriptComplete {
                entity,
                priority: remote_priority,
            } => {
                if self
                    .entity(&entity)
                    .is_priority_busy_for_remote_requester(remote_priority, entity_idx)
                {
                    return WaitStatus::Blocked;
                }

                WaitStatus::Ready
            }
        }
    }
}
