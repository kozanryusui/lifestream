//! Owns the four-slot expression stack and lazy operand values.
//!
//! References resolve when consumed, so selected-entity changes affect later
//! reads. Assignment's unspecified slot is explicit and cannot be consumed.

mod execute;
mod memory;
mod operand;

use anyhow::{ensure, Context, Result};

/// Retains an expression value without resolving references early.
#[derive(Debug, Clone)]
pub(crate) enum Value {
    /// Supplies a computed signed 32-bit immediate.
    Immediate(
        /// Wrapping arithmetic result or zero-extended source literal.
        i32,
    ),
    /// Supplies an operand whose bank and width are interpreted when consumed.
    Operand {
        /// Original opcode tag including bank and access-width bits.
        tag: u16,
        /// Unsigned literal, byte/bit address, or system-variable index.
        payload: u16,
    },
    /// Represents the extra slot left by assignment without inventing a value.
    Unspecified,
}

/// Owns checked expression slots shared across all event contexts.
#[derive(Debug, Default)]
pub(crate) struct Stack {
    /// Slots in push order, never more than four entries.
    pub values: Vec<Value>,
}

impl Stack {
    /// Pushes a value while rejecting native stack overflow behavior.
    pub(crate) fn push(&mut self, value: Value) -> Result<()> {
        ensure!(self.values.len() < 4, "world expression stack overflow");
        self.values.push(value);
        Ok(())
    }

    /// Removes a tagged operand without resolving it against the current selection.
    pub(crate) fn pop(&mut self) -> Result<Value> {
        self.values
            .pop()
            .context("world expression stack underflow")
    }
}
