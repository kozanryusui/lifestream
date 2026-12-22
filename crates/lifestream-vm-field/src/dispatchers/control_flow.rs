//! Control-flow and script scheduling opcode handlers.
//!
//! This module handles opcodes that affect the program counter, manage
//! inter-entity script requests, and evaluate conditions:
//!
//! - **RET** / **RETTO**: End or redirect the current script.
//! - **REQ** / **REQSW** / **REQEW**: Request a remote entity to run a script.
//!   `REQ` is fire-and-forget, `REQSW` waits for acceptance, `REQEW` waits
//!   for completion.
//! - **PREQ** / **PRQSW** / **PRQEW**: Same as REQ variants but target a
//!   party slot instead of a fixed entity index.
//! - **JMP**: Unconditional forward/backward jumps.
//! - **IF**: Conditional jumps based on memory comparisons or key state.
//!   When the condition is **false**, the jump is taken. When **true**,
//!   execution falls through. Neither path yields.
//! - **WAIT**: Pause for a fixed number of frames.
//! - **IFKEY** / **IFKEYON** / **IFKEYOFF**: Jump based on controller input.

use crate::current_context::CurrentContext;
use crate::handler_macros::handlers;
use crate::opcode::*;
use crate::wait_condition::WaitCondition;
use lifestream_state::FF7Memory;

/// IFKEY mask bit that switches to the alternate VM input-state triplet.
///
/// When the key mask includes `0x0200`, the original interpreter reads from
/// alternate input-state words (one-tick-delayed held keys) instead of the
/// normal held/on/off triplet. Bit 9 is not a real button — it is purely
/// a state-selector flag. This implementation approximates the alternate
/// state by checking `key_on` (rising edge) for that bit.
const IFKEY_EDGE_TRIGGER_MASK: u16 = 0x0200;

