//! Tick execution loop and entity scheduling.
//!
//! Each game frame, the host calls [`FieldVM::tick`] which iterates over all
//! regular entities in index order (excluding the trailing dummy slot). For
//! each entity it:
//!
//! 1. Picks the highest active priority context.
//! 2. Processes wait state for that context.
//! 3. Executes up to [`MAX_OPS_PER_ENTITY_PER_TICK`] opcodes or until yield.
//!
//! The main script is primed during init.
//!
//! The per-entity opcode budget prevents any single entity from monopolizing a
//! frame. Init scripts use a larger budget since they run during field load.

use crate::command::{EntityOperationKind, OperationCommand};
use crate::current_context::StepOutcome;
use crate::entity::EntityIndex;
use crate::opcode::FieldOpcode;
use crate::quirks;
use crate::script::{ScriptIndex, ScriptPriority, ENTITY_PRIORITY_COUNT, MAIN_SCRIPT_PRIORITY};
use crate::trigger::TriggerRequest;
use crate::vm::{FieldVM, ReadyVm};
use crate::FieldHost;

use anyhow::{bail, Result};
use lifestream_state::FF7Memory;
use log::{debug, log_enabled, trace, Level};

/// Maximum opcodes an entity can execute per game frame.
const MAX_OPS_PER_ENTITY_PER_TICK: usize = 8;

/// Maximum opcodes for init scripts (run during field load, not gameplay).
/// Purely a safety measure to prevent infinite loops for buggy scripts.
const MAX_INIT_OPS_PER_ENTITY: usize = 4096;

impl<'a> ReadyVm<'a> {
    /// Runs each entity init script to completion, then primes the main
    /// script for gameplay.
    ///
    /// Init scripts execute synchronously during field load. Wait conditions
    /// are forcibly cleared after each opcode because there is no host loop
    /// to satisfy them during init.
    ///
    /// After the init section finishes, the main-priority pc is set to the
    /// opcode after the `RET` that ended init, so the gameplay scheduler
    /// inherits it directly. This is the first `RET` that init executes, not
    /// the first `RET` in the bytes: init code can jump over a `RET`
    /// (`mds5_dk` entity 3). The original executable does not clear execution
    /// contexts after the init pass.
    /// Returns an error with execution context if an entity exhausts its budget.
    pub(crate) fn run_init_scripts(&mut self) -> Result<()> {
        let main_priority = ScriptPriority::from_u8(MAIN_SCRIPT_PRIORITY);
        let entity_indices: Vec<_> = self.regular_entity_indices().collect();
        for entity_idx in entity_indices {
            self.entity_mut(&entity_idx).start_init_script();

            let mut steps = 0usize;
            let mut last_pc = None;
            while let Some(pc) = self.entity(&entity_idx).current_pc_at(main_priority) {
                if steps >= MAX_INIT_OPS_PER_ENTITY {
                    break;
                }
                steps = steps.saturating_add(1);
                last_pc = Some(pc);
                let _ = self.execute_one_opcode(entity_idx.clone(), main_priority);
                // Force-clear waits since init runs outside the game loop.
                self.entity_mut(&entity_idx)
                    .set_wait_at(main_priority, None);
            }
            if let Some(pc) = self.entity(&entity_idx).current_pc_at(main_priority) {
                bail!(
                    "init budget exhausted: field={} entity={} pc={} byte_offset={:?} limit={}",
                    self.field_name(),
                    entity_idx,
                    pc,
                    self.arena().offset_for_pc(pc),
                    MAX_INIT_OPS_PER_ENTITY
                );
            }

            // Prime the main script for gameplay. The original leaves the pc
            // past the RET that ended init. Other init endings, such as an
            // unresolved jump, keep the static main entrypoint.
            self.entity_mut(&entity_idx)
                .start_script_at_priority(ScriptIndex::from_u8(0), main_priority);
            let main_pc = last_pc
                .filter(|pc| matches!(self.arena().get(*pc), Some((_, FieldOpcode::Ret {}))))
                .and_then(|pc| self.arena().next_pc(pc));
            if let Some(pc) = main_pc {
                self.entity_mut(&entity_idx)
                    .set_current_pc_at(main_priority, Some(pc));
            }
        }
        Ok(())
    }

