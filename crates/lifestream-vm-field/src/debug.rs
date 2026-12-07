//! Read-only field VM snapshots for host debug displays.
//!
//! This module translates private VM runtime state into owned values that the
//! host can render without borrowing script execution internals. The
//! snapshots are diagnostic data only. They do not provide mutation paths and
//! they exclude the trailing dummy entity slot.

use crate::{
    entity::{EntityIndex, EntitySlot},
    script::{ScriptPriority, ENTITY_PRIORITY_COUNT},
    vm::FieldVM,
    wait_condition::{
        GlobalWait, JumpWaitTarget, LocalWait, MoveWaitTarget, RemoteWait, WaitCondition,
    },
};

/// Entity identifier used by debug snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityDebugIdentity {
    /// Slot index in VM entity-table units.
    pub slot: usize,
    /// Source entity name from the loaded field script section.
    pub name: String,
}

/// Completion latch state displayed for a VM entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityCompletionDebugSnapshot {
    /// Movement completion latch consumed by movement waits.
    pub movement_complete: bool,
    /// Display-offset completion latch consumed by display-offset waits.
    pub display_offset_complete: bool,
    /// Ladder completion latch consumed by ladder waits.
    pub ladder_complete: bool,
    /// Turn completion latch consumed by turn waits.
    pub turn_complete: bool,
    /// Animation completion latch consumed by animation waits.
    pub animation_complete: bool,
    /// KAWAI completion latch consumed by model-effect waits.
    pub kawai_complete: bool,
}

/// Script context state displayed for a busy entity priority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityScriptDebugSnapshot {
    /// Priority index in VM priority units where `0` is highest priority and `7` is main priority.
    pub priority: u8,
    /// Active script slot in field script units, or [`None`] when only a wait remains.
    pub script_slot: Option<u8>,
    /// Current opcode index in the parsed script arena, or [`None`] while the context waits.
    pub program_counter: Option<usize>,
    /// Active wait condition that blocks this priority, or [`None`] while an opcode can run.
    pub wait: Option<WaitConditionDebugSnapshot>,
    /// Entity that requested this script through a remote request, when present.
    pub remote_requester: Option<EntityDebugIdentity>,
}

/// Wait condition displayed for a busy script priority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitConditionDebugSnapshot {
    /// Waits for a field-frame countdown.
    Frames {
        /// Remaining duration in field frames.
        remaining_frames: u16,
    },
    /// Waits for scripted movement completion.
    Movement {
        /// MOVE-family target that armed this wait.
        target: MoveWaitTargetDebugSnapshot,
        /// Opcode index retried when the movement wait is canceled.
        retry_pc: usize,
    },
    /// Waits for jump completion.
    Jump {
        /// JUMP target that armed this wait.
        target: JumpWaitTargetDebugSnapshot,
        /// Opcode index retried when the jump wait is canceled.
        retry_pc: usize,
    },
    /// Waits for display-offset interpolation completion.
    DisplayOffset,
    /// Waits for ladder movement completion.
    Ladder {
        /// Opcode index retried when the ladder wait is canceled.
        retry_pc: usize,
    },
    /// Waits for scripted turn completion.
    Turn,
    /// Waits for animation completion.
    Animation,
    /// Waits for KAWAI model-effect completion.
    KawaiAnimation,
    /// Waits for a dialog window to close.
    DialogClosed {
        /// Dialog window slot in field UI units.
        window: u8,
    },
    /// Waits for an ASK dialog selection.
    AskSelection {
        /// Dialog window slot in field UI units.
        window: u8,
        /// Memory bank selector written when the selection resolves.
        bank: String,
        /// Bank-local byte address written when the selection resolves.
        address: u8,
    },
    /// Waits for camera scrolling completion.
    Scroll,
    /// Waits for field fade completion.
    Fade,
    /// Waits for a map jump that replaces the VM before this wait resolves.
    MapJump,
    /// Waits for movie playback completion.
    MovieComplete,
    /// Waits for menu completion.
    MenuComplete,
    /// Waits for battle completion.
    BattleComplete,
    /// Waits for a remote script priority to accept a request.
    RequestStart {
        /// Target entity identity in VM entity-table units.
        entity: EntityDebugIdentity,
        /// Remote request priority in VM priority units.
        priority: u8,
        /// Requested script slot in field script units.
        script_slot: u8,
        /// Whether the requester remains blocked until the remote script completes.
        wait_for_completion: bool,
    },
    /// Waits for a remote script priority to finish.
    ScriptComplete {
        /// Target entity identity in VM entity-table units.
        entity: EntityDebugIdentity,
        /// Remote request priority in VM priority units.
        priority: u8,
    },
}

