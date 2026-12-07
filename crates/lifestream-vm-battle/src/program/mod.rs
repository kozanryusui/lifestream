//! Compiles script groups and reachable control flow from AI arenas.
//!
//! Programs own immutable instructions at script-relative byte counters. Scripts
//! may share an arena entry or reach bytes beyond a following entry. Compilation
//! rejects control flow into operands and reports unsupported operations.

mod decode;

use crate::instruction::{Instruction, ProgramEntry};

use anyhow::{ensure, Context, Error, Result};
use lifestream_formats::battle::{AiScriptArena, AiScriptEntry};
use std::array;
use std::collections::{BTreeMap, BTreeSet};

/// Identifies a script-kind slot in the zero-through-fifteen group domain.
#[derive(Clone, Copy, Debug)]
pub struct ScriptKind(
    /// Group-owned kind index checked at construction.
    u8,
);

impl TryFrom<u16> for ScriptKind {
    /// Reports a kind outside the sixteen-entry group domain.
    type Error = Error;

    /// Checks an incoming script kind before retaining it for execution.
    fn try_from(value: u16) -> Result<Self> {
        ensure!(value < 16, "AI script kind {value} exceeds fifteen");
        Ok(Self(value as u8))
    }
}

impl From<&ScriptKind> for usize {
    /// Converts the kind into its group-table index.
    fn from(kind: &ScriptKind) -> Self {
        usize::from(kind.0)
    }
}

impl From<&ScriptKind> for u8 {
    /// Converts the kind into its command argument.
    fn from(kind: &ScriptKind) -> Self {
        kind.0
    }
}

/// Owns group selection and typed AI scripts for an arena.
#[derive(Debug)]
pub struct BattleProgram {
    /// Source-ordered group/kind selectors containing arena-relative entry offsets.
    pub(crate) groups: Vec<Option<[Option<usize>; 16]>>,
    /// Distinct script entries compiled once and retained for the program lifetime.
    pub(crate) scripts: BTreeMap<usize, BattleScript>,
}

/// Owns reachable instructions for an AI script entry.
#[derive(Debug)]
pub struct BattleScript {
    /// Arena-relative source byte offset used by listings and diagnostics.
    pub source_offset: usize,
    /// Reachable instructions keyed by script-relative byte counter.
    pub(crate) instructions: BTreeMap<usize, ProgramEntry>,
}

impl BattleProgram {
    /// Compiles reachable instructions for every declared group and script kind.
    ///
    /// [`AiScriptArena`] supplies checked entries. Shared entries reference the
    /// same [`BattleScript`]. Unsupported operations or invalid branches return
    /// an error before the program can be invoked.
    pub fn compile(arena: AiScriptArena) -> Result<Self> {
        let mut groups = Vec::new();
        let mut scripts = BTreeMap::new();
        for (group_index, group) in arena.groups.into_iter().enumerate() {
            let Some(group) = group else {
                groups.push(None);
                continue;
            };
            let mut entries = array::from_fn(|_| None);
            for (kind, entry) in group.entries.into_iter().enumerate() {
                let AiScriptEntry::Entry { offset } = entry else {
                    continue;
                };
                if let std::collections::btree_map::Entry::Vacant(e) = scripts.entry(offset) {
                    let script = compile_script(&arena.bytes, offset).with_context(|| {
                        format!("AI group {group_index}, kind {kind}, entry {offset:#x}")
                    })?;
                    e.insert(script);
                }
                let entry = entries
                    .get_mut(kind)
                    .context("AI script kind exceeds group")?;
                *entry = Some(offset);
            }
            groups.push(Some(entries));
        }
        Ok(Self { groups, scripts })
    }

    /// Resolves an in-domain group and kind to its declared script.
    pub fn script(&self, group: usize, kind: usize) -> Option<&BattleScript> {
        let offset = self.groups.get(group)?.as_ref()?.get(kind)?.as_ref()?;
        self.scripts.get(offset)
    }

    /// Iterates present group/kind selectors and their scripts in source order.
    pub fn entries(&self) -> impl Iterator<Item = (usize, usize, &BattleScript)> {
        self.groups
            .iter()
            .enumerate()
            .flat_map(move |(index, group)| {
                group.iter().flat_map(move |entries| {
                    entries
                        .iter()
                        .enumerate()
                        .filter_map(move |(kind, offset)| {
                            offset
                                .as_ref()
                                .and_then(|offset| self.scripts.get(offset))
                                .map(|script| (index, kind, script))
                        })
                })
            })
    }
}

impl BattleScript {
    /// Iterates reachable instructions in source byte-counter order.
    pub fn listing(&self) -> impl Iterator<Item = (usize, &ProgramEntry)> {
        self.instructions.iter().map(|(pc, entry)| (*pc, entry))
    }
}

/// Decodes the instruction at script-relative byte counter `pc` of `bytes`.
///
/// `bytes` starts at the script entry. Decompilers read entries linearly
/// with it, including instructions that no branch reaches.
pub fn decode_instruction(bytes: &[u8], pc: usize) -> Result<ProgramEntry> {
    decode::instruction(bytes, pc)
}

/// Follows reachable branches from a script entry while checking instruction extents.
fn compile_script(bytes: &[u8], offset: usize) -> Result<BattleScript> {
    let bytes = bytes.get(offset..).context("AI entry exceeds arena")?;
    let mut instructions = BTreeMap::new();
    let mut operands = BTreeSet::new();
    let mut pending = vec![0];
    while let Some(pc) = pending.pop() {
        if instructions.contains_key(&pc) {
            continue;
        }
        ensure!(
            !operands.contains(&pc),
            "AI branch enters operand at {pc:#x}"
        );
        let decoded =
            decode::instruction(bytes, pc).with_context(|| format!("AI byte counter {pc:#x}"))?;
        for operand in pc.saturating_add(1)..decoded.next {
            ensure!(
                !instructions.contains_key(&operand),
                "AI operand overlaps instruction at {operand:#x}"
            );
            operands.insert(operand);
        }
        match &decoded.instruction {
            Instruction::Jump { target } => pending.push(usize::from(*target)),
            Instruction::JumpZero { target } | Instruction::JumpNotEqual { target } => {
                pending.push(usize::from(*target));
                pending.push(decoded.next);
            }
            Instruction::End => {}
            _ => pending.push(decoded.next),
        }
        instructions.insert(pc, decoded);
    }
    Ok(BattleScript {
        source_offset: offset,
        instructions,
    })
}
