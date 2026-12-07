//! Evaluates AI stack arithmetic, comparisons and actor-mask utilities.
//!
//! Invocation dispatch calls these operations before host-dependent instructions.
//! Results retain source width and scalar/vector class rules. Invalid operands
//! terminate the invocation through an error.

use crate::{
    actor::ActorMask,
    instruction::{Arithmetic, Boolean, Comparison, Instruction, ValueWidth},
    stack::Stack,
    value::Value,
};

use anyhow::{Context, Result};

/// Executes stack-only operations and reports whether dispatch is finished.
pub(crate) fn execute(stack: &mut Stack, instruction: &Instruction) -> Result<bool> {
    match instruction {
        Instruction::Immediate { width, value } => stack.push(Value::Immediate {
            width: *width,
            value: *value,
        })?,
        Instruction::Literal { width, value } => stack.push(Value::Scalar {
            width: *width,
            value: *value,
        })?,
        Instruction::Arithmetic { operation } => {
            let right = stack.pop()?.lanes()?;
            let left = stack.pop()?.lanes()?;
            let mask = ActorMask::from(left.mask.bits & right.mask.bits);
            let width = left.width.max(right.width);
            let mut values = [0; 10];
            for actor in mask.actors() {
                let lhs = left
                    .values
                    .get(actor.index)
                    .context("missing AI left lane")?;
                let rhs = right
                    .values
                    .get(actor.index)
                    .context("missing AI right lane")?;
                let value = match operation {
                    Arithmetic::Add => lhs.wrapping_add(*rhs),
                    Arithmetic::Subtract => lhs.wrapping_sub(*rhs),
                    Arithmetic::Multiply => lhs.wrapping_mul(*rhs),
                    Arithmetic::Divide => lhs.checked_div(*rhs).context("AI division by zero")?,
                    Arithmetic::Modulo => lhs.checked_rem(*rhs).context("AI modulo by zero")?,
                    Arithmetic::BitAnd => lhs & rhs,
                    Arithmetic::BitOr => lhs | rhs,
                };
                *values
                    .get_mut(actor.index)
                    .context("missing AI result lane")? = value;
            }
            let value = if left.scalar && right.scalar {
                Value::Scalar {
                    width,
                    value: *values.first().context("missing AI scalar lane")?,
                }
            } else {
                Value::Vector {
                    width,
                    mask,
                    values,
                }
            };
            stack.push(value)?;
        }
        Instruction::BitNot => {
            let input = stack.pop()?.lanes()?;
            let values = input.values.map(|value| !value);
            let value = if input.scalar {
                Value::Scalar {
                    width: input.width,
                    value: *values.first().context("missing AI scalar lane")?,
                }
            } else {
                Value::Vector {
                    width: input.width,
                    mask: input.mask,
                    values,
                }
            };
            stack.push(value)?;
        }
        Instruction::Compare { operation } => {
            let right = stack.pop()?.lanes()?;
            let left = stack.pop()?.lanes()?;
            let selected = ActorMask::from(left.mask.bits & right.mask.bits);
            let mut result = 0u32;
            for actor in selected.actors() {
                let lhs = left
                    .values
                    .get(actor.index)
                    .context("missing AI left lane")?;
                let rhs = right
                    .values
                    .get(actor.index)
                    .context("missing AI right lane")?;
                let passes = match operation {
                    Comparison::Equal => lhs == rhs,
                    Comparison::NotEqual => lhs != rhs,
                    Comparison::GreaterOrEqual => lhs >= rhs,
                    Comparison::LessOrEqual => lhs <= rhs,
                    Comparison::Greater => lhs > rhs,
                    Comparison::Less => lhs < rhs,
                };
                if passes {
                    result |= 1 << actor.index;
                }
            }
            let (width, value) = if left.scalar && right.scalar {
                (ValueWidth::Bit, u32::from(result != 0))
            } else {
                (ValueWidth::Word, result)
            };
            stack.push(Value::Scalar { width, value })?;
        }
        Instruction::Boolean { operation } => {
            let right = stack.pop()?.truthy()?;
            let value = match operation {
                Boolean::Not => !right,
                Boolean::And => stack.pop()?.truthy()? && right,
                Boolean::Or => stack.pop()?.truthy()? || right,
            };
            stack.push(Value::Scalar {
                width: ValueWidth::Bit,
                value: u32::from(value),
            })?;
        }
        Instruction::Discard => {
            stack.pop()?;
        }
        Instruction::DiscardArguments { count, .. } => {
            for _ in 0..*count {
                stack.pop()?;
            }
        }
        Instruction::NarrowMask => {
            // Class-1 destinations preserve both operands for the following store.
            if !matches!(stack.peek()?, Value::Immediate { .. }) {
                let mut value = stack.pop()?;
                let mask = stack.pop()?.lane_zero()? as u16;
                if let Value::Vector { mask: selected, .. } = &mut value {
                    *selected = ActorMask::from(selected.bits & mask);
                }
                stack.push(value)?;
            }
        }
        Instruction::CountMaskOrFirst => {
            let input = stack.pop()?;
            let (width, value) = match &input {
                Value::Vector { width, .. } => (*width, input.first_selected()?),
                _ => (ValueWidth::Byte, (input.lane_zero()? & 0x03ff).count_ones()),
            };
            stack.push(Value::Scalar { width, value })?;
        }
        Instruction::MaximumActors | Instruction::MinimumActors => {
            let input = stack.pop()?.lanes()?;
            let mut best = None;
            let mut result = 0u32;
            for actor in input.mask.actors() {
                let value = *input
                    .values
                    .get(actor.index)
                    .context("missing AI extremum lane")?;
                let improves = best.is_none_or(|current| match instruction {
                    Instruction::MaximumActors => value > current,
                    _ => value < current,
                });
                if improves {
                    best = Some(value);
                    result = 0;
                }
                if best == Some(value) {
                    result |= 1 << actor.index;
                }
            }
            stack.push(Value::Scalar {
                width: ValueWidth::Word,
                value: result,
            })?;
        }
        Instruction::ActorIndexMask => {
            let index = stack.pop()?.lane_zero()?;
            stack.push(Value::Scalar {
                width: ValueWidth::Word,
                value: 1u32 << (index & 0x1f),
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}
