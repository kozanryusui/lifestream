//! Evaluates wrapping expressions and checked assignments.
//!
//! Spatial operators defer to the physical host. Missing model-distance targets
//! fail explicitly rather than preserving an accidental stale native stack value.

use super::Value;
use crate::{
    host::{entity::SpatialQuery, WorldHost},
    model::WorldModel,
    opcode::operator::Operator,
    WorldVm,
};

use anyhow::{bail, Context, Result};
use lifestream_state::FF7Memory;

impl WorldVm {
    /// Evaluates an operator against lazy operands in native right-to-left pop order.
    pub(crate) fn evaluate(
        &mut self,
        operator: &Operator,
        memory: &mut FF7Memory,
        host: &mut impl WorldHost,
    ) -> Result<()> {
        let right = self.pop(memory, host)?;
        if *operator == Operator::Assign {
            let Value::Operand { tag, payload } = self.stack.pop()? else {
                bail!("assignment requires a writable reference");
            };
            self.write_reference(memory, tag, payload, right)?;
            self.stack.push(Value::Immediate(right))?;
            return self.stack.push(Value::Unspecified);
        }
        let value = if operator.arity() == 1 {
            match operator {
                Operator::Negate => right.wrapping_neg(),
                Operator::Not => i32::from(right == 0),
                _ => {
                    let selected = self
                        .entities
                        .selected
                        .context("spatial query has no selected entity")?;
                    let query = match operator {
                        Operator::ZoneDistance => SpatialQuery::ZoneDistance(right),
                        Operator::ZoneHeading => SpatialQuery::ZoneHeading(right),
                        Operator::PointDistance if !(0..3).contains(&right) => {
                            return self.stack.push(Value::Immediate(0))
                        }
                        Operator::PointDistance => SpatialQuery::PointDistance(right as u8),
                        Operator::ModelDistance => {
                            let target = u8::try_from(right)
                                .ok()
                                .and_then(|model| WorldModel::try_from(model).ok())
                                .and_then(|model| self.entities.find(&model))
                                .context("distance requested for an absent model")?;
                            SpatialQuery::ModelDistance(target)
                        }
                        _ => bail!("invalid unary operator"),
                    };
                    host.spatial(&selected, query)?
                }
            }
        } else {
            let left = self.pop(memory, host)?;
            match operator {
                Operator::Multiply => left.wrapping_mul(right),
                Operator::Add => left.wrapping_add(right),
                Operator::Subtract => left.wrapping_sub(right),
                Operator::ShiftLeft => left.wrapping_shl((right as u32) & 31),
                Operator::ShiftRight => left.wrapping_shr((right as u32) & 31),
                Operator::Less => i32::from(left < right),
                Operator::Greater => i32::from(left > right),
                Operator::LessEqual => i32::from(left <= right),
                Operator::GreaterEqual => i32::from(left >= right),
                Operator::Equal => i32::from(left == right),
                Operator::NotEqual => i32::from(left != right),
                Operator::BitAnd => left & right,
                Operator::BitOr => left | right,
                Operator::And => i32::from(left != 0 && right != 0),
                Operator::Or => i32::from(left != 0 || right != 0),
                _ => bail!("invalid binary operator"),
            }
        };
        self.stack.push(Value::Immediate(value))
    }
}
