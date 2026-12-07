//! Runs straight-line x86 initialisation code of the executable to recover
//! tables that the code builds from immediate operands.
//!
//! Some minigame modules fill their tables with long sequences of `mov`
//! instructions instead of reading them from the data section. The
//! [`Machine`] interprets the small instruction subset these functions use
//! on a copy-on-write view of the executable image and records every byte
//! they write. Generators then read the resulting memory like the image.
//!
//! # Supported instructions
//!
//! | Family | Forms |
//! | --- | --- |
//! | Moves | `mov` register, memory and immediate forms (8, 16 and 32 bit, with the high byte registers), `lea`, `movsd`/`stosd` with `rep`, `movsb` |
//! | Arithmetic | `add`, `sub`, `and`, `or`, `xor`, `inc`, `dec`, `neg`, `not`, `imul` with immediate, `div`, `idiv`, `shl`, `shr`, `sar`, `cdq`, `cmp`, `test` |
//! | Extension | `movzx`, `movsx` |
//! | Control | `push`, `pop`, `call`, `ret`, `jmp`, `jz`, `jnz`, `jl`, `jge`, `jle`, `jg` |
//! | FPU | Decoded and skipped; no table depends on FPU results |
//!
//! Calls run a [`CallHandler`] that the generator supplies; unknown callees
//! return `0` in `EAX`.

use super::image::ExecutableImage;

use anyhow::{bail, ensure, Context, Result};
use std::collections::HashMap;

/// Register index of `EAX`.
const EAX: usize = 0;
/// Register index of `ECX`.
const ECX: usize = 1;
/// Register index of `EDX`.
const EDX: usize = 2;
/// Register index of `ESP`.
const ESP: usize = 4;
/// Register index of `EBP`.
const EBP: usize = 5;
/// Register index of `ESI`.
const ESI: usize = 6;
/// Register index of `EDI`.
const EDI: usize = 7;
/// Initial stack pointer; the stack lies outside every image section.
const STACK_TOP: u32 = 0x1000_0000;
/// Instruction limit of a run, a guard against runaway loops.
const STEP_LIMIT: usize = 1_000_000;

/// Decides the result of a call during emulation.
pub enum CallResult {
    /// Sets `EAX` to the value and continues after the call.
    Return(u32),
    /// Copies `length` bytes from `source` to `target`, then returns `0`.
    Copy {
        /// Target address.
        target: u32,
        /// Source address.
        source: u32,
        /// Byte count.
        length: u32,
    },
    /// Lowers the stack pointer by `EAX` bytes (stack probe) and returns.
    StackProbe,
}

/// Maps a call target and the machine state to a [`CallResult`].
pub type CallHandler<'a> = dyn Fn(u32, &Machine) -> Result<CallResult> + 'a;

/// Holds the emulated registers and the bytes written over the image.
pub struct Machine<'a> {
    /// Executable image that backs unwritten memory.
    image: &'a ExecutableImage,
    /// General registers in encoding order: `EAX, ECX, EDX, EBX, ESP, EBP, ESI, EDI`.
    registers: [u32; 8],
    /// Written bytes by address.
    written: HashMap<u32, u8>,
    /// Operands of the last `cmp`: left and right value.
    compare: (u32, u32),
}

/// Holds a decoded memory or register operand.
#[derive(Clone)]
enum Operand {
    /// Register by encoding index.
    Register(usize),
    /// Memory at an address.
    Memory(u32),
}

impl<'a> Machine<'a> {
    /// Creates a machine over the image with the stack pointer at [`STACK_TOP`].
    pub fn new(image: &'a ExecutableImage) -> Self {
        let mut registers = [0; 8];
        registers[ESP] = STACK_TOP;
        registers[EBP] = STACK_TOP;
        Self {
            image,
            registers,
            written: HashMap::new(),
            compare: (0, 0),
        }
    }

    /// Returns the register value by encoding index.
    pub fn register(&self, index: usize) -> u32 {
        self.registers.get(index).copied().unwrap_or(0)
    }

    /// Returns the byte at `address`: the last write or the image byte, `0`
    /// outside the file-backed sections.
    pub fn byte(&self, address: u32) -> u8 {
        if let Some(byte) = self.written.get(&address) {
            return *byte;
        }
        self.image
            .bytes(address, 1)
            .ok()
            .and_then(|bytes| bytes.first().copied())
            .unwrap_or(0)
    }

