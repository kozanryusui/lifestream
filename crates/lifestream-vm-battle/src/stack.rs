//! Bounds invocation-local AI values by their source encoded stack size.
//!
//! Each invocation creates a fresh stack. Typed values preserve descriptor widths
//! and actor masks; capacity follows the source 0x200-byte stack. Failed pushes
//! and underflow leave stack ownership with the terminal invocation fault.

use crate::value::Value;

use anyhow::{ensure, Context, Result};

/// Owns stack values and their encoded byte lengths for an invocation.
#[derive(Default)]
pub(crate) struct Stack {
    /// Values in push order with their quantized source encodings.
    values: Vec<(Value, usize)>,
    /// Current encoded occupancy in bytes, bounded by 0x200.
    bytes: usize,
}

impl Stack {
    /// Quantizes and inserts a value when its encoding fits the source stack.
    pub fn push(&mut self, mut value: Value) -> Result<()> {
        let encoded = value.encode()?;
        let bytes = self
            .bytes
            .checked_add(encoded)
            .context("AI stack size overflow")?;
        ensure!(bytes <= 0x200, "AI stack exceeds its 0x200-byte capacity");
        self.values.try_reserve(1)?;
        self.values.push((value, encoded));
        self.bytes = bytes;
        Ok(())
    }

    /// Removes the top value or reports invocation stack underflow.
    pub fn pop(&mut self) -> Result<Value> {
        let (value, bytes) = self.values.pop().context("AI stack underflow")?;
        self.bytes = self
            .bytes
            .checked_sub(bytes)
            .context("AI stack byte count is inconsistent")?;
        Ok(value)
    }

    /// Borrows the top value without changing encoded occupancy.
    pub fn peek(&self) -> Result<&Value> {
        self.values
            .last()
            .map(|(value, _)| value)
            .context("AI stack underflow")
    }
}
