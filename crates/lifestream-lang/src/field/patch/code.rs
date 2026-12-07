//! Converts the code of a field entity to operations with labels and back.
//!
//! The code of an entity is one list of operations in script section order.
//! Every jump target and every slot start gets a label, so operations can be
//! inserted or removed without breaking jumps. Encoding lays the list out
//! again, widens jumps whose distance does not fit their short form, and
//! returns the slot offsets.

use crate::field::convert;
use crate::field::lower::Op;
use crate::field::opcodes::{self, Instruction};
use crate::field::raise::decode_all;

use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::iter;

/// Number of entry slots of an entity.
pub const SLOT_COUNT: usize = 32;

/// Lists the jump mnemonics with a short (1-byte) and a long (2-byte) form.
const JUMP_FORMS: &[(&str, &str)] = &[
    ("JMPF", "JMPFL"),
    ("JMPB", "JMPBL"),
    ("IFUB", "IFUBL"),
    ("IFSW", "IFSWL"),
    ("IFUW", "IFUWL"),
];

/// Lists the jump mnemonics that have only a short form.
const SHORT_JUMPS: &[&str] = &["IFKEY", "IFKEYON", "IFKEYOFF", "IFPRTYQ", "IFMEMBQ"];

/// Holds the code of an entity as operations with labels.
pub struct EntityOps {
    /// Operations in code order.
    pub ops: Vec<Op>,
    /// Label of each slot start; `None` for a slot without an offset.
    pub slots: [Option<usize>; SLOT_COUNT],
    /// Next unused label id.
    pub next_label: usize,
}

/// Returns the short and long form of a jump mnemonic, or `None` for other mnemonics.
fn jump_forms(mnemonic: &str) -> Option<(&'static str, Option<&'static str>)> {
    if let Some((short, long)) = JUMP_FORMS
        .iter()
        .find(|(short, long)| *short == mnemonic || *long == mnemonic)
    {
        return Some((short, Some(long)));
    }
    SHORT_JUMPS
        .iter()
        .find(|short| **short == mnemonic)
        .map(|short| (*short, None))
}

/// Returns the instruction in another jump form with the same condition
/// operands and a jump distance of 0.
///
/// The label of the jump holds its target. A decoded long distance does not
/// fit the short form, which then would measure no bytes during the layout.
fn in_form(instruction: &Instruction, mnemonic: &str) -> Result<Instruction> {
    let mut form = convert::jump(mnemonic).with_context(|| format!("no jump form {mnemonic}"))?;
    if form.fields().len() != instruction.values.len() {
        bail!(
            "{} and {mnemonic} have other operands",
            instruction.mnemonic
        );
    }
    form.values = instruction.values.clone();
    if let Some(distance) = form.values.last_mut() {
        *distance = 0;
    }
    Ok(form)
}

/// Returns the code offset that a jump instruction at `pc` targets.
fn jump_target(instruction: &Instruction, pc: usize) -> Option<usize> {
    let (_, width) = instruction.fields().last().copied()?;
    let value = usize::from(instruction.values.last().copied()?);
    match instruction.mnemonic {
        "JMPB" | "JMPBL" => pc.checked_sub(value),
        _ => Some(pc + instruction.length - usize::from(width) + value),
    }
}

