//! Per-entity execution state for the field VM.

use super::definition::EntityDefinition;
use super::index::EntityIndex;
use super::runtime::EntityRuntime;
use crate::command::EntityOperationKind;
use crate::script::{
    ParsedArena, ScriptIndex, ScriptPriority, ENTITY_PRIORITY_COUNT, MAIN_SCRIPT_PRIORITY,
};
use crate::wait_condition::{GlobalWait, LocalWait, WaitCondition};

use anyhow::Result;
use lifestream_formats::fld::ENTITY_SCRIPT_COUNT;
use lifestream_types::WindowId;
use std::sync::Arc;

/// Per-entity execution owner combining immutable metadata and mutable state.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EntitySlot {
    definition: EntityDefinition,
    pub(crate) runtime: EntityRuntime,
}

impl EntitySlot {
    /// Builds an [`EntitySlot`] and splits script slot `0` into init/main sections.
    pub(crate) fn new(
        name: String,
        entrypoints: [usize; ENTITY_SCRIPT_COUNT],
        arena: &ParsedArena,
    ) -> Result<Self> {
        Ok(Self {
            definition: EntityDefinition::new(name, entrypoints, arena)?,
            runtime: EntityRuntime::new(),
        })
    }

    /// Returns the immutable field name of this entity.
    pub(crate) fn name(&self) -> &Arc<str> {
        self.definition.name()
    }

    /// Sets whether this entity is currently interactive.
    pub(crate) fn set_interactive(&mut self, interactive: bool) {
        self.runtime.interactive = interactive;
    }

    /// Returns whether this entity is currently interactive.
    pub(crate) fn interactive(&self) -> bool {
        self.runtime.interactive
    }

    /// Returns the collision (push) radius in raw script units.
    pub(crate) fn collision_radius(&self) -> u16 {
        self.runtime.collision_radius
    }

    /// Sets the collision (push) radius in raw script units.
    pub(crate) fn set_collision_radius(&mut self, radius: u16) {
        self.runtime.collision_radius = radius;
    }

    /// Returns the base animation speed in raw internal units.
    pub(crate) fn animation_speed_base(&self) -> u16 {
        self.runtime.animation_speed_base
    }

    /// Sets the base animation speed in raw internal units.
    /// Written by ASPED and read by clipped animation opcodes.
    pub(crate) fn set_animation_speed_base(&mut self, speed: u16) {
        self.runtime.animation_speed_base = speed;
    }

    /// Returns the per-animation speed factor for an animation index.
    /// Returns `1` when the animation index is out of range or no model
    /// has been assigned yet.
    pub(crate) fn animation_speed_factor(&self, animation: u8) -> u16 {
        self.runtime
            .animation_speed_factors
            .get(usize::from(animation))
            .cloned()
            .unwrap_or(1)
    }

    /// Replaces the per-animation speed factors with the given slice.
    /// Called when the `Char` opcode assigns a model to this entity.
    pub(crate) fn set_animation_speed_factors(&mut self, factors: &[u16]) {
        self.runtime.animation_speed_factors = factors.to_vec();
    }

    /// Returns the opcode-index entrypoint for a script slot without starting
    /// execution. Used by the trigger dispatcher to inspect whether the first
    /// opcode is `RET` before committing to a dispatch.
    pub(crate) fn script_entrypoint(&self, script_slot: ScriptIndex) -> usize {
        if script_slot.as_index() == 0 {
            self.definition.main_entrypoint
        } else {
            self.definition.entrypoint(script_slot)
        }
    }

    /// Starts a script slot at the given priority context.
    pub(crate) fn start_script_at_priority(
        &mut self,
        script_slot: ScriptIndex,
        priority: ScriptPriority,
    ) {
        let entrypoint = if script_slot.as_index() == 0 {
            self.definition.main_entrypoint
        } else {
            self.definition.entrypoint(script_slot)
        };

        let context = self.runtime.context_mut(priority);
        context.current_script = Some(script_slot);
        context.current_pc = Some(entrypoint);
        context.wait = None;
        context.remote_requester_entity = None;
    }

