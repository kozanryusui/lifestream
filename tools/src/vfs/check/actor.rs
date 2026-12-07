//! Inspects actor instruction widths and marker availability across stream entries.
//!
//! Physical pointer ranges bound these listings. Runtime decoding retains the
//! member arena and wrapping byte counter; this scan reports structural coverage.

use anyhow::{ensure, Context, Result};
use lifestream_formats::battle::{
    actor_byte, decode_actor_instruction, scan_actor_marker, ActorControl, ActorInstruction,
    ActorScripts, StreamSlot,
};
use std::collections::BTreeSet;
use std::ops::Bound;

/// Counts distinct stream entries and decoded instruction sites in a member.
pub(super) struct ActorStreamStats {
    /// Distinct nonempty main stream entry count supplied by the member.
    pub entries: usize,
    /// Fixed instruction sites decoded within physical inspection ranges.
    pub instructions: usize,
}

/// Checks fixed operand boundaries and raw-byte marker searches for each main entry.
pub(super) fn inspect_streams(scripts: &ActorScripts) -> Result<ActorStreamStats> {
    let entries: BTreeSet<_> = scripts
        .streams
        .iter()
        .filter_map(|slot| match slot {
            StreamSlot::Entry { offset } => Some(*offset),
            StreamSlot::Absent | StreamSlot::Empty => None,
        })
        .collect();
    let mut stats = ActorStreamStats {
        entries: entries.len(),
        instructions: 0,
    };
    for entry in &entries {
        let end = match entries
            .range((Bound::Excluded(*entry), Bound::Unbounded))
            .next()
        {
            Some(offset) => *offset,
            None => scripts.bytes.len(),
        };
        let mut pc = 0u8;
        for _ in 0..256 {
            let address = entry
                .checked_add(usize::from(pc))
                .context("inspection address overflow")?;
            if address >= end {
                break;
            }
            let decoded = decode_actor_instruction(&scripts.bytes, *entry, pc)
                .with_context(|| format!("stream {entry:#x}, byte counter {pc:#x}"))?;
            let consumed = decoded.next_pc.wrapping_sub(pc);
            ensure!(
                usize::from(consumed) <= end - address,
                "instruction {:#x} crosses physical stream boundary at {address:#x}",
                decoded.opcode
            );
            stats.instructions += 1;
            if let ActorInstruction::Control { operation } = &decoded.instruction {
                match operation {
                    ActorControl::LoopMarker | ActorControl::RetryPreparation => {
                        scan_actor_marker(&scripts.bytes, *entry, 0, 0xc9)?;
                    }
                    ActorControl::SkipStatusBranch => {
                        scan_actor_marker(&scripts.bytes, *entry, decoded.next_pc, 0xb2)?;
                    }
                    ActorControl::SkipEnemyBranch => {
                        scan_actor_marker(&scripts.bytes, *entry, decoded.next_pc, 0xcd)?;
                    }
                    _ => {}
                }
                match operation {
                    ActorControl::LoopMarker
                    | ActorControl::ReturnIdle
                    | ActorControl::ReturnIdleAlternate
                    | ActorControl::Hold => break,
                    ActorControl::RestartIfToken
                        if actor_byte(&scripts.bytes, *entry, decoded.next_pc)? == 0xc0 =>
                    {
                        break;
                    }
                    _ => {}
                }
            }
            if decoded.next_pc <= pc {
                break;
            }
            pc = decoded.next_pc;
        }
    }
    Ok(stats)
}