    /// Returns `length` bytes from `address`.
    pub fn bytes(&self, address: u32, length: usize) -> Vec<u8> {
        (0..length)
            .map(|offset| self.byte(address.wrapping_add(offset as u32)))
            .collect()
    }

    /// Returns the little-endian value of `size` bytes at `address`.
    pub fn read(&self, address: u32, size: u32) -> u32 {
        (0..size).fold(0, |value, offset| {
            value | u32::from(self.byte(address.wrapping_add(offset))) << (8 * offset)
        })
    }

    /// Returns the little-endian `i16` at `address`.
    pub fn i16(&self, address: u32) -> i16 {
        self.read(address, 2) as u16 as i16
    }

    /// Returns the little-endian `i32` at `address`.
    pub fn i32(&self, address: u32) -> i32 {
        self.read(address, 4) as i32
    }

    /// Writes the low `size` bytes of `value` at `address`.
    pub fn write(&mut self, address: u32, value: u32, size: u32) {
        for offset in 0..size {
            self.written
                .insert(address.wrapping_add(offset), (value >> (8 * offset)) as u8);
        }
    }

    /// Runs the function at `entry` until its `ret`.
    pub fn run(&mut self, entry: u32, handler: &CallHandler) -> Result<()> {
        let mut pc = entry;
        for _ in 0..STEP_LIMIT {
            match self.step(pc, handler)? {
                Some(next) => pc = next,
                None => return Ok(()),
            }
        }
        bail!("emulation of {entry:#x} exceeds {STEP_LIMIT} instructions")
    }

    /// Returns the instruction bytes at `pc`.
    fn code(&self, pc: u32, length: usize) -> Result<Vec<u8>> {
        Ok(self
            .image
            .bytes(pc, length)
            .with_context(|| format!("code at {pc:#x}"))?
            .to_vec())
    }

    /// Decodes a ModR/M operand at `pc`; returns the register field, the
    /// operand and the byte length of ModR/M and displacement.
    fn modrm(&self, pc: u32) -> Result<(usize, Operand, u32)> {
        let code = self.code(pc, 7)?;
        let modrm = code[0];
        let mode = modrm >> 6;
        let reg = usize::from((modrm >> 3) & 7);
        let rm = usize::from(modrm & 7);
        if mode == 3 {
            return Ok((reg, Operand::Register(rm), 1));
        }
        // A SIB byte follows when rm is 4; the displacement follows both.
        let (base, mut length) = if rm == 4 {
            let sib = code[1];
            let scale = 1u32 << (sib >> 6);
            let index = usize::from((sib >> 3) & 7);
            let base = usize::from(sib & 7);
            let scaled = if index == 4 {
                0
            } else {
                self.registers[index].wrapping_mul(scale)
            };
            if base == 5 && mode == 0 {
                let disp = u32::from_le_bytes([code[2], code[3], code[4], code[5]]);
                return Ok((reg, Operand::Memory(scaled.wrapping_add(disp)), 6));
            }
            (self.registers[base].wrapping_add(scaled), 2)
        } else if mode == 0 && rm == 5 {
            let disp = u32::from_le_bytes([code[1], code[2], code[3], code[4]]);
            return Ok((reg, Operand::Memory(disp), 5));
        } else {
            (self.registers[rm], 1)
        };
        let at = length as usize;
        let address = match mode {
            0 => base,
            1 => {
                length += 1;
                base.wrapping_add(i32::from(code[at] as i8) as u32)
            }
            _ => {
                length += 4;
                base.wrapping_add(u32::from_le_bytes([
                    code[at],
                    code[at + 1],
                    code[at + 2],
                    code[at + 3],
                ]))
            }
        };
        Ok((reg, Operand::Memory(address), length))
    }

    /// Returns the value of an operand of `size` bytes.
    fn load(&self, operand: &Operand, size: u32) -> u32 {
        match operand {
            // Byte registers 4..=7 are the high bytes AH, CH, DH and BH.
            Operand::Register(index) if size == 1 && *index >= 4 => {
                (self.registers[*index - 4] >> 8) & 0xff
            }
            Operand::Register(index) => {
                let mask = if size == 4 {
                    u32::MAX
                } else {
                    (1 << (8 * size)) - 1
                };
                self.registers[*index] & mask
            }
            Operand::Memory(address) => self.read(*address, size),
        }
    }