    /// Starts the init section of script slot `0` at main priority.
    pub(crate) fn start_init_script(&mut self) {
        let main_priority = ScriptPriority::from_u8(MAIN_SCRIPT_PRIORITY);
        let context = self.runtime.context_mut(main_priority);
        context.current_script = Some(ScriptIndex::from_u8(0));
        context.current_pc = Some(self.definition.init_entrypoint);
        context.wait = None;
        context.remote_requester_entity = None;
    }

    /// Returns the highest active priority, if any.
    pub(crate) fn highest_active_priority(&self) -> Option<ScriptPriority> {
        for priority_index in 0..ENTITY_PRIORITY_COUNT {
            let context = &self.runtime.contexts[priority_index];
            if context.current_pc.is_some() || context.wait.is_some() {
                return Some(ScriptPriority::from_u8(priority_index as u8));
            }
        }

        None
    }

    /// Returns current PC for a priority context.
    pub(crate) fn current_pc_at(&self, priority: ScriptPriority) -> Option<usize> {
        self.runtime.context(priority).current_pc
    }

    /// Sets current PC for a priority context.
    pub(crate) fn set_current_pc_at(&mut self, priority: ScriptPriority, pc: Option<usize>) {
        self.runtime.context_mut(priority).current_pc = pc;
    }

    /// Returns wait condition for a priority context.
    pub(crate) fn wait_at(&self, priority: ScriptPriority) -> Option<&WaitCondition> {
        self.runtime.context(priority).wait.as_ref()
    }

    /// Sets wait condition for a priority context.
    pub(crate) fn set_wait_at(&mut self, priority: ScriptPriority, wait: Option<WaitCondition>) {
        self.runtime.context_mut(priority).wait = wait;
    }

    /// Restarts the `MESSAGE` and `ASK` waits of this entity for `window` after a window reset.
    ///
    /// Each such context runs its dialog opcode again, which shows the text anew.
    pub(crate) fn restart_dialog_waits(&mut self, window: &WindowId) {
        for context in &mut self.runtime.contexts {
            let retry_pc = match &context.wait {
                Some(WaitCondition::Global(GlobalWait::DialogClosed {
                    window: waited,
                    retry_pc: Some(retry_pc),
                })) if waited == window => *retry_pc,
                Some(WaitCondition::Global(GlobalWait::AskSelection {
                    window: waited,
                    retry_pc,
                    ..
                })) if waited == window => *retry_pc,
                _ => continue,
            };
            context.current_pc = Some(retry_pc);
            context.wait = None;
        }
    }

    /// Returns whether a script of this entity waits in a blocking one-shot animation opcode.
    pub(crate) fn waits_in_one_shot_animation(&self) -> bool {
        self.runtime.contexts.iter().any(|context| {
            matches!(
                context.wait,
                Some(WaitCondition::Local(LocalWait::Animation {
                    retry_pc: Some(_)
                }))
            )
        })
    }

    /// Restarts the blocking one-shot animation waits of this entity after an `ANIMB` break.
    ///
    /// Each such context runs its one-shot opcode again when it resumes, which
    /// plays the clip from its first frame. `ANIMW` waits stay; the caller marks
    /// the animation complete so they pass.
    pub(crate) fn restart_animation_waits(&mut self) {
        for context in &mut self.runtime.contexts {
            let Some(WaitCondition::Local(LocalWait::Animation {
                retry_pc: Some(retry_pc),
            })) = &context.wait
            else {
                continue;
            };
            context.current_pc = Some(*retry_pc);
            context.wait = None;
        }
    }

    /// Clears active script execution state for the given priority.
    pub(crate) fn handle_script_end_at(&mut self, priority: ScriptPriority) {
        self.runtime.context_mut(priority).clear();
    }

    /// Ends the `running` script and starts `script_slot` at `target` for `RETTO`.
    ///
    /// The contexts between `running` and `target` end too. Contexts below
    /// `target` keep their scripts and resume when the new script returns.
    /// When `target` equals `running`, the new script keeps the requester of
    /// the ended script, so a `REQEW` caller waits until the new script ends.
    pub(crate) fn return_to(
        &mut self,
        running: &ScriptPriority,
        target: ScriptPriority,
        script_slot: ScriptIndex,
    ) {
        let running_index = (*running).as_index();
        let target_index = target.as_index();
        let requester = self
            .runtime
            .context(*running)
            .remote_requester_entity
            .clone();
        self.handle_script_end_at(*running);
        for priority_index in (running_index + 1)..target_index {
            self.handle_script_end_at(ScriptPriority::from_u8(priority_index as u8));
        }
        self.start_script_at_priority(script_slot, target);
        if target_index == running_index {
            self.runtime.context_mut(target).remote_requester_entity = requester;
        }
    }

