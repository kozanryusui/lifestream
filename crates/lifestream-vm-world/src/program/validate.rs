//! Checks expression depth across reachable world control flow.
//!
//! Each directory entry starts with depth zero. Assignment retains its native
//! extra unspecified slot; runtime still checks values and interrupt interactions.

use super::WorldProgram;
use crate::opcode::{native::table, operator::Operator, Instruction};

use anyhow::{ensure, Context, Result};
use std::collections::BTreeSet;

/// Propagates stack depth through branches and rejects underflow or overflow.
pub(super) fn stack(program: &WorldProgram) -> Result<usize> {
    let mut pending: Vec<_> = program.entries().map(|(_, pc)| (*pc, 0usize)).collect();
    let mut visited = BTreeSet::new();
    let mut maximum = 0;
    while let Some((pc, depth)) = pending.pop() {
        if pc == 0 || !visited.insert((pc, depth)) {
            continue;
        }
        let decoded = program
            .instructions
            .get(&pc)
            .context("reachable PC has no instruction")?;
        let (pops, pushes) = match &decoded.instruction {
            Instruction::Reset => (depth, 0),
            Instruction::Push { .. } => (0, 1),
            Instruction::Operator(Operator::Assign) => (2, 2),
            Instruction::Operator(operator) => (operator.arity(), 1),
            Instruction::JumpZero(_) | Instruction::Request(_) => (1, 0),
            Instruction::Native(_) => (table::arity(decoded.opcode), 0),
            _ => (0, 0),
        };
        ensure!(
            depth >= pops,
            "stack underflow at {pc:#06x}: {depth} slots, {pops} operands"
        );
        let next_depth = depth - pops + pushes;
        ensure!(
            next_depth <= 4,
            "stack overflow at {pc:#06x}: {next_depth} slots"
        );
        maximum = maximum.max(next_depth);
        match decoded.instruction {
            Instruction::Return => {}
            Instruction::Jump(target) => pending.push((target, next_depth)),
            Instruction::JumpZero(target) => {
                pending.push((target, next_depth));
                pending.push((decoded.next, next_depth));
            }
            _ => pending.push((decoded.next, next_depth)),
        }
    }
    Ok(maximum)
}
