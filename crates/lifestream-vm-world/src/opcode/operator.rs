//! Defines world expression arithmetic and spatial queries.
//!
//! Arithmetic operates on signed 32-bit values with explicit wrapping. Spatial
//! queries read selected-entity state from the host when operands are consumed.

use anyhow::{bail, Result};

/// Identifies an expression operation and its native opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    /// Opcode 0x015 negates with 32-bit wrapping.
    Negate,
    /// Opcode 0x017 tests for zero.
    Not,
    /// Opcode 0x018 queries wrapped zone distance divided by 32.
    ZoneDistance,
    /// Opcode 0x019 queries wrapped model distance divided by 16.
    ModelDistance,
    /// Opcode 0x01a queries horizontal saved-point distance divided by 16.
    PointDistance,
    /// Opcode 0x01b queries heading toward a zone in 256 units per turn.
    ZoneHeading,
    /// Opcode 0x030 multiplies with 32-bit wrapping.
    Multiply,
    /// Opcode 0x040 adds with 32-bit wrapping.
    Add,
    /// Opcode 0x041 subtracts with 32-bit wrapping.
    Subtract,
    /// Opcode 0x050 shifts left by the low five count bits.
    ShiftLeft,
    /// Opcode 0x051 shifts right arithmetically by the low five count bits.
    ShiftRight,
    /// Opcode 0x060 compares signed values for less than.
    Less,
    /// Opcode 0x061 compares signed values for greater than.
    Greater,
    /// Opcode 0x062 compares signed values for less than or equal.
    LessEqual,
    /// Opcode 0x063 compares signed values for greater than or equal.
    GreaterEqual,
    /// Opcode 0x070 compares equality.
    Equal,
    /// Opcode 0x071 compares inequality.
    NotEqual,
    /// Opcode 0x080 combines bits with AND.
    BitAnd,
    /// Opcode 0x0a0 combines bits with OR.
    BitOr,
    /// Opcode 0x0b0 combines truth values with AND.
    And,
    /// Opcode 0x0c0 combines truth values with OR.
    Or,
    /// Opcode 0x0e0 assigns through a tagged reference and leaves an unspecified slot.
    Assign,
}

/// Lists the expression words with their operations.
///
/// The table is the reference for operator words: decoding and the `test2`
/// compiler read it. Other words below `0x100` have no expression case.
pub const OPERATORS: [(u16, Operator); 22] = [
    (0x15, Operator::Negate),
    (0x17, Operator::Not),
    (0x18, Operator::ZoneDistance),
    (0x19, Operator::ModelDistance),
    (0x1a, Operator::PointDistance),
    (0x1b, Operator::ZoneHeading),
    (0x30, Operator::Multiply),
    (0x40, Operator::Add),
    (0x41, Operator::Subtract),
    (0x50, Operator::ShiftLeft),
    (0x51, Operator::ShiftRight),
    (0x60, Operator::Less),
    (0x61, Operator::Greater),
    (0x62, Operator::LessEqual),
    (0x63, Operator::GreaterEqual),
    (0x70, Operator::Equal),
    (0x71, Operator::NotEqual),
    (0x80, Operator::BitAnd),
    (0xa0, Operator::BitOr),
    (0xb0, Operator::And),
    (0xc0, Operator::Or),
    (0xe0, Operator::Assign),
];

impl Operator {
    /// Decodes a supported expression word and rejects stale-slot default behavior.
    pub fn decode(opcode: u16) -> Result<Self> {
        match OPERATORS.iter().find(|(word, _)| *word == opcode) {
            Some((_, operator)) => Ok(*operator),
            None => bail!("unsupported expression opcode {opcode:#05x}"),
        }
    }

    /// Returns the expression word of the operation.
    ///
    /// Every operation has a row in [`OPERATORS`], so the fallback `0` does not occur.
    pub fn word(&self) -> u16 {
        OPERATORS
            .iter()
            .find(|(_, operator)| operator == self)
            .map_or(0, |(word, _)| *word)
    }

    /// Returns the number of stack operands consumed by this operation.
    pub fn arity(&self) -> usize {
        match self {
            Self::Negate
            | Self::Not
            | Self::ZoneDistance
            | Self::ModelDistance
            | Self::PointDistance
            | Self::ZoneHeading => 1,
            _ => 2,
        }
    }
}