    /// Executes a VM tick; scripts reach the host through the host.
    ///
    /// Regular entities are processed in index order (0, 1, 2, ...), matching
    /// FF7's original scheduling. The trailing dummy entity slot is excluded
    /// from scheduling and is only used as an out-of-range reference sink.
    pub(crate) fn tick(mut self) {
        self.tick_countdown_timer();

        // Snapshot operation preemption before any script can start remote
        // requests. Field "farm" entity 9 starts priority-6 hold scripts on
        // earlier chocobo entities, so transition detection must run across
        // the whole tick instead of during each entity's own scheduler pass.
        let entity_indices: Vec<_> = self.regular_entity_indices().collect();
        let pre_tick_preempted: Vec<Vec<EntityOperationKind>> = entity_indices
            .iter()
            .map(|idx| self.entity(idx).preempted_local_operations())
            .collect();

        self.log_wait_diagnostics(&entity_indices);

        // Dispatch pending trigger requests before regular execution.
        // Each accepted trigger starts a script at priority 1 on the target
        // entity. Triggers are sorted by arbitration rank and empty scripts
        // (starting with RET) are skipped to allow lower-ranked triggers.
        self.dispatch_pending_triggers();

        for entity_idx in entity_indices.iter() {
            // Execute opcodes up to the per-tick budget. An opcode that
            // yields (returns true) ends this entity's turn early.
            for _ in 0..MAX_OPS_PER_ENTITY_PER_TICK {
                let Some(priority) = self.entity(entity_idx).highest_active_priority() else {
                    break;
                };

                // Only the highest-priority active context can progress. If it
                // is still waiting, lower-priority contexts remain hidden.
                if self.process_wait(entity_idx.clone(), priority) {
                    break;
                }

                if self.entity(entity_idx).current_pc_at(priority).is_none() {
                    continue;
                }

                if matches!(
                    self.execute_one_opcode(entity_idx.clone(), priority),
                    StepOutcome::Yield
                ) {
                    break;
                }
            }
        }

        // Detect operation-cancel transitions after the whole VM tick so
        // remote requests from later entities can cancel earlier entities.
        // Short-lived scripts that RET within the same tick cancel out and do
        // not emit a cancel command.
        for (entity_loop_idx, entity_idx) in entity_indices.iter().enumerate() {
            let before = &pre_tick_preempted[entity_loop_idx];
            let after = self.entity(entity_idx).preempted_local_operations();

            for operation in after.iter() {
                if !before.iter().any(|existing| existing == operation) {
                    self.send_operation(OperationCommand::CancelEntityOperation {
                        entity: entity_idx.clone(),
                        kind: *operation,
                    });
                    self.entity_mut(entity_idx)
                        .cancel_preempted_local_operation(operation);
                }
            }
        }

        quirks::player_control::apply_after_tick(self.runtime, &mut *self.host);

        self.runtime.host_input_mut().reset_transient_flags();
        self.sync_countdown_timer_from_memory();
    }

    /// Logs all active wait conditions at the start of a VM tick.
    ///
    /// This diagnostic scans every regular entity and priority context before
    /// the scheduler processes waits. It reports lower-priority waits too,
    /// because a higher-priority script can hide a context that is still
    /// waiting on movement, UI, or remote request completion.
    fn log_wait_diagnostics(&self, entity_indices: &[EntityIndex]) {
        if !log_enabled!(Level::Debug) {
            return;
        }

        for entity_idx in entity_indices {
            for priority_index in 0..ENTITY_PRIORITY_COUNT {
                let priority = ScriptPriority::from_u8(priority_index as u8);
                let Some(wait) = self.entity(entity_idx).wait_at(priority) else {
                    continue;
                };
                let pc = self.entity(entity_idx).current_pc_at(priority);

                debug!(
                    "VM wait: field={} entity={} priority={} pc={:?} wait={:?}",
                    self.field_name(),
                    entity_idx,
                    priority.as_u8(),
                    pc,
                    wait
                );
            }
        }
    }