handlers!(
    self;
    /// RET: Ends the current priority context.
    ///
    /// Lower-priority contexts can resume afterwards. At main priority, the
    /// main script does not restart: the original stays on this `RET` in every
    /// later frame, and clearing the context has the same visible effect.
    Ret {}  {
        self.end_script();
    },

    /// REQ: Fire-and-forget script request. Starts the target request when its
    /// priority context is idle and continues regardless of acceptance.
    Req {entity: u8, priority_fn: PriorityFunction}  {
        let target_entity = self.to_entity_index(usize::from(*entity));
        let _ = self.try_start_remote_request(
            target_entity,
            priority_fn.priority(),
            priority_fn.function(),
        );
    },

    /// REQSW: Request-and-wait-for-start. If the target's priority slot is
    /// free, the request starts and execution continues. Otherwise,
    /// the caller blocks until the slot opens.
    ReqSw {entity: u8, priority_fn: PriorityFunction}  {
        let target_entity = self.to_entity_index(usize::from(*entity));
        let priority = priority_fn.priority();
        let script_slot = priority_fn.function();
        if self.try_start_remote_request(target_entity.clone(), priority, script_slot) {
            self.continue_now();
            return;
        }

        self.wait(WaitCondition::request_start(
            target_entity,
            priority,
            script_slot,
            false,
        ));
        self.yield_now();
    },

    /// REQEW: Request-and-wait-for-end. Starts the request and blocks the
    /// caller until the target script finishes executing.
    ReqEw {entity: u8, priority_fn: PriorityFunction}  {
        let target_entity = self.to_entity_index(usize::from(*entity));
        let priority = priority_fn.priority();
        let script_slot = priority_fn.function();
        if self.try_start_remote_request(target_entity.clone(), priority, script_slot) {
            self.wait(WaitCondition::script_complete(target_entity, priority));
            self.yield_now();
            return;
        }

        self.wait(WaitCondition::request_start(
            target_entity,
            priority,
            script_slot,
            true,
        ));
        self.yield_now();
    },

    /// PREQ: Like REQ but targets a party slot instead of entity index.
    PReq {party_entity: PartySlot, priority_fn: PriorityFunction}  {
        if let Some(target_entity) = self.party_entity_from_slot(party_entity) {
            let _ = self.try_start_remote_request(
                target_entity,
                priority_fn.priority(),
                priority_fn.function(),
            );
        }
    },

    /// PRQSW: Like REQSW but targets a party slot.
    PrqSw {party_entity: PartySlot, priority_fn: PriorityFunction}  {
        let Some(target_entity) = self.party_entity_from_slot(party_entity) else {
            self.continue_now();
            return;
        };
        let priority = priority_fn.priority();
        let script_slot = priority_fn.function();

        if self.try_start_remote_request(target_entity.clone(), priority, script_slot) {
            self.continue_now();
            return;
        }

        self.wait(WaitCondition::request_start(
            target_entity,
            priority,
            script_slot,
            false,
        ));
        self.yield_now();
    },

    /// PRQEW: Like REQEW but targets a party slot.
    PrqEw {party_entity: PartySlot, priority_fn: PriorityFunction}  {
        let Some(target_entity) = self.party_entity_from_slot(party_entity) else {
            self.continue_now();
            return;
        };
        let priority = priority_fn.priority();
        let script_slot = priority_fn.function();

        if self.try_start_remote_request(target_entity.clone(), priority, script_slot) {
            self.wait(WaitCondition::script_complete(target_entity, priority));
            self.yield_now();
            return;
        }

        self.wait(WaitCondition::request_start(
            target_entity,
            priority,
            script_slot,
            true,
        ));
        self.yield_now();
    },

    /// RETTO: Ends the current script and starts another script of this entity.
    ///
    /// Contexts between the current priority and the target priority end too.
    /// Contexts below the target priority keep their scripts.
    ///
    /// The new script runs in the same frame. Field `zcoal_1`, entity 18,
    /// script 5 depends on this: `look_k` requests it every frame, and its
    /// `RETTO` must reach the `CMOVE` of script 4 before the next request
    /// restarts it, or the train never moves.
    RetTo {priority_fn: PriorityFunction}  {
        let running = self.priority();
        self.current_entity_mut()
            .return_to(&running, priority_fn.priority(), priority_fn.function());
    },

    /// JMPF / SKIP: Unconditional forward jump (short form).
    ///
    /// Control transfers to the parser-resolved jump target and execution
    /// continues from that target in the same frame. Does not yield.
    JmpF {distance: u8}  {
        self.apply_jump();
    },

    /// JMPFL / LSKIP: Unconditional forward jump (long form). Does not yield.
    JmpFl {distance: u16}  {
        self.apply_jump();
    },

    /// JMPB / BACK: Unconditional backward jump (short form).
    ///
    /// Yields the entity for the rest of the frame after the jump.
    JmpB {distance: u8}  {
        self.apply_jump();
    },

    /// JMPBL / LBACK: Unconditional backward jump (long form).
    ///
    /// Yields the entity for the rest of the frame after the jump.
    JmpBl {distance: u16}  {
        self.apply_jump();
    },

    /// IFUB: Unsigned byte conditional. If the comparison is false, the jump
    /// is taken. On true, execution falls through. Neither path yields.
    IfUb {banks: BankPair, address: u8, value: u8, comparison: ComparisonOp, jump: u8}  {
        if !eval_if_u8(self.memory(), banks, *address, *value, comparison) {
            self.apply_jump();
        }
    },

    /// IFUBL: Unsigned byte conditional (long-jump form of `IFUB`).
    ///
    /// If the comparison is false, the jump is taken. On true, execution
    /// falls through. Neither path yields.
    IfUbL {banks: BankPair, address: u8, value: u8, comparison: ComparisonOp, jump: u16}  {
        if !eval_if_u8(self.memory(), banks, *address, *value, comparison) {
            self.apply_jump();
        }
    },

    /// IFSW: Signed 16-bit conditional.
    ///
    /// If the comparison is false, the jump is taken. On true, execution
    /// falls through. Neither path yields.
    IfSw {banks: BankPair, address: u16, value: i16, comparison: ComparisonOp, jump: u8}  {
        if !eval_if_i16(self.memory(), banks, *address, *value, comparison) {
            self.apply_jump();
        }
    },

    /// IFSWL: Signed 16-bit conditional (long-jump form of `IFSW`).
    ///
    /// If the comparison is false, the jump is taken. On true, execution
    /// falls through. Neither path yields.
    IfSwL {banks: BankPair, address: u16, value: i16, comparison: ComparisonOp, jump: u16}  {
        if !eval_if_i16(self.memory(), banks, *address, *value, comparison) {
            self.apply_jump();
        }
    },

    /// IFUW: Unsigned 16-bit conditional.
    ///
    /// If the comparison is false, the jump is taken. On true, execution
    /// falls through. Neither path yields.
    IfUw {banks: BankPair, address: u16, value: u16, comparison: ComparisonOp, jump: u8}  {
        if !eval_if_u16(self.memory(), banks, *address, *value, comparison) {
            self.apply_jump();
        }
    },

    /// IFUWL: Unsigned 16-bit conditional (long-jump form of `IFUW`).
    ///
    /// If the comparison is false, the jump is taken. On true, execution
    /// falls through. Neither path yields.
    IfUwL {banks: BankPair, address: u16, value: u16, comparison: ComparisonOp, jump: u16}  {
        if !eval_if_u16(self.memory(), banks, *address, *value, comparison) {
            self.apply_jump();
        }
    },

    /// WAIT: Pause execution for a fixed number of field frames.
    ///
    /// A script start that preempts the entity restarts the full countdown.
    Wait {frames: u16}  {
        let retry_pc = self.executing_pc();
        self.wait(WaitCondition::frames(*frames, retry_pc));
    },

    /// IFKEY: Jump when none of the masked keys are currently pressed.
    ///
    /// When the mask includes `0x0200`, the original switches to an alternate
    /// VM input-state triplet. Those bits are matched against `key_on`
    /// instead of held `key_state`. Does not yield.
    IfKey {key_mask: u16, jump: u8}  {
        let held_mask = *key_mask & !IFKEY_EDGE_TRIGGER_MASK;
        let edge_mask = *key_mask & IFKEY_EDGE_TRIGGER_MASK;
        let effective_key_state = (self.host_input().key_state & held_mask)
            | (self.host_input().key_on & edge_mask);
        self.if_key(*key_mask, effective_key_state);
    },

    /// IFKEYON: Jump when none of the masked keys were pressed this frame.
    /// Does not yield.
    IfKeyOn {key_mask: u16, jump: u8}  {
        self.if_key(*key_mask, self.host_input().key_on);
    },

    /// IFKEYOFF: Jump when none of the masked keys were released this frame.
    /// Does not yield.
    IfKeyOff {key_mask: u16, jump: u8}  {
        self.if_key(*key_mask, self.host_input().key_off);
    },

    /// IFPRTYQ: Jumps if the character is absent from the field party without yielding.
    IfPrTyQ {character: CharacterId, jump: u8}  {
        if !self.memory()
            .field_party_members()
            .iter()
            .any(|member| member == character) {
            self.apply_jump();
        }
    },

    /// IFMEMBQ: Jump if character is NOT available (not yet recruited).
    /// Does not yield.
    IfMemBq {character: CharacterId, jump: u8}  {
        let character = self.memory().seat(*character);
        if !self.memory().is_character_available(&character) {
            self.apply_jump();
        }
    },

);