/// MOVE-family target displayed for a movement wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveWaitTargetDebugSnapshot {
    /// Fixed field-world coordinate target.
    Position {
        /// Target X coordinate in field units.
        x: i16,
        /// Target Y coordinate in field units.
        y: i16,
    },
    /// Dynamic entity target.
    Entity {
        /// Target entity identity in VM entity-table units.
        entity: EntityDebugIdentity,
    },
}

/// JUMP target displayed for a jump wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JumpWaitTargetDebugSnapshot {
    /// Target X coordinate in field units.
    pub x: i16,
    /// Target Y coordinate in field units.
    pub y: i16,
    /// Target walkmesh triangle id in raw field data units.
    pub walkmesh: u16,
}

/// Entity state displayed by host debug UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityDebugSnapshot {
    /// Entity selector used by host-facing VM APIs.
    pub entity: EntityIndex,
    /// Entity identity in VM entity-table units.
    pub identity: EntityDebugIdentity,
    /// Whether talk and contact interactions may target this entity.
    pub interactive: bool,
    /// Collision radius in raw script units.
    pub collision_radius: u16,
    /// Base animation speed in raw internal units.
    pub animation_speed_base: u16,
    /// Completion latches owned by this entity.
    pub completion: EntityCompletionDebugSnapshot,
    /// Busy script priorities for this entity, ordered from priority `0` through priority `7`.
    pub scripts: Vec<EntityScriptDebugSnapshot>,
}

impl EntityDebugIdentity {
    /// Builds a debug identity from a validated VM entity selector.
    pub(crate) fn from_entity_index(entity: &EntityIndex) -> Self {
        Self {
            slot: entity.as_usize(),
            name: entity.name().to_string(),
        }
    }
}

impl EntityCompletionDebugSnapshot {
    /// Builds a completion snapshot from VM entity latch state.
    fn from_slot(slot: &EntitySlot) -> Self {
        Self {
            movement_complete: slot.runtime.completion.movement_complete,
            display_offset_complete: slot.runtime.completion.display_offset_complete,
            ladder_complete: slot.runtime.completion.ladder_complete,
            turn_complete: slot.runtime.completion.turn_complete,
            animation_complete: slot.runtime.completion.animation_complete,
            kawai_complete: slot.runtime.completion.kawai_complete,
        }
    }
}

impl EntityScriptDebugSnapshot {
    /// Builds script snapshots for busy priorities owned by an entity.
    fn busy_contexts(slot: &EntitySlot) -> Vec<Self> {
        let mut contexts = Vec::new();
        for priority_index in 0..ENTITY_PRIORITY_COUNT {
            let priority = ScriptPriority::from_u8(priority_index as u8);
            let context = slot.runtime.context(priority);
            if context.current_pc().is_none() && context.wait().is_none() {
                continue;
            }
            contexts.push(Self {
                priority: priority.as_u8(),
                script_slot: context.current_script().map(|script| script.as_u8()),
                program_counter: context.current_pc(),
                wait: context
                    .wait()
                    .map(WaitConditionDebugSnapshot::from_wait_condition),
                remote_requester: context
                    .remote_requester_entity()
                    .map(EntityDebugIdentity::from_entity_index),
            });
        }
        contexts
    }
}

impl WaitConditionDebugSnapshot {
    /// Builds a debug wait snapshot from an internal VM wait condition.
    fn from_wait_condition(wait: &WaitCondition) -> Self {
        match wait {
            WaitCondition::Local(local) => Self::from_local_wait(local),
            WaitCondition::Global(global) => Self::from_global_wait(global),
            WaitCondition::Remote(remote) => Self::from_remote_wait(remote),
        }
    }