    /// Stores the low `size` bytes of `value` to an operand.
    fn store(&mut self, operand: &Operand, value: u32, size: u32) {
        match operand {
            Operand::Register(index) if size == 1 && *index >= 4 => {
                let register = &mut self.registers[*index - 4];
                *register = (*register & 0xffff_00ff) | ((value & 0xff) << 8);
            }
            Operand::Register(index) => {
                let register = &mut self.registers[*index];
                *register = match size {
                    4 => value,
                    2 => (*register & 0xffff_0000) | (value & 0xffff),
                    _ => (*register & 0xffff_ff00) | (value & 0xff),
                };
            }
            Operand::Memory(address) => self.write(*address, value, size),
        }
    }

    /// Pushes a 32-bit value.
    fn push(&mut self, value: u32) {
        self.registers[ESP] = self.registers[ESP].wrapping_sub(4);
        self.write(self.registers[ESP], value, 4);
    }

    /// Pops a 32-bit value.
    fn pop(&mut self) -> u32 {
        let value = self.read(self.registers[ESP], 4);
        self.registers[ESP] = self.registers[ESP].wrapping_add(4);
        value
    }

    /// Returns whether the condition code `code` (low nibble of `0x7x`) holds
    /// after the last `cmp`.
    fn condition(&self, code: u8) -> Result<bool> {
        let (left, right) = self.compare;
        let (signed_left, signed_right) = (left as i32, right as i32);
        Ok(match code {
            0x2 => left < right,
            0x3 => left >= right,
            0x4 => left == right,
            0x5 => left != right,
            0x6 => left <= right,
            0x7 => left > right,
            0xc => signed_left < signed_right,
            0xd => signed_left >= signed_right,
            0xe => signed_left <= signed_right,
            0xf => signed_left > signed_right,
            _ => bail!("condition {code:#x} is not supported"),
        })
    }