impl<'vm, 'step> CurrentContext<'vm, 'step> {
    /// Shared key-check logic for IFKEY/IFKEYON/IFKEYOFF.
    ///
    /// Jumps when none of the masked key bits are set in the provided state.
    /// Otherwise execution continues on the fallthrough path. Does not yield.
    fn if_key(&mut self, key_mask: u16, key_state: u16) {
        if (key_state & key_mask) == 0 {
            self.apply_jump();
            return;
        }

        self.continue_now();
    }
}

fn eval_if_u8(
    memory: &FF7Memory,
    banks: &BankPair,
    address: u8,
    value: u8,
    comparison: &ComparisonOp,
) -> bool {
    let lhs = i32::from(memory.read_u8(banks.high(), address));
    let rhs = i32::from(memory.read_u8(banks.low(), value));
    evaluate_comparison(comparison, lhs, rhs)
}

fn eval_if_i16(
    memory: &FF7Memory,
    banks: &BankPair,
    address: u16,
    value: i16,
    comparison: &ComparisonOp,
) -> bool {
    let lhs = i32::from(memory.read_i16(banks.high(), address as i16));
    let rhs = i32::from(memory.read_i16(banks.low(), value));
    evaluate_comparison(comparison, lhs, rhs)
}

fn eval_if_u16(
    memory: &FF7Memory,
    banks: &BankPair,
    address: u16,
    value: u16,
    comparison: &ComparisonOp,
) -> bool {
    let lhs = i32::from(memory.read_u16(banks.high(), address));
    let rhs = i32::from(memory.read_u16(banks.low(), value));
    evaluate_comparison(comparison, lhs, rhs)
}

fn evaluate_comparison(comparison: &ComparisonOp, lhs: i32, rhs: i32) -> bool {
    match comparison {
        ComparisonOp::Equal => lhs == rhs,
        ComparisonOp::NotEqual => lhs != rhs,
        ComparisonOp::GreaterThan => lhs > rhs,
        ComparisonOp::LessThan => lhs < rhs,
        ComparisonOp::GreaterEqual => lhs >= rhs,
        ComparisonOp::LessEqual => lhs <= rhs,
        ComparisonOp::BitAnd => ((lhs as u32) & (rhs as u32)) != 0,
        ComparisonOp::BitXor => ((lhs as u32) ^ (rhs as u32)) != 0,
        ComparisonOp::BitOr => ((lhs as u32) | (rhs as u32)) != 0,
        ComparisonOp::BitSet => match bit_mask(rhs) {
            Some(mask) => ((lhs as u32) & mask) != 0,
            None => false,
        },
        ComparisonOp::BitNotSet => match bit_mask(rhs) {
            Some(mask) => ((lhs as u32) & mask) == 0,
            None => false,
        },
    }
}

fn bit_mask(bit_index: i32) -> Option<u32> {
    let shift = u32::try_from(bit_index).ok()?;
    1u32.checked_shl(shift)
}
