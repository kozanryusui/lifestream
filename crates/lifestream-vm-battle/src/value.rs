//! Preserves AI scalar, immediate and actor-vector operand semantics.
//!
//! The invocation stack owns these values. Payload quantization follows source
//! stack widths; memory operations retain the width tag. Opcode families choose
//! lane-zero, first-selected, truthiness or lane-wise evaluation explicitly.

use crate::{actor::ActorMask, instruction::ValueWidth};

use anyhow::{bail, Context, Result};

/// Supplies a width-bearing value owned by an invocation stack.
#[derive(Debug, Clone)]
pub(crate) enum Value {
    /// Supplies a scalar expanded across all AI lanes during evaluation.
    Scalar {
        /// Source width tag used by stack encoding and memory destinations.
        width: ValueWidth,
        /// Unsigned payload quantized to its stack width during insertion.
        value: u32,
    },
    /// Supplies a class-1 immediate whose payload always has 16 bits.
    Immediate {
        /// Descriptor low nibble from zero through fifteen.
        width: u8,
        /// Unsigned source payload, authoritative until consumed.
        value: u16,
    },
    /// Supplies selected actor lanes with a common source width.
    Vector {
        /// Source width tag applied to each selected payload.
        width: ValueWidth,
        /// Selected lanes whose payloads exist in this value.
        mask: ActorMask,
        /// Lane-indexed unsigned payloads; unselected lanes remain zero.
        values: [u32; 10],
    },
}

impl ValueWidth {
    /// Returns the source stack payload length in bytes.
    pub(crate) fn payload_bytes(&self) -> usize {
        match self {
            Self::Bit | Self::Byte => 1,
            Self::Word => 2,
            Self::Dword => 3,
        }
    }

    /// Retains the bits encoded by this width's stack payload.
    pub(crate) fn quantize(&self, value: u32) -> u32 {
        value
            & match self {
                Self::Bit | Self::Byte => 0xff,
                Self::Word => 0xffff,
                Self::Dword => 0xffffff,
            }
    }

    /// Converts an immediate descriptor width into a supported memory width.
    pub(crate) fn from_code(code: u8) -> Result<Self> {
        match code {
            0 => Ok(Self::Bit),
            1 => Ok(Self::Byte),
            2 => Ok(Self::Word),
            3 => Ok(Self::Dword),
            _ => bail!("unsupported AI memory width {code}"),
        }
    }
}

impl Value {
    /// Quantizes payloads and returns their source descriptor-plus-payload byte count.
    pub(crate) fn encode(&mut self) -> Result<usize> {
        match self {
            Self::Scalar { width, value } => {
                *value = width.quantize(*value);
                Ok(1 + width.payload_bytes())
            }
            Self::Immediate { width, .. } => {
                if *width > 15 {
                    bail!("AI immediate descriptor exceeds its low nibble");
                }
                Ok(3)
            }
            Self::Vector {
                width,
                mask,
                values,
            } => {
                for (index, value) in values.iter_mut().enumerate() {
                    *value = if mask.bits & (1 << index) != 0 {
                        width.quantize(*value)
                    } else {
                        0
                    };
                }
                Ok(3 + mask.actors().count() * width.payload_bytes())
            }
        }
    }

    /// Reduces a vector to its first selected lane for branch and store operations.
    ///
    /// A vector without selected lanes reduces to zero, as when a script reads the
    /// fields of an absent formation part.
    pub(crate) fn first_selected(&self) -> Result<u32> {
        match self {
            Self::Scalar { value, .. } => Ok(*value),
            Self::Immediate { value, .. } => Ok(u32::from(*value)),
            Self::Vector { mask, values, .. } => match mask.actors().next() {
                Some(actor) => values
                    .get(actor.index)
                    .cloned()
                    .context("AI selected lane exceeds vector"),
                None => Ok(0),
            },
        }
    }

    /// Reads source lane zero and faults when a vector omits that lane.
    pub(crate) fn lane_zero(&self) -> Result<u32> {
        match self {
            Self::Vector { mask, values, .. } => {
                if mask.bits & 1 == 0 {
                    bail!("AI lane-zero operand omits actor zero");
                }
                values
                    .first()
                    .cloned()
                    .context("AI vector has no lane zero")
            }
            _ => self.first_selected(),
        }
    }

    /// Resolves the width used by a memory destination or mask-address value.
    pub(crate) fn memory_width(&self) -> Result<ValueWidth> {
        match self {
            Self::Scalar { width, .. } | Self::Vector { width, .. } => Ok(*width),
            Self::Immediate { width, .. } => ValueWidth::from_code(*width),
        }
    }

    /// Reduces selected scalar or vector lanes to their source truth value.
    pub(crate) fn truthy(&self) -> Result<bool> {
        match self {
            Self::Scalar { value, .. } => Ok(*value != 0),
            Self::Vector { mask, values, .. } => Ok(mask
                .actors()
                .any(|actor| values.get(actor.index).is_some_and(|value| *value != 0))),
            Self::Immediate { .. } => bail!("AI truthiness does not accept class-1 immediates"),
        }
    }

    /// Expands supported arithmetic operands while retaining their output class.
    pub(crate) fn lanes(&self) -> Result<LaneValues> {
        match self {
            Self::Scalar { width, value } => Ok(LaneValues {
                width: *width,
                mask: ActorMask::from(0x03ff),
                values: [*value; 10],
                scalar: true,
            }),
            Self::Vector {
                width,
                mask,
                values,
            } => Ok(LaneValues {
                width: *width,
                mask: *mask,
                values: *values,
                scalar: false,
            }),
            Self::Immediate { .. } => {
                bail!("AI lane-wise operations do not accept class-1 immediates")
            }
        }
    }
}

/// Supplies expanded lane operands for arithmetic and comparisons.
pub(crate) struct LaneValues {
    /// Source width tag retained for the result.
    pub width: ValueWidth,
    /// Lanes participating in evaluation.
    pub mask: ActorMask,
    /// Unsigned source operands at their AI lane indices.
    pub values: [u32; 10],
    /// Whether the result retains scalar class when paired with another scalar.
    pub scalar: bool,
}