/// Decodes the code of an entity.
///
/// `slots` holds the slot offsets relative to the start of `code`. Fails when
/// a jump or a slot leaves the code or lands inside an instruction.
pub fn decode(code: &[u8], slots: &[Option<usize>; SLOT_COUNT]) -> Result<EntityOps> {
    let decoded = decode_all(code)?;
    let boundaries: BTreeSet<usize> = decoded
        .iter()
        .map(|decoded| decoded.pc)
        .chain(iter::once(code.len()))
        .collect();
    let mut targets = BTreeSet::new();
    let mut jumps = HashMap::new();
    for item in &decoded {
        if jump_forms(item.instruction.mnemonic).is_none() {
            continue;
        }
        let target = jump_target(&item.instruction, item.pc)
            .filter(|target| boundaries.contains(target))
            .with_context(|| format!("jump at {:#06x} leaves the entity code", item.pc))?;
        targets.insert(target);
        jumps.insert(item.pc, target);
    }
    for (slot, offset) in slots.iter().enumerate() {
        if let Some(offset) = offset {
            if !boundaries.contains(offset) {
                bail!("slot {slot} at {offset:#06x} is not at an instruction of the entity");
            }
            targets.insert(*offset);
        }
    }
    // Labels are numbered in code order, so the same code gives the same labels.
    let labels: BTreeMap<usize, usize> = targets
        .iter()
        .enumerate()
        .map(|(index, pc)| (*pc, index))
        .collect();

    let mut ops = Vec::with_capacity(decoded.len() + labels.len());
    for item in decoded {
        if let Some(label) = labels.get(&item.pc) {
            ops.push(Op::Mark(*label));
        }
        let Some((short, long)) = jump_forms(item.instruction.mnemonic) else {
            ops.push(Op::Instruction(item.instruction));
            continue;
        };
        let label = jumps
            .get(&item.pc)
            .and_then(|target| labels.get(target))
            .copied()
            .with_context(|| format!("jump at {:#06x} has no label", item.pc))?;
        ops.push(Op::Jump {
            short: in_form(&item.instruction, short)?,
            long: long
                .map(|long| in_form(&item.instruction, long))
                .transpose()?,
            label,
            backward: short == "JMPB",
            span: 0..0,
        });
    }
    if let Some(label) = labels.get(&code.len()) {
        ops.push(Op::Mark(*label));
    }
    let mut slot_labels = [None; SLOT_COUNT];
    for (cell, offset) in slot_labels.iter_mut().zip(slots) {
        *cell = offset.and_then(|offset| labels.get(&offset).copied());
    }
    Ok(EntityOps {
        ops,
        slots: slot_labels,
        next_label: labels.len(),
    })
}

/// Encodes the operations and returns the code and the slot offsets relative to its start.
pub fn encode(entity: &EntityOps) -> Result<(Vec<u8>, [Option<usize>; SLOT_COUNT])> {
    // Jumps start short and become long until every distance fits.
    let mut long: BTreeSet<usize> = BTreeSet::new();
    for _ in 0..64 {
        let mut marks: HashMap<usize, usize> = HashMap::new();
        let mut pc = 0;
        for (index, op) in entity.ops.iter().enumerate() {
            if let Op::Mark(label) = op {
                marks.insert(*label, pc);
            }
            pc += op.length(long.contains(&index));
        }
        let mut changed = false;
        let mut bytes = Vec::with_capacity(pc);
        for (index, op) in entity.ops.iter().enumerate() {
            let wide = long.contains(&index);
            let pc = bytes.len();
            match op {
                Op::Mark(_) => {}
                Op::Instruction(instruction) => opcodes::encode(instruction, &mut bytes)?,
                Op::Jump {
                    short,
                    long: long_form,
                    label,
                    backward,
                    ..
                } => {
                    let form = match (wide, long_form) {
                        (true, Some(long_form)) => long_form,
                        _ => short,
                    };
                    let length = op.length(wide);
                    let field_width = if wide { 2 } else { 1 };
                    let target = marks
                        .get(label)
                        .copied()
                        .with_context(|| format!("jump to missing label {label}"))?;
                    let distance = match backward {
                        true => pc.checked_sub(target),
                        false => target.checked_sub(pc + length - field_width),
                    }
                    .with_context(|| format!("jump at {pc:#06x} goes the wrong way"))?;
                    let limit = if wide { 0xFFFF } else { 0xFF };
                    if distance > limit {
                        if wide || long_form.is_none() {
                            bail!("jump at {pc:#06x} spans {distance} bytes");
                        }
                        long.insert(index);
                        changed = true;
                        // Keeps the positions of this pass right.
                        opcodes::encode(form, &mut bytes)?;
                        continue;
                    }
                    let field = form.fields().last().map_or("jump", |(name, _)| *name);
                    let jump = convert::with_jump(form.clone(), field, distance as u16);
                    opcodes::encode(&jump, &mut bytes)?;
                }
            }
        }
        if changed {
            continue;
        }
        let mut slots = [None; SLOT_COUNT];
        for (cell, label) in slots.iter_mut().zip(&entity.slots) {
            *cell = label.and_then(|label| marks.get(&label).copied());
        }
        return Ok((bytes, slots));
    }
    bail!("the jump widths of the entity do not settle")
}
