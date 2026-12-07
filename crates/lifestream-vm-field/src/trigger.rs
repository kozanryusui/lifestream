//! Host-to-VM trigger request types.
//!
//! The host detects script-trigger conditions (talk, contact, line crossing,
//! etc.) during its movement and input systems and records them as
//! [`TriggerRequest`] values. The VM pulls them through
//! [`FieldHost::triggers`](crate::FieldHost::triggers) at the start of each
//! tick and queues them with [`FieldVM::request_model_trigger`] and
//! [`FieldVM::request_line_trigger`].
//!
//! Each trigger maps to a specific script slot on the target entity and
//! dispatches at priority 1. When multiple triggers target the same entity in
//! the same frame, they are dispatched in arbitration order. A trigger whose
//! target script starts with `RET` (empty script) is skipped without marking
//! the priority busy, allowing lower-ranked triggers to fire instead. This
//! matches the original game's `field_vm_dispatch_script` behavior.
//! The arbitration order matches the original game:
//!
//! 1. Model talk (highest)
//! 2. Model contact
//! 3. Line talk
//! 4. Line contact
//! 5. Line cross
//! 6. Line enter
//! 7. Line leave
//! 8. Line near (lowest)

use crate::entity::EntityIndex;
use crate::script::{ScriptIndex, ScriptPriority};
use crate::vm::FieldVM;

/// A trigger condition that the host detected since the previous VM tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerRequest {
    /// A model entity trigger.
    Model {
        /// Script entity whose script the trigger starts.
        entity: EntityIndex,
        /// Detected condition.
        trigger: ModelEntityTrigger,
    },
    /// A line entity trigger.
    Line {
        /// Script entity whose script the trigger starts.
        entity: EntityIndex,
        /// Detected condition.
        trigger: LineEntityTrigger,
    },
}

/// Trigger types for model entities (NPCs, party members).
///
/// Model entities support two automatic triggers that fire based on
/// player proximity and input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelEntityTrigger {
    /// Talk interaction (script slot 1).
    /// Fires on confirm button press when the player is within talk radius
    /// and facing the entity.
    Talk,
    /// Contact interaction (script slot 2).
    /// Fires when the player's collision radius overlaps the entity.
    Contact,
}

/// Trigger types for line entities (invisible trigger zones).
///
/// Line entities support six automatic triggers based on the player's
/// position and movement relative to the line segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEntityTrigger {
    /// Talk on line (script slot 1).
    /// Fires on confirm button press when the player is near the line
    /// and facing toward it.
    Talk,
    /// Contact/approach (script slot 2).
    /// Fires when the player is near the line and facing toward it.
    Contact,
    /// Cross (script slot 3).
    /// Fires when the player crosses from one side of the line to the other.
    Cross,
    /// Near (script slot 4).
    /// Fires every frame while the player is within the line's proximity
    /// radius. Not cleared after dispatch.
    Near,
    /// Enter (script slot 5).
    /// Fires once when the player enters the line's proximity radius.
    Enter,
    /// Leave (script slot 6).
    /// Fires once when the player leaves the line's proximity radius.
    Leave,
}

/// Result of attempting to queue a trigger request on the VM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerRequestResult {
    /// The trigger was accepted into the queue and will be dispatched
    /// at the start of the next tick.
    Queued,
    /// The target entity already has a script running at priority 1.
    /// The trigger cannot preempt it.
    PriorityBusy,
    /// Reserved for future use. Previously indicated that a higher-rank
    /// trigger superseded this one, but the dispatcher now processes all
    /// triggers and skips empty scripts instead.
    Superseded,
}

/// A trigger request waiting to be dispatched at the start of the next tick.
#[derive(Debug, Clone)]
pub(crate) struct PendingTrigger {
    /// The target entity that will receive the script start.
    pub(crate) entity_index: EntityIndex,
    /// The script slot to start on the target entity.
    pub(crate) script_slot: ScriptIndex,
    /// Arbitration rank for same-entity conflict resolution.
    /// Lower values take priority over higher values.
    pub(crate) arbitration_rank: u8,
}

