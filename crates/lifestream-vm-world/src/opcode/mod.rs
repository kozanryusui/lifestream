//! Defines typed world instructions while retaining original word addresses.
//!
//! Compilation owns operand decoding. Execution interprets lazy references and
//! delegates native physical operations through the host interface.

pub mod native;
pub mod operator;

use native::NativeOpcode;
use operator::Operator;

/// Represents a decoded world wordcode operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Instruction {
    /// Clears the global expression stack, opcode 0x100.
    Reset,
    /// Pushes a lazy tagged operand, opcodes 0x101 through 0x1ff.
    Push {
        /// Original operand tag, retained because read/write bank interpretation differs.
        tag: u16,
        /// Unsigned payload interpreted as a literal, address, or system index.
        payload: u16,
    },
    /// Evaluates a typed expression operation.
    Operator(
        /// Expression semantics and stack arity.
        Operator,
    ),
    /// Branches to an absolute word PC, opcode 0x200.
    Jump(
        /// Word target; zero deactivates the executing context.
        u16,
    ),
    /// Pops a condition and branches when zero, opcode 0x201.
    JumpZero(
        /// Word target; zero deactivates the executing context.
        u16,
    ),
    /// Returns from an interrupt or yields to a continuation, opcode 0x203.
    Return,
    /// Requests an event and yields, including opcode 0x202's fallback.
    Request(
        /// Event byte computed by wrapping opcode minus 0x204.
        u8,
    ),
    /// Invokes a supported native command.
    Native(
        /// Native command identity; [`native::table`] holds the word's argument count.
        NativeOpcode,
    ),
    /// Preserves a native default branch that consumes nothing and continues.
    NoOp(
        /// Original unhandled native opcode at or above 0x300.
        u16,
    ),
}

/// Associates an instruction with its source and fallthrough word addresses.
#[derive(Debug, Clone)]
pub struct DecodedInstruction {
    /// Original opcode word from the resource.
    pub opcode: u16,
    /// Word PC immediately after this instruction and its encoded operands.
    pub next: u16,
    /// Typed instruction decoded from the source wordcode.
    pub instruction: Instruction,
}
