//! Opcode dispatch entrypoint.
//!
//! [`ReadyVm::execute_one_opcode`] is the central dispatch point for all 256
//! opcodes. It reads the current opcode from the entity's active script state,
//! advances the PC, then delegates to [`CurrentContext::execute_opcode`].
//!
//! [`CurrentContext::execute_opcode`] is generated from opcode definitions via
//! [`crate::opcode::for_each_field_opcode!`], so the dispatch table stays
//! aligned with [`FieldOpcode`] without manual synchronization. The generated
//! match destructures the current opcode once and forwards borrowed typed
//! operands into the matching handler method.
//!
//! # Yield semantics
//!
//! After dispatch, the method returns a [`StepOutcome`] that tells the
//! scheduler whether the entity should yield or continue. Yield behavior comes
//! from two sources:
//!
//! - **Static yields**: [`FieldOpcode::yields`] returns `true` for opcodes
//!   that always yield (e.g. `RET`, `WAIT`, `MOVE`, `MESSAGE`).
//! - **Explicit overrides**: Handlers update the current [`crate::current_context::StepControl`]
//!   through [`CurrentContext`] helpers. This is used by IF-family opcodes
//!   (yield on jump, continue on fall-through) and request opcodes (yield only
//!   when blocking).

use crate::current_context::{CurrentContext, StepOutcome};
use crate::entity::EntityIndex;
use crate::opcode::*;
use crate::script::ScriptPriority;
use crate::vm::ReadyVm;

use log::trace;

macro_rules! generate_execute_opcode {
    (
        $(
            $name:ident { $($field:ident : $ty:ty),* },
        )*
    ) => {
        impl<'vm, 'step> CurrentContext<'vm, 'step> {
            /// Dispatches a decoded opcode to its handler.
            pub(crate) fn execute_opcode(&mut self) {
                match self.opcode() {
                    $(
                        FieldOpcode::$name { $($field),* } => self.$name($($field),*),
                    )*
                }
            }
        }
    };
}

crate::opcode::for_each_field_opcode!(generate_execute_opcode);

impl<'a> ReadyVm<'a> {
    /// Executes an opcode for an entity priority context.
    ///
    /// Conditional handlers can override the static yield behavior by updating
    /// the current step control through [`CurrentContext`] helper methods.
    pub(crate) fn execute_one_opcode(
        &mut self,
        entity_idx: EntityIndex,
        priority: ScriptPriority,
    ) -> StepOutcome {
        // No PC means the entity has no active script. Yield immediately.
        let Some(current_pc) = self.entity(&entity_idx).current_pc_at(priority) else {
            return StepOutcome::Yield;
        };

        // The arena borrow belongs to the loaded field, independently of this
        // step's mutable runtime borrow. Operands can stay borrowed during dispatch.
        let arena = self.arena;
        let Some((_, opcode)) = arena.get(current_pc) else {
            self.entity_mut(&entity_idx).handle_script_end_at(priority);
            return StepOutcome::Yield;
        };

        // Advance PC to the next opcode *before* dispatch. Jump handlers
        // may overwrite this with a different target.
        let next_pc = arena.next_pc(current_pc);
        self.entity_mut(&entity_idx)
            .set_current_pc_at(priority, next_pc);

        trace!(
            "entity {} priority {} opcode {:?}",
            entity_idx,
            priority.as_u8(),
            opcode,
        );

        let step_outcome = {
            let mut current = CurrentContext::new(self, entity_idx, priority, current_pc, opcode);
            current.execute_opcode();
            current.step_outcome()
        };

        step_outcome
    }
}
