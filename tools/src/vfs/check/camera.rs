//! Reports typed camera-bank coverage and terminal opcode inventories.
//!
//! The compatibility scanner supplies VFS paths. Production parsing checks bank
//! pointers and operands; this inspection counts lane programs and terminal stops
//! so early decoding stops remain visible in corpus verification.

use super::report::CheckOutcome;

use anyhow::Result;
use lifestream_formats::battle::{CameraActor, CameraBank, CameraInstruction};
use lifestream_vfs::{VFSPath, VFS};
use std::collections::BTreeMap;

/// Reports camera bank parsing and lane instruction inventories.
pub(super) fn check(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    let result = (|| -> Result<()> {
        let bank: CameraBank = vfs.get_parsed(path)?;
        let mut opcodes = BTreeMap::new();
        let mut stops = BTreeMap::new();
        let mut anchors = Vec::new();
        let mut mapped = Vec::new();
        for (index, pair) in bank.ordinary.iter().enumerate() {
            let entries = pair
                .eye
                .iter()
                .chain(&pair.focus)
                .flat_map(|script| &script.entries);
            for entry in entries {
                if matches!(entry.instruction, CameraInstruction::ActorAnchor { .. })
                    && !anchors.contains(&index)
                {
                    anchors.push(index);
                }
                if matches!(&entry.instruction, CameraInstruction::Motion { point, .. } if matches!(point.actor, CameraActor::Mapped(_)))
                    && !mapped.contains(&index)
                {
                    mapped.push(index);
                }
            }
        }
        for pair in bank.ordinary.iter().chain([&bank.result]) {
            for script in pair.eye.iter().chain(&pair.focus) {
                for entry in &script.entries {
                    if let Some(opcode) = entry.opcode {
                        *opcodes.entry(opcode).or_insert(0usize) += 1;
                    }
                    if let CameraInstruction::Stop { opcode } = &entry.instruction {
                        *stops.entry(*opcode).or_insert(0usize) += 1;
                    }
                }
            }
        }
        println!(
            "{}: {} ordinary cameras, {} lane programs, opcodes={opcodes:x?}, stops={stops:x?}",
            path.filename(),
            bank.ordinary.len(),
            (bank.ordinary.len() + 1) * 6
        );
        println!("  header-anchor cameras={anchors:?}, occurrence-mapped cameras={mapped:?}");
        Ok(())
    })();
    match result {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}
