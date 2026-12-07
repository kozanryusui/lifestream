//! Compiles event resources into immutable instructions at original word PCs.
//!
//! Directory order and duplicate keys remain intact. Reachability excludes padding;
//! validation rejects branches into operands and expression stack violations.

mod decode;
mod validate;

use crate::opcode::{DecodedInstruction, Instruction};

use anyhow::{ensure, Context, Result};
use lifestream_formats::world::{
    events::{key::WorldEventKey, WorldEventRecord},
    WorldEvents,
};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU16;

/// Owns validated code and the ordered native event directory.
#[derive(Debug)]
pub struct WorldProgram {
    /// Original event records; word PC zero remains inactive.
    pub(crate) directory: Vec<(u16, u16)>,
    /// Decoded instructions keyed by their original word address.
    pub(crate) instructions: BTreeMap<u16, DecodedInstruction>,
    /// Maximum statically reachable expression depth, bounded by four slots.
    pub maximum_stack: usize,
}

impl WorldProgram {
    /// Compiles all active entries and validates reachable instruction and stack boundaries.
    pub fn compile(events: WorldEvents) -> Result<Self> {
        let directory: Vec<_> = events
            .directory
            .into_iter()
            .map(|record| match record {
                WorldEventRecord::Sentinel => (0, 0),
                WorldEventRecord::Unused => (0xffff, 0),
                WorldEventRecord::Event { key, entry } => {
                    (u16::from(&key), entry.map_or(0, |pc| pc.get()))
                }
            })
            .collect();
        let mut pending: Vec<_> = directory
            .iter()
            .map(|(_, pc)| *pc)
            .filter(|pc| *pc != 0)
            .collect();
        let mut instructions = BTreeMap::new();
        let mut operands = BTreeSet::new();
        while let Some(pc) = pending.pop() {
            if pc == 0 || instructions.contains_key(&pc) {
                continue;
            }
            ensure!(!operands.contains(&pc), "branch into operand at {pc:#06x}");
            let decoded = decode::instruction(&events.words, pc)
                .with_context(|| format!("word PC {pc:#06x}"))?;
            for operand in pc + 1..decoded.next {
                ensure!(
                    !instructions.contains_key(&operand),
                    "operand overlaps instruction at {operand:#06x}"
                );
                operands.insert(operand);
            }
            match decoded.instruction {
                Instruction::Jump(target) => pending.push(target),
                Instruction::JumpZero(target) => {
                    pending.push(target);
                    pending.push(decoded.next);
                }
                Instruction::Return => {}
                _ => pending.push(decoded.next),
            }
            instructions.insert(pc, decoded);
        }
        let mut program = Self {
            directory,
            instructions,
            maximum_stack: 0,
        };
        program.maximum_stack = validate::stack(&program)?;
        Ok(program)
    }

    /// Resolves the first matching directory record after the format sentinel.
    /// Duplicate event keys use source order rather than a search-algorithm-dependent winner.
    pub fn entry(&self, key: &WorldEventKey) -> Option<NonZeroU16> {
        let key = u16::from(key);
        let entries = self.directory.get(1..)?;
        let index = entries.partition_point(|(candidate, _)| *candidate < key);
        let (found, pc) = entries.get(index)?;
        (*found == key).then_some(*pc).and_then(NonZeroU16::new)
    }

    /// Iterates validated instructions in original word-address order without permitting mutation.
    pub fn listing(&self) -> impl Iterator<Item = (u16, &DecodedInstruction)> {
        self.instructions
            .iter()
            .map(|(pc, instruction)| (*pc, instruction))
    }

    /// Iterates original event keys and nonzero word PCs in directory order.
    pub fn entries(&self) -> impl Iterator<Item = &(u16, u16)> {
        self.directory.iter().filter(|(_, pc)| *pc != 0)
    }
}
