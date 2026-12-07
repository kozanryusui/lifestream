//! Defines battle AI operations and their source value widths.
//!
//! Compilation creates these values. Execution consumes stack operands in the
//! source pop order. Memory addresses remain VM bit addresses; hosts receive
//! combat operations through the execution interface. [`Instruction::encode`]
//! writes an operation back as bytecode for compilers.

use anyhow::{bail, ensure, Result};

/// Selects a source memory width and stack payload encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ValueWidth {
    /// Code 0: reads a bit and encodes its stack value in a byte.
    Bit,
    /// Code 1: reads and encodes a byte.
    Byte,
    /// Code 2: reads and encodes a little-endian 16-bit word.
    Word,
    /// Code 3: reads a 32-bit memory value and encodes its low 24 bits on the stack.
    Dword,
}

/// Selects an arithmetic operation applied to selected actor lanes.
#[derive(Debug)]
pub enum Arithmetic {
    /// Opcode 0x30 adds the operands.
    Add,
    /// Opcode 0x31 subtracts the right operand from the left.
    Subtract,
    /// Opcode 0x32 multiplies the operands.
    Multiply,
    /// Opcode 0x33 divides the left operand by the right.
    Divide,
    /// Opcode 0x34 computes the left operand modulo the right.
    Modulo,
    /// Opcode 0x35 intersects operand bits.
    BitAnd,
    /// Opcode 0x36 combines operand bits.
    BitOr,
}

/// Selects an unsigned comparison over selected actor lanes.
#[derive(Debug)]
pub enum Comparison {
    /// Opcode 0x40 compares equality.
    Equal,
    /// Opcode 0x41 compares inequality.
    NotEqual,
    /// Opcode 0x42 compares greater than or equal.
    GreaterOrEqual,
    /// Opcode 0x43 compares less than or equal.
    LessOrEqual,
    /// Opcode 0x44 compares greater than.
    Greater,
    /// Opcode 0x45 compares less than.
    Less,
}

/// Selects a boolean operation after actor-lane truthiness reduction.
#[derive(Debug)]
pub enum Boolean {
    /// Opcode 0x50 requires both operands to be true.
    And,
    /// Opcode 0x51 requires either operand to be true.
    Or,
    /// Opcode 0x52 negates the top operand.
    Not,
}

/// Supplies an AI operation whose bytecode operands are already decoded.
#[derive(Debug)]
pub enum Instruction {
    /// Opcodes 0x00..0x03 load a memory value using the selected width.
    Load {
        /// Source memory and stack payload width.
        width: ValueWidth,
        /// VM bit address interpreted by memory access.
        address: u16,
    },
    /// Opcodes 0x10..0x1f push a class-1 immediate with a 16-bit payload.
    Immediate {
        /// Source descriptor low nibble, from zero through fifteen.
        width: u8,
        /// Unsigned 16-bit value supplied by the instruction.
        value: u16,
    },
    /// Opcodes 0x60..0x62 push a scalar literal.
    Literal {
        /// Scalar payload width; byte, word or dword code with a 24-bit payload.
        width: ValueWidth,
        /// Unsigned literal in the selected width's range.
        value: u32,
    },
    /// Opcodes 0x30..0x36 apply a binary arithmetic operation.
    Arithmetic {
        /// Lane-wise operation selected by the source opcode.
        operation: Arithmetic,
    },
    /// Opcode 0x37 inverts bits in the top value.
    BitNot,
    /// Opcodes 0x40..0x45 compare unsigned operands.
    Compare {
        /// Comparison producing a scalar boolean or selected-actor mask.
        operation: Comparison,
    },
    /// Opcodes 0x50..0x52 reduce operands to scalar truth values.
    Boolean {
        /// Operation selected by the source opcode.
        operation: Boolean,
    },
    /// Opcode 0x70 branches when the popped first selected value is zero.
    JumpZero {
        /// Absolute byte counter relative to the selected script entry.
        target: u16,
    },
    /// Opcode 0x71 pops the right value and compares it with the retained left value.
    JumpNotEqual {
        /// Absolute byte counter relative to the selected script entry.
        target: u16,
    },
    /// Opcode 0x72 branches unconditionally.
    Jump {
        /// Absolute byte counter relative to the selected script entry.
        target: u16,
    },
    /// Opcode 0x73 ends the invocation.
    End,
    /// Opcodes 0x74 and 0x91 discard the top value.
    Discard,
    /// Opcode 0x75 writes the popped low byte to the selected party alias entry.
    PartyAlias,
    /// Opcode 0x80 intersects a value's actor lanes with a mask source.
    NarrowMask,
    /// Opcode 0x81 pushes a random 16-bit value.
    RandomWord,
    /// Opcode 0x82 chooses a random set bit from a mask.
    RandomMaskBit,
    /// Opcode 0x83 counts scalar mask bits or selects the first vector lane.
    CountMaskOrFirst,
    /// Opcode 0x84 selects actors tied for the maximum value.
    MaximumActors,
    /// Opcode 0x85 selects actors tied for the minimum value.
    MinimumActors,
    /// Opcode 0x86 reads an attack's MP cost.
    AttackMpCost,
    /// Opcode 0x87 converts an actor index into a mask bit.
    ActorIndexMask,
    /// Opcode 0x90 writes through a width-bearing destination value.
    Store,
    /// Opcode 0x92 submits the popped action type and attack ID.
    QueueAction,
    /// Opcode 0x93 displays inline battle text.
    Text {
        /// Encoded source text including its 0xff terminator and token parameters.
        bytes: Vec<u8>,
    },
    /// Opcode 0x94 copies selected actor state in source-index order.
    CopyActorState,
    /// Opcode 0x95 transfers a persistent byte through the global mailbox.
    TransferByte,
    /// Opcode 0x96 computes elemental response for the selected actors.
    ElementResponse,
    /// Opcodes 0xa0 and 0xa1 discard an argument list.
    DiscardArguments {
        /// Number of stack values consumed.
        count: u8,
        /// Inline debug text of opcode 0xa0 without its 0x00 terminator; `None` for 0xa1.
        ///
        /// The text has no external output; listings and decompilers show it.
        text: Option<Vec<u8>>,
    },
}

