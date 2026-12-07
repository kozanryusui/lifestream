//! Locates field script sites and the conditions that guard them.
//!
//! Field entities share a script arena. A site belongs to the script whose
//! entry offset is the highest one at or before the site. The conditions of a
//! site are the conditional jumps of its script that skip over it:
//!
//! - An `IF` before the site that jumps past the site runs the site only when
//!   its condition holds.
//! - An `IF` that jumps to an `else` block that contains the site, where the
//!   `then` block ends with a forward jump past the site, runs the site only
//!   when its condition fails.

use lifestream_formats::FLD;
use lifestream_state::BankId;
use lifestream_vm_field::{BankPair, ComparisonOp, FieldOpcode, ParsedArena};
use std::fmt::Write;

/// Describes the script that owns a site.
pub struct Script {
    /// Entity index and name.
    pub entity: String,
    /// Entry slots that start this script.
    pub slots: String,
    /// Byte offset of the script start in the arena.
    pub start: usize,
    /// Byte offset after the script end in the arena.
    pub end: usize,
}

/// Returns the script that contains the byte offset.
pub fn script_of(field: &FLD, offset: usize) -> Option<Script> {
    let mut starts: Vec<usize> = field
        .entities
        .iter()
        .flat_map(|entity| entity.script_entry_offsets.iter().flatten())
        .map(|offset| usize::from(*offset))
        .collect();
    starts.sort_unstable();
    starts.dedup();
    let start = starts
        .iter()
        .rev()
        .find(|start| **start <= offset)
        .copied()?;
    let end = starts
        .iter()
        .find(|next| **next > start)
        .copied()
        .unwrap_or(field.script_arena.len());

    // The lowest entity index that starts a script here owns it.
    let (entity_index, entity) = field.entities.iter().enumerate().find(|(_, entity)| {
        entity
            .script_entry_offsets
            .iter()
            .flatten()
            .any(|entry| usize::from(*entry) == start)
    })?;
    let slots: Vec<String> = entity
        .script_entry_offsets
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.is_some_and(|entry| usize::from(entry) == start))
        .map(|(slot, _)| slot.to_string())
        .collect();
    Some(Script {
        entity: format!("{entity_index}({})", entity.name),
        slots: slots.join(","),
        start,
        end,
    })
}

/// Returns the opcode indices of a script in arena order.
pub fn script_pcs(arena: &ParsedArena, script: &Script) -> Vec<usize> {
    (0..arena.len())
        .filter(|pc| {
            arena
                .get(*pc)
                .is_some_and(|(offset, _)| *offset >= script.start && *offset < script.end)
        })
        .collect()
}

/// Returns the jump target byte offset of the opcode at `pc`.
pub fn jump_target(arena: &ParsedArena, pc: usize) -> Option<usize> {
    let (offset, opcode) = arena.get(pc)?;
    let size = arena.opcode_size(pc)?;
    opcode.jump_target(*offset, size).ok().flatten()
}

/// Returns the conditions under which the site at byte offset `site` runs.
pub fn conditions(arena: &ParsedArena, pcs: &[usize], site: usize) -> Vec<String> {
    let mut result = Vec::new();
    for (position, pc) in pcs.iter().enumerate() {
        let Some((offset, opcode)) = arena.get(*pc) else {
            continue;
        };
        if *offset >= site {
            break;
        }
        let Some(condition) = describe_condition(opcode) else {
            continue;
        };
        let Some(target) = jump_target(arena, *pc) else {
            continue;
        };
        if target > site {
            result.push(condition);
            continue;
        }
        if target <= *offset {
            continue;
        }
        // The site lies after the jump target. It is in an `else` block when
        // the opcode before the target jumps forward past the site.
        let before_target = pcs[position..]
            .iter()
            .take_while(|candidate| {
                arena
                    .get(**candidate)
                    .is_some_and(|(candidate_offset, _)| *candidate_offset < target)
            })
            .last();
        let Some(before_target) = before_target else {
            continue;
        };
        let is_forward_jump = arena.get(*before_target).is_some_and(|(_, opcode)| {
            matches!(opcode, FieldOpcode::JmpF { .. } | FieldOpcode::JmpFl { .. })
        });
        if is_forward_jump && jump_target(arena, *before_target).is_some_and(|end| end > site) {
            result.push(format!("not({condition})"));
        }
    }
    result
}

/// Formats the condition of a conditional jump opcode.
fn describe_condition(opcode: &FieldOpcode) -> Option<String> {
    match opcode {
        FieldOpcode::IfUb {
            banks,
            address,
            value,
            comparison,
            ..
        }
        | FieldOpcode::IfUbL {
            banks,
            address,
            value,
            comparison,
            ..
        } => Some(compare(
            banks,
            u16::from(*address),
            i32::from(*value),
            comparison,
        )),
        FieldOpcode::IfSw {
            banks,
            address,
            value,
            comparison,
            ..
        }
        | FieldOpcode::IfSwL {
            banks,
            address,
            value,
            comparison,
            ..
        } => Some(compare(banks, *address, i32::from(*value), comparison)),
        FieldOpcode::IfUw {
            banks,
            address,
            value,
            comparison,
            ..
        }
        | FieldOpcode::IfUwL {
            banks,
            address,
            value,
            comparison,
            ..
        } => Some(compare(banks, *address, i32::from(*value), comparison)),
        FieldOpcode::IfKey { .. }
        | FieldOpcode::IfKeyOn { .. }
        | FieldOpcode::IfKeyOff { .. }
        | FieldOpcode::IfPrTyQ { .. }
        | FieldOpcode::IfMemBq { .. } => Some(format!("{opcode:?}")),
        _ => None,
    }
}

/// Formats a comparison of a bank variable with a value.
fn compare(banks: &BankPair, address: u16, value: i32, comparison: &ComparisonOp) -> String {
    let mut text = format!("{:?}[{address}]", banks.high());
    let value_text = if matches!(banks.low(), BankId::Literal) {
        value.to_string()
    } else {
        format!("{:?}[{value}]", banks.low())
    };
    let _ = match comparison {
        ComparisonOp::BitSet => write!(text, " bit{value_text} set"),
        ComparisonOp::BitNotSet => write!(text, " bit{value_text} clear"),
        ComparisonOp::Equal => write!(text, " == {value_text}"),
        ComparisonOp::NotEqual => write!(text, " != {value_text}"),
        ComparisonOp::GreaterThan => write!(text, " > {value_text}"),
        ComparisonOp::LessThan => write!(text, " < {value_text}"),
        ComparisonOp::GreaterEqual => write!(text, " >= {value_text}"),
        ComparisonOp::LessEqual => write!(text, " <= {value_text}"),
        other => write!(text, " {other:?} {value_text}"),
    };
    text
}
