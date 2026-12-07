//! Decodes and encodes native field instructions with their plain operand bytes.
//!
//! The byte layout comes from the field VM's opcode table
//! ([`lifestream_vm_field::opcode_table`]): each opcode has a mnemonic and
//! its operands as named fields of 1 or 2 bytes, little-endian. [`decode`]
//! reads an instruction into plain field values and [`encode`] writes them
//! back, so that every byte of stock code survives a round trip. Two
//! instructions have another shape:
//!
//! | Opcode | Shape |
//! | --- | --- |
//! | `0x0F` (`SPECIAL`) | A sub-opcode byte selects the operands |
//! | `0x28` (`KAWAI`) | A length byte (the instruction length), a sub-opcode byte, then `length - 3` payload bytes |
//!
//! Jump distances stay plain values here; [`super::raise`] and
//! [`super::lower`] convert them to and from labels.

use lifestream_vm_field::opcode_table::{OPCODES, SPECIALS};

use anyhow::{bail, Context, Result};

/// Describes a decoded instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instruction {
    /// Opcode byte.
    pub opcode: u8,
    /// Sub-opcode of `SPECIAL` and `KAWAI`; `None` for other opcodes.
    pub sub: Option<u8>,
    /// Native mnemonic.
    pub mnemonic: &'static str,
    /// Operand values in field order; `KAWAI` has none.
    pub values: Vec<u16>,
    /// Payload bytes of `KAWAI` after its sub-opcode.
    pub payload: Vec<u8>,
    /// Instruction length in bytes.
    pub length: usize,
}

impl Instruction {
    /// Returns the operand fields of the instruction.
    pub fn fields(&self) -> &'static [(&'static str, u8)] {
        match self.opcode {
            0x0F => SPECIALS
                .iter()
                .find(|special| Some(special.byte) == self.sub)
                .map_or(&[], |special| special.fields),
            _ => OPCODES
                .iter()
                .find(|opcode| opcode.byte == self.opcode)
                .map_or(&[], |opcode| opcode.fields),
        }
    }

    /// Returns the value of a named operand.
    pub fn value(&self, name: &str) -> Option<u16> {
        self.fields()
            .iter()
            .position(|(field, _)| *field == name)
            .and_then(|index| self.values.get(index).copied())
    }
}

/// Decodes the instruction at byte `pc` of `bytes`.
pub fn decode(bytes: &[u8], pc: usize) -> Result<Instruction> {
    let opcode = *bytes.get(pc).context("instruction outside the code")?;
    let byte = |offset: usize| -> Result<u8> {
        bytes
            .get(pc + offset)
            .copied()
            .with_context(|| format!("instruction {opcode:#04x} at {pc:#x} is cut off"))
    };
    if opcode == 0x28 {
        let length = byte(1)?;
        if length < 3 {
            bail!("KAWAI at {pc:#x} has length {length}");
        }
        let sub = byte(2)?;
        let payload = (3..usize::from(length))
            .map(&byte)
            .collect::<Result<Vec<u8>>>()?;
        return Ok(Instruction {
            opcode,
            sub: Some(sub),
            mnemonic: "KAWAI",
            values: Vec::new(),
            payload,
            length: usize::from(length),
        });
    }
    let (sub, row, start) = match opcode {
        0x0F => {
            let sub = byte(1)?;
            let row = SPECIALS
                .iter()
                .find(|special| special.byte == sub)
                .with_context(|| format!("SPECIAL sub-opcode {sub:#04x} at {pc:#x} is unused"))?;
            (Some(sub), row, 2)
        }
        _ => {
            let row = OPCODES
                .iter()
                .find(|row| row.byte == opcode)
                .with_context(|| format!("opcode {opcode:#04x} at {pc:#x} is unused"))?;
            (None, row, 1)
        }
    };
    let mut values = Vec::with_capacity(row.fields.len());
    let mut offset = start;
    for (_, width) in row.fields {
        let value = match width {
            1 => u16::from(byte(offset)?),
            _ => u16::from_le_bytes([byte(offset)?, byte(offset + 1)?]),
        };
        values.push(value);
        offset += usize::from(*width);
    }
    Ok(Instruction {
        opcode,
        sub,
        mnemonic: row.mnemonic,
        values,
        payload: Vec::new(),
        length: offset,
    })
}

/// Appends the bytes of an instruction.
pub fn encode(instruction: &Instruction, out: &mut Vec<u8>) -> Result<()> {
    out.push(instruction.opcode);
    if instruction.opcode == 0x28 {
        let length =
            u8::try_from(instruction.payload.len() + 3).context("KAWAI payload too long")?;
        out.push(length);
        out.push(instruction.sub.unwrap_or(0));
        out.extend_from_slice(&instruction.payload);
        return Ok(());
    }
    if let Some(sub) = instruction.sub {
        out.push(sub);
    }
    let fields = instruction.fields();
    if fields.len() != instruction.values.len() {
        bail!(
            "{} has {} operands, not {}",
            instruction.mnemonic,
            fields.len(),
            instruction.values.len()
        );
    }
    for ((_, width), value) in fields.iter().zip(&instruction.values) {
        match width {
            1 => out.push(u8::try_from(*value).context("operand exceeds a byte")?),
            _ => out.extend_from_slice(&value.to_le_bytes()),
        }
    }
    Ok(())
}