impl Instruction {
    /// Appends the bytecode of the instruction to `out`.
    ///
    /// [`Instruction::Discard`] writes opcode `0x91`; the alias `0x74` runs
    /// the same code, and no stock script uses it. Fails for operands that
    /// the encoding cannot hold: an immediate width above 15, a bit literal,
    /// a literal above its width, a text without its `0xff` terminator, a debug
    /// text with a `0x00` byte, or an argument pair of `0xa1` with another count.
    pub fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        match self {
            Self::Load { width, address } => {
                out.push(match width {
                    ValueWidth::Bit => 0x00,
                    ValueWidth::Byte => 0x01,
                    ValueWidth::Word => 0x02,
                    ValueWidth::Dword => 0x03,
                });
                out.extend_from_slice(&address.to_le_bytes());
            }
            Self::Immediate { width, value } => {
                ensure!(*width < 16, "immediate width {width} exceeds 15");
                out.push(0x10 | width);
                out.extend_from_slice(&value.to_le_bytes());
            }
            Self::Literal { width, value } => {
                let bytes = value.to_le_bytes();
                match width {
                    ValueWidth::Bit => bail!("no literal opcode has the bit width"),
                    ValueWidth::Byte => {
                        ensure!(*value <= 0xff, "literal {value} exceeds a byte");
                        out.extend_from_slice(&[0x60, bytes[0]]);
                    }
                    ValueWidth::Word => {
                        ensure!(*value <= 0xffff, "literal {value} exceeds a word");
                        out.extend_from_slice(&[0x61, bytes[0], bytes[1]]);
                    }
                    ValueWidth::Dword => {
                        ensure!(*value <= 0xff_ffff, "literal {value} exceeds 24 bits");
                        out.extend_from_slice(&[0x62, bytes[0], bytes[1], bytes[2]]);
                    }
                }
            }
            Self::Arithmetic { operation } => out.push(match operation {
                Arithmetic::Add => 0x30,
                Arithmetic::Subtract => 0x31,
                Arithmetic::Multiply => 0x32,
                Arithmetic::Divide => 0x33,
                Arithmetic::Modulo => 0x34,
                Arithmetic::BitAnd => 0x35,
                Arithmetic::BitOr => 0x36,
            }),
            Self::BitNot => out.push(0x37),
            Self::Compare { operation } => out.push(match operation {
                Comparison::Equal => 0x40,
                Comparison::NotEqual => 0x41,
                Comparison::GreaterOrEqual => 0x42,
                Comparison::LessOrEqual => 0x43,
                Comparison::Greater => 0x44,
                Comparison::Less => 0x45,
            }),
            Self::Boolean { operation } => out.push(match operation {
                Boolean::And => 0x50,
                Boolean::Or => 0x51,
                Boolean::Not => 0x52,
            }),
            Self::JumpZero { target } => {
                out.push(0x70);
                out.extend_from_slice(&target.to_le_bytes());
            }
            Self::JumpNotEqual { target } => {
                out.push(0x71);
                out.extend_from_slice(&target.to_le_bytes());
            }
            Self::Jump { target } => {
                out.push(0x72);
                out.extend_from_slice(&target.to_le_bytes());
            }
            Self::End => out.push(0x73),
            Self::Discard => out.push(0x91),
            Self::PartyAlias => out.push(0x75),
            Self::NarrowMask => out.push(0x80),
            Self::RandomWord => out.push(0x81),
            Self::RandomMaskBit => out.push(0x82),
            Self::CountMaskOrFirst => out.push(0x83),
            Self::MaximumActors => out.push(0x84),
            Self::MinimumActors => out.push(0x85),
            Self::AttackMpCost => out.push(0x86),
            Self::ActorIndexMask => out.push(0x87),
            Self::Store => out.push(0x90),
            Self::QueueAction => out.push(0x92),
            Self::Text { bytes } => {
                ensure!(
                    bytes.last() == Some(&0xff),
                    "inline text has no 0xff terminator"
                );
                out.push(0x93);
                out.extend_from_slice(bytes);
            }
            Self::CopyActorState => out.push(0x94),
            Self::TransferByte => out.push(0x95),
            Self::ElementResponse => out.push(0x96),
            Self::DiscardArguments { count, text } => match text {
                Some(text) => {
                    ensure!(!text.contains(&0), "debug text contains a 0x00 byte");
                    out.extend_from_slice(&[0xa0, *count]);
                    out.extend_from_slice(text);
                    out.push(0);
                }
                None => {
                    ensure!(*count == 2, "opcode 0xa1 discards two values, not {count}");
                    out.push(0xa1);
                }
            },
        }
        Ok(())
    }
}

/// Retains an instruction's source opcode and continuation counter.
#[derive(Debug)]
pub struct ProgramEntry {
    /// Source opcode byte used for listings and descriptor diagnostics.
    pub opcode: u8,
    /// Byte counter of the next instruction, relative to the script entry.
    pub next: usize,
    /// Typed operation consumed by execution.
    pub instruction: Instruction,
}