    /// Executes the instruction at `pc`; returns the next `pc` or `None` at `ret`.
    fn step(&mut self, pc: u32, handler: &CallHandler) -> Result<Option<u32>> {
        let mut at = pc;
        let mut size = 4;
        let mut repeat = false;
        loop {
            match self.code(at, 1)?[0] {
                0x66 => size = 2,
                0xf3 => repeat = true,
                _ => break,
            }
            at += 1;
        }
        let opcode = self.code(at, 1)?[0];
        at += 1;
        let imm8 = |machine: &Self, address: u32| -> Result<u32> {
            Ok(i32::from(machine.code(address, 1)?[0] as i8) as u32)
        };
        let imm = |machine: &Self, address: u32, size: u32| -> Result<u32> {
            let bytes = machine.code(address, size as usize)?;
            Ok(bytes.iter().enumerate().fold(0, |value, (index, byte)| {
                value | u32::from(*byte) << (8 * index)
            }))
        };
        match opcode {
            0x50..=0x57 => {
                let value = self.registers[usize::from(opcode - 0x50)];
                self.push(value);
            }
            0x58..=0x5f => {
                let value = self.pop();
                self.registers[usize::from(opcode - 0x58)] = value;
            }
            0x68 => {
                let value = imm(self, at, 4)?;
                self.push(value);
                at += 4;
            }
            0x6a => {
                let value = imm8(self, at)?;
                self.push(value);
                at += 1;
            }
            0x05 | 0x0d | 0x25 | 0x2d | 0x35 | 0x3d => {
                let value = imm(self, at, size)?;
                at += size;
                let current = self.load(&Operand::Register(EAX), size);
                let result = match opcode {
                    0x05 => current.wrapping_add(value),
                    0x0d => current | value,
                    0x25 => current & value,
                    0x2d | 0x3d => current.wrapping_sub(value),
                    _ => current ^ value,
                };
                if opcode == 0x3d {
                    self.compare = (current, value);
                } else {
                    self.store(&Operand::Register(EAX), result, size);
                    self.compare = (result, 0);
                }
            }
            0x39 | 0x3b | 0x85 | 0x09 | 0x0b | 0x21 | 0x23 => {
                let (reg, operand, length) = self.modrm(at)?;
                at += length;
                let register = Operand::Register(reg);
                let (left, right) = if opcode == 0x3b || opcode == 0x0b || opcode == 0x23 {
                    (register, operand)
                } else {
                    (operand, register)
                };
                let (a, b) = (self.load(&left, size), self.load(&right, size));
                match opcode {
                    0x39 | 0x3b => self.compare = (a, b),
                    0x85 => self.compare = (a & b, 0),
                    0x09 | 0x0b => {
                        self.store(&left, a | b, size);
                        self.compare = (a | b, 0);
                    }
                    _ => {
                        self.store(&left, a & b, size);
                        self.compare = (a & b, 0);
                    }
                }
            }
            0x40..=0x4f => {
                let register = Operand::Register(usize::from(opcode & 7));
                let current = self.load(&register, size);
                let result = if opcode < 0x48 {
                    current.wrapping_add(1)
                } else {
                    current.wrapping_sub(1)
                };
                self.store(&register, result, size);
                self.compare = (result, 0);
            }
            0xf7 => {
                let (reg, operand, length) = self.modrm(at)?;
                at += length;
                let value = self.load(&operand, 4);
                match reg {
                    2 => self.store(&operand, !value, 4),
                    3 => self.store(&operand, value.wrapping_neg(), 4),
                    6 | 7 => {
                        ensure!(value != 0, "division by zero at {pc:#x}");
                        let dividend =
                            (u64::from(self.registers[EDX]) << 32) | u64::from(self.registers[EAX]);
                        let (quotient, remainder) = if reg == 7 {
                            let dividend = dividend as i64;
                            let divisor = i64::from(value as i32);
                            ((dividend / divisor) as u32, (dividend % divisor) as u32)
                        } else {
                            (
                                (dividend / u64::from(value)) as u32,
                                (dividend % u64::from(value)) as u32,
                            )
                        };
                        self.registers[EAX] = quotient;
                        self.registers[EDX] = remainder;
                    }
                    _ => bail!("group 3 operation {reg} at {pc:#x} is not supported"),
                }
            }
            0x89 | 0x8b | 0x88 | 0x8a | 0x01 | 0x03 | 0x29 | 0x2b | 0x31 | 0x33 => {
                let (reg, operand, length) = self.modrm(at)?;
                at += length;
                let width = if opcode == 0x88 || opcode == 0x8a {
                    1
                } else {
                    size
                };
                let register = Operand::Register(reg);
                let (target, source) = match opcode {
                    0x89 | 0x88 | 0x01 | 0x29 | 0x31 => (operand, register),
                    _ => (register, operand),
                };
                let value = self.load(&source, width);
                let current = self.load(&target, width);
                let result = match opcode {
                    0x01 | 0x03 => current.wrapping_add(value),
                    0x29 | 0x2b => current.wrapping_sub(value),
                    0x31 | 0x33 => current ^ value,
                    _ => value,
                };
                self.store(&target, result, width);
            }
            0x8d => {
                let (reg, operand, length) = self.modrm(at)?;
                at += length;
                let Operand::Memory(address) = operand else {
                    bail!("lea without memory operand at {pc:#x}");
                };
                self.registers[reg] = address;
            }
            0xc7 | 0xc6 => {
                let (_, operand, length) = self.modrm(at)?;
                at += length;
                let width = if opcode == 0xc6 { 1 } else { size };
                let value = imm(self, at, width)?;
                at += width;
                self.store(&operand, value, width);
            }
            0xa1 => {
                let address = imm(self, at, 4)?;
                at += 4;
                let value = self.read(address, size);
                self.store(&Operand::Register(EAX), value, size);
            }
            0xa3 => {
                let address = imm(self, at, 4)?;
                at += 4;
                let value = self.registers[EAX];
                self.write(address, value, size);
            }
            0xb8..=0xbf => {
                self.registers[usize::from(opcode - 0xb8)] = imm(self, at, 4)?;
                at += 4;
            }
            0x69 | 0x6b => {
                let (reg, operand, length) = self.modrm(at)?;
                at += length;
                let factor = if opcode == 0x6b {
                    let value = imm8(self, at)?;
                    at += 1;
                    value
                } else {
                    let value = imm(self, at, 4)?;
                    at += 4;
                    value
                };
                self.registers[reg] = self.load(&operand, 4).wrapping_mul(factor);
            }
            0x81 | 0x83 => {
                let (reg, operand, length) = self.modrm(at)?;
                at += length;
                let value = if opcode == 0x83 {
                    let value = imm8(self, at)?;
                    at += 1;
                    value
                } else {
                    let value = imm(self, at, 4)?;
                    at += 4;
                    value
                };
                let current = self.load(&operand, 4);
                match reg {
                    0 => self.store(&operand, current.wrapping_add(value), 4),
                    1 => self.store(&operand, current | value, 4),
                    4 => self.store(&operand, current & value, 4),
                    5 => self.store(&operand, current.wrapping_sub(value), 4),
                    6 => self.store(&operand, current ^ value, 4),
                    7 => self.compare = (current, value),
                    _ => bail!("group 1 operation {reg} at {pc:#x} is not supported"),
                }
            }
            0xc1 | 0xd1 => {
                let (reg, operand, length) = self.modrm(at)?;
                at += length;
                let count = if opcode == 0xc1 {
                    let value = self.code(at, 1)?[0];
                    at += 1;
                    u32::from(value)
                } else {
                    1
                };
                let current = self.load(&operand, 4);
                let value = match reg {
                    4 => current << (count & 31),
                    5 => current >> (count & 31),
                    7 => ((current as i32) >> (count & 31)) as u32,
                    _ => bail!("shift {reg} at {pc:#x} is not supported"),
                };
                self.store(&operand, value, 4);
            }
            0x99 => {
                self.registers[EDX] = if (self.registers[EAX] as i32) < 0 {
                    u32::MAX
                } else {
                    0
                };
            }
            0xab => {
                let count = if repeat { self.registers[ECX] } else { 1 };
                for _ in 0..count {
                    let (target, value) = (self.registers[EDI], self.registers[EAX]);
                    self.write(target, value, 4);
                    self.registers[EDI] = target.wrapping_add(4);
                }
                if repeat {
                    self.registers[ECX] = 0;
                }
            }
            0xa5 | 0xa4 => {
                let width = if opcode == 0xa4 { 1 } else { 4 };
                let count = if repeat { self.registers[ECX] } else { 1 };
                for _ in 0..count {
                    let value = self.read(self.registers[ESI], width);
                    self.write(self.registers[EDI], value, width);
                    self.registers[ESI] = self.registers[ESI].wrapping_add(width);
                    self.registers[EDI] = self.registers[EDI].wrapping_add(width);
                }
                if repeat {
                    self.registers[ECX] = 0;
                }
            }
            0xe8 => {
                let offset = imm(self, at, 4)?;
                at += 4;
                let target = at.wrapping_add(offset);
                match handler(target, self)? {
                    CallResult::Return(value) => self.registers[EAX] = value,
                    CallResult::Copy {
                        target,
                        source,
                        length,
                    } => {
                        let bytes = self.bytes(source, length as usize);
                        for (offset, byte) in bytes.into_iter().enumerate() {
                            self.write(target.wrapping_add(offset as u32), u32::from(byte), 1);
                        }
                        self.registers[EAX] = 0;
                    }
                    CallResult::StackProbe => {
                        self.registers[ESP] = self.registers[ESP].wrapping_sub(self.registers[EAX]);
                    }
                }
            }
            0xc3 => return Ok(None),
            0xeb => {
                let offset = imm8(self, at)?;
                return Ok(Some((at + 1).wrapping_add(offset)));
            }
            0xe9 => {
                let offset = imm(self, at, 4)?;
                return Ok(Some((at + 4).wrapping_add(offset)));
            }
            0x70..=0x7f => {
                let offset = imm8(self, at)?;
                at += 1;
                if self.condition(opcode & 0xf)? {
                    return Ok(Some(at.wrapping_add(offset)));
                }
            }
            0x0f => {
                let second = self.code(at, 1)?[0];
                at += 1;
                if matches!(second, 0xb6 | 0xb7 | 0xbe | 0xbf) {
                    let (reg, operand, length) = self.modrm(at)?;
                    at += length;
                    let width = if second & 1 == 0 { 1 } else { 2 };
                    let value = self.load(&operand, width);
                    self.registers[reg] = match second {
                        0xbe => i32::from(value as u8 as i8) as u32,
                        0xbf => i32::from(value as u16 as i16) as u32,
                        _ => value,
                    };
                    return Ok(Some(at));
                }
                ensure!(
                    (0x80..=0x8f).contains(&second),
                    "two-byte opcode 0f {second:02x} at {pc:#x} is not supported"
                );
                let offset = imm(self, at, 4)?;
                at += 4;
                if self.condition(second & 0xf)? {
                    return Ok(Some(at.wrapping_add(offset)));
                }
            }
            0xd8..=0xdf => {
                let (_, _, length) = self.modrm(at)?;
                at += length;
            }
            _ => bail!("opcode {opcode:#04x} at {pc:#x} is not supported"),
        }
        Ok(Some(at))
    }
}

/// Returns the `index`-th 32-bit stack argument of a call.
pub fn argument(machine: &Machine, index: u32) -> u32 {
    machine.read(machine.register(ESP).wrapping_add(4 * index), 4)
}