    /// Builds a debug wait snapshot from an entity-local wait.
    fn from_local_wait(wait: &LocalWait) -> Self {
        match wait {
            LocalWait::Frames { remaining, .. } => Self::Frames {
                remaining_frames: *remaining,
            },
            LocalWait::Movement { target, retry_pc } => Self::Movement {
                target: MoveWaitTargetDebugSnapshot::from_move_wait_target(target),
                retry_pc: *retry_pc,
            },
            LocalWait::Jump { target, retry_pc } => Self::Jump {
                target: JumpWaitTargetDebugSnapshot::from_jump_wait_target(target),
                retry_pc: *retry_pc,
            },
            LocalWait::DisplayOffset => Self::DisplayOffset,
            LocalWait::Ladder { retry_pc } => Self::Ladder {
                retry_pc: *retry_pc,
            },
            LocalWait::Turn => Self::Turn,
            LocalWait::Animation { .. } => Self::Animation,
            LocalWait::KawaiAnimation => Self::KawaiAnimation,
        }
    }

    /// Builds a debug wait snapshot from a VM-global wait.
    fn from_global_wait(wait: &GlobalWait) -> Self {
        match wait {
            GlobalWait::DialogClosed { window, .. } => Self::DialogClosed {
                window: window.as_u8(),
            },
            GlobalWait::AskSelection {
                window,
                bank,
                address,
                ..
            } => Self::AskSelection {
                window: window.as_u8(),
                bank: format!("{:?}", bank.id()),
                address: *address,
            },
            GlobalWait::Scroll => Self::Scroll,
            GlobalWait::Fade => Self::Fade,
            GlobalWait::MapJump => Self::MapJump,
            GlobalWait::MovieComplete => Self::MovieComplete,
            GlobalWait::MenuComplete => Self::MenuComplete,
            GlobalWait::BattleComplete => Self::BattleComplete,
        }
    }

    /// Builds a debug wait snapshot from a remote request wait.
    fn from_remote_wait(wait: &RemoteWait) -> Self {
        match wait {
            RemoteWait::RequestStart {
                entity,
                priority,
                script_slot,
                wait_for_completion,
            } => Self::RequestStart {
                entity: EntityDebugIdentity::from_entity_index(entity),
                priority: (*priority).as_u8(),
                script_slot: (*script_slot).as_u8(),
                wait_for_completion: *wait_for_completion,
            },
            RemoteWait::ScriptComplete { entity, priority } => Self::ScriptComplete {
                entity: EntityDebugIdentity::from_entity_index(entity),
                priority: (*priority).as_u8(),
            },
        }
    }
}

impl MoveWaitTargetDebugSnapshot {
    /// Builds a debug target snapshot from an internal move wait target.
    fn from_move_wait_target(target: &MoveWaitTarget) -> Self {
        match target {
            MoveWaitTarget::Position { x, y } => Self::Position { x: *x, y: *y },
            MoveWaitTarget::Entity { entity } => Self::Entity {
                entity: EntityDebugIdentity::from_entity_index(entity),
            },
        }
    }
}

impl JumpWaitTargetDebugSnapshot {
    /// Builds a debug target snapshot from an internal jump wait target.
    fn from_jump_wait_target(target: &JumpWaitTarget) -> Self {
        Self {
            x: target.x,
            y: target.y,
            walkmesh: target.walkmesh,
        }
    }
}

impl EntityDebugSnapshot {
    /// Builds an entity snapshot from a validated VM entity selector and slot.
    pub(crate) fn from_slot(entity: EntityIndex, slot: &EntitySlot) -> Self {
        Self {
            identity: EntityDebugIdentity::from_entity_index(&entity),
            entity,
            interactive: slot.interactive(),
            collision_radius: slot.collision_radius(),
            animation_speed_base: slot.animation_speed_base(),
            completion: EntityCompletionDebugSnapshot::from_slot(slot),
            scripts: EntityScriptDebugSnapshot::busy_contexts(slot),
        }
    }
}

impl FieldVM {
    /// Returns debug snapshots for regular entities in entity-table order.
    ///
    /// The trailing dummy entity slot is omitted because it is an internal
    /// fallback target for out-of-range script indices.
    pub fn entity_debug_snapshots(&self) -> Vec<EntityDebugSnapshot> {
        self.runtime
            .entities()
            .regular_indices()
            .map(|entity| {
                let slot = self.runtime.entities().slot(&entity);
                EntityDebugSnapshot::from_slot(entity, slot)
            })
            .collect()
    }
}