    /// Accepts a script request at the given priority.
    pub(crate) fn accept_request(
        &mut self,
        priority: ScriptPriority,
        script_slot: ScriptIndex,
        remote_requester_entity: EntityIndex,
    ) -> bool {
        if self.is_priority_busy(priority) {
            return false;
        }

        self.restart_preempted_frame_waits(&priority);
        self.start_script_at_priority(script_slot, priority);
        self.runtime.context_mut(priority).remote_requester_entity = Some(remote_requester_entity);
        true
    }

    /// Restarts the `WAIT` countdowns of this entity when a script starts above every active priority.
    ///
    /// The entity owns one countdown, and a preempting script start clears it.
    /// A preempted context therefore runs its `WAIT` opcode again with the full
    /// duration when it resumes. Field `junone7`, entity 6, script 10 relies on
    /// this: after a hit reaction, its slap loop restarts at frame 0 and its
    /// 30-frame wait restarts with it, so the slap sound and Tifa's hit stay on
    /// the impact frame.
    pub(crate) fn restart_preempted_frame_waits(&mut self, priority: &ScriptPriority) {
        let preempts = self
            .highest_active_priority()
            .is_some_and(|active| (*priority).as_index() < active.as_index());
        if !preempts {
            return;
        }
        for context in &mut self.runtime.contexts {
            let Some(WaitCondition::Local(LocalWait::Frames { retry_pc, .. })) = &context.wait
            else {
                continue;
            };
            context.current_pc = Some(*retry_pc);
            context.wait = None;
        }
    }

    /// Returns local operation waits preempted by the current active priority.
    pub(crate) fn preempted_local_operations(&self) -> Vec<EntityOperationKind> {
        let Some(active) = self.highest_active_priority() else {
            return Vec::new();
        };

        let active_index = active.as_index();
        let mut operations = Vec::new();
        for priority_index in (active_index + 1)..ENTITY_PRIORITY_COUNT {
            let context = &self.runtime.contexts[priority_index];
            let Some(WaitCondition::Local(wait)) = &context.wait else {
                continue;
            };
            let Some(operation) = wait.operation_kind() else {
                continue;
            };
            if !operations.iter().any(|existing| existing == &operation) {
                operations.push(operation);
            }
        }
        operations
    }

    /// Cancels lower-priority waits for the given operation and restores their retry PC.
    pub(crate) fn cancel_preempted_local_operation(&mut self, operation: &EntityOperationKind) {
        let Some(active) = self.highest_active_priority() else {
            return;
        };

        let active_index = active.as_index();
        for priority_index in (active_index + 1)..ENTITY_PRIORITY_COUNT {
            let context = &mut self.runtime.contexts[priority_index];
            let Some(WaitCondition::Local(wait)) = &context.wait else {
                continue;
            };
            if wait.operation_kind().as_ref() != Some(operation) {
                continue;
            }
            let retry_pc = match wait {
                LocalWait::Movement { retry_pc, .. }
                | LocalWait::Jump { retry_pc, .. }
                | LocalWait::Ladder { retry_pc } => *retry_pc,
                LocalWait::Frames { .. }
                | LocalWait::DisplayOffset
                | LocalWait::Turn
                | LocalWait::Animation { .. }
                | LocalWait::KawaiAnimation => continue,
            };
            context.current_pc = Some(retry_pc);
            context.wait = None;
        }
    }

    /// Returns whether a request priority is currently occupied.
    pub(crate) fn is_priority_busy(&self, priority: ScriptPriority) -> bool {
        let context = self.runtime.context(priority);
        context.current_pc.is_some() || context.wait.is_some()
    }

    /// Returns whether a priority is busy for a specific remote requester.
    pub(crate) fn is_priority_busy_for_remote_requester(
        &self,
        priority: ScriptPriority,
        remote_requester_entity: EntityIndex,
    ) -> bool {
        let context = self.runtime.context(priority);
        if context.current_pc.is_none() && context.wait.is_none() {
            return false;
        }

        context.remote_requester_entity == Some(remote_requester_entity)
    }
}