impl ModelEntityTrigger {
    /// Returns the script slot index for this trigger type.
    pub(crate) fn script_slot(&self) -> ScriptIndex {
        match self {
            Self::Talk => ScriptIndex::from_u8(1),
            Self::Contact => ScriptIndex::from_u8(2),
        }
    }

    /// Returns the arbitration rank for same-entity conflict resolution.
    /// Lower values take priority.
    pub(crate) fn arbitration_rank(&self) -> u8 {
        match self {
            Self::Talk => 0,
            Self::Contact => 1,
        }
    }
}

impl LineEntityTrigger {
    /// Returns the script slot index for this trigger type.
    pub(crate) fn script_slot(&self) -> ScriptIndex {
        match self {
            Self::Talk => ScriptIndex::from_u8(1),
            Self::Contact => ScriptIndex::from_u8(2),
            Self::Cross => ScriptIndex::from_u8(3),
            Self::Near => ScriptIndex::from_u8(4),
            Self::Enter => ScriptIndex::from_u8(5),
            Self::Leave => ScriptIndex::from_u8(6),
        }
    }

    /// Returns the arbitration rank for same-entity conflict resolution.
    /// Lower values take priority. Ranks start at 2 because model entity
    /// triggers occupy ranks 0 and 1.
    pub(crate) fn arbitration_rank(&self) -> u8 {
        match self {
            Self::Talk => 2,
            Self::Contact => 3,
            Self::Cross => 4,
            Self::Enter => 5,
            Self::Leave => 6,
            Self::Near => 7,
        }
    }
}

impl FieldVM {
    /// Queues a model-entity trigger for dispatch at the start of the next
    /// tick.
    ///
    /// The trigger will start the corresponding script slot at priority 1 on
    /// the target entity. If the entity already has a script running at
    /// priority 1, the request is denied. Otherwise the trigger is appended
    /// to the pending queue for ordered dispatch.
    pub fn request_model_trigger(
        &mut self,
        entity: &EntityIndex,
        trigger: ModelEntityTrigger,
    ) -> TriggerRequestResult {
        self.queue_trigger(entity, trigger.script_slot(), trigger.arbitration_rank())
    }

    /// Queues a line-entity trigger for dispatch at the start of the next
    /// tick.
    ///
    /// The trigger will start the corresponding script slot at priority 1 on
    /// the target entity. If the entity already has a script running at
    /// priority 1, the request is denied. Otherwise the trigger is appended
    /// to the pending queue for ordered dispatch.
    pub fn request_line_trigger(
        &mut self,
        entity: &EntityIndex,
        trigger: LineEntityTrigger,
    ) -> TriggerRequestResult {
        self.queue_trigger(entity, trigger.script_slot(), trigger.arbitration_rank())
    }

    /// Appends a trigger to the pending queue. All triggers for the same
    /// entity are kept so that the dispatcher can process them in arbitration
    /// order and skip empty (RET-only) scripts, matching the original game's
    /// `field_vm_dispatch_script` behavior.
    fn queue_trigger(
        &mut self,
        entity: &EntityIndex,
        script_slot: ScriptIndex,
        arbitration_rank: u8,
    ) -> TriggerRequestResult {
        let trigger_priority = ScriptPriority::from_u8(1);

        // Reject if the target entity already has a script running or
        // waiting at priority 1.
        if self
            .runtime
            .entities()
            .slot(entity)
            .is_priority_busy(trigger_priority)
        {
            return TriggerRequestResult::PriorityBusy;
        }

        // The host may run faster than the VM tick rate, so the same
        // trigger type for the same entity can be submitted multiple times
        // before the queue is drained. Deduplicate by entity + script slot.
        let already_queued = self
            .runtime
            .pending_triggers_mut()
            .iter()
            .any(|p| p.entity_index == *entity && p.script_slot == script_slot);

        if already_queued {
            return TriggerRequestResult::Queued;
        }

        self.runtime.pending_triggers_mut().push(PendingTrigger {
            entity_index: entity.clone(),
            script_slot,
            arbitration_rank,
        });

        TriggerRequestResult::Queued
    }
}