    /// Attempts to start a script request on a remote entity priority.
    ///
    /// The remote context records `requester_entity` ownership so `REQEW`
    /// wait checks can distinguish unrelated later requests on the same
    /// target priority.
    pub(crate) fn try_start_remote_request(
        &mut self,
        target_entity: EntityIndex,
        priority: ScriptPriority,
        script_slot: ScriptIndex,
        requester_entity: EntityIndex,
    ) -> bool {
        if self.runtime.entities().is_dummy(&target_entity) {
            // The dummy slot models an invalid target. Accepting immediately
            // keeps REQ* flows non-blocking for out-of-range entities.
            return true;
        }

        self.runtime
            .entities_mut()
            .slot_mut(&target_entity)
            .accept_request(priority, script_slot, requester_entity)
    }

    /// Drains the pending trigger queue and starts scripts at priority 1.
    ///
    /// Dispatches queued triggers in arbitration order.
    ///
    /// For each entity, triggers are processed from highest to lowest
    /// arbitration rank. A trigger whose target script starts with `RET`
    /// (an empty script) is skipped without marking the priority busy,
    /// allowing the next trigger for the same entity to fire. This matches
    /// the original game's `field_vm_dispatch_script` which checks the
    /// first opcode byte before committing.
    fn dispatch_pending_triggers(&mut self) {
        let trigger_priority = ScriptPriority::from_u8(1);
        let mut pending: Vec<_> = self.runtime.pending_triggers_mut().drain(..).collect();

        // Sort by arbitration rank so higher-priority triggers dispatch first.
        pending.sort_by_key(|t| t.arbitration_rank);

        for trigger in &pending {
            let slot = self.runtime.entities_mut().slot_mut(&trigger.entity_index);

            if slot.is_priority_busy(trigger_priority) {
                trace!(
                    "Trigger for entity {} dropped: priority 1 busy",
                    trigger.entity_index
                );
                continue;
            }

            // Check whether the target script starts with RET. The original
            // game skips dispatch for empty scripts so the priority stays
            // free for subsequent triggers on the same entity.
            let entrypoint = slot.script_entrypoint(trigger.script_slot);
            let is_empty = self
                .arena
                .get(entrypoint)
                .map(|(_, opcode)| matches!(opcode, FieldOpcode::Ret {}))
                .unwrap_or(true);

            if is_empty {
                trace!(
                    "Trigger for entity {} script slot {} skipped: empty script (starts with RET)",
                    trigger.entity_index,
                    trigger.script_slot.as_index()
                );
                continue;
            }

            slot.restart_preempted_frame_waits(&trigger_priority);
            slot.start_script_at_priority(trigger.script_slot, trigger_priority);
            trace!(
                "Trigger dispatched: entity {} script slot {}",
                trigger.entity_index,
                trigger.script_slot.as_index()
            );
        }
    }
}

impl FieldVM {
    /// Executes a frame tick against host-owned field memory.
    ///
    /// Scripts read host state through `host` while they run.
    pub fn tick(&mut self, memory: &mut FF7Memory, host: &mut dyn FieldHost) {
        let keys = host.held_keys();
        self.host_input_mut().prepare_for_tick(keys);
        for completion in host.entity_completions() {
            self.apply_entity_completion(completion);
        }
        for signal in host.signals() {
            self.apply_signal(signal);
        }
        for request in host.triggers() {
            let result = match &request {
                TriggerRequest::Model { entity, trigger } => {
                    self.request_model_trigger(entity, *trigger)
                }
                TriggerRequest::Line { entity, trigger } => {
                    self.request_line_trigger(entity, *trigger)
                }
            };
            trace!("Trigger request {request:?}: {result:?}");
        }
        self.ready_vm(memory, host).tick()
    }
}
