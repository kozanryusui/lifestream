//! Resolves tagged operands at their point of consumption.
//!
//! Bank-three reads query system values regardless of width bits. Ordinary
//! unknown tags read zero; unknown system indices also read zero.

use super::Value;
use crate::{
    entity::EntityRef,
    host::{query::SystemVariable, WorldHost},
    WorldVm,
};

use anyhow::{bail, Context, Result};
use lifestream_state::FF7Memory;

impl WorldVm {
    /// Pops and resolves a value using the current selected entity.
    pub(crate) fn pop(&mut self, memory: &FF7Memory, host: &mut impl WorldHost) -> Result<i32> {
        match self.stack.pop()? {
            Value::Immediate(value) => Ok(value),
            Value::Unspecified => bail!("script consumed the unspecified assignment slot"),
            Value::Operand { tag, payload } => {
                if tag & 3 == 3 {
                    return self.system_value(payload, host);
                }
                match tag & !3 {
                    0x110 => Ok(i32::from(payload)),
                    0x114 | 0x118 | 0x11c => self.read_reference(memory, tag, payload),
                    _ => Ok(0),
                }
            }
        }
    }

    /// Resolves known lazy system indices and preserves the native zero default.
    fn system_value(&mut self, index: u16, host: &mut impl WorldHost) -> Result<i32> {
        if index == 8 {
            return self
                .entities
                .player
                .as_ref()
                .map(|entity| self.model_id(entity).map(i32::from))
                .transpose()
                .map(|value| value.unwrap_or(0));
        }
        let selected = self
            .entities
            .selected
            .context("system query has no selected entity")?;
        if index == 0x0f {
            return self.model_id(&selected).map(i32::from);
        }
        let variable = match index {
            0 => SystemVariable::MeshX,
            1 => SystemVariable::MeshZ,
            2 => SystemVariable::LocalX,
            3 => SystemVariable::LocalZ,
            4 => SystemVariable::Facing,
            5 => SystemVariable::ArrivalContext,
            6 => SystemVariable::ArrivalDestination,
            7 => SystemVariable::CameraModes,
            9 => SystemVariable::ChocoboRating,
            10 => SystemVariable::EncounterFlag,
            11 => SystemVariable::ZolomEnteredEast,
            12 => SystemVariable::Choice,
            13 => SystemVariable::TriangleSpecial,
            14 => SystemVariable::Leader,
            16 => SystemVariable::RandomByte,
            17 => SystemVariable::AddedFirst,
            18 => SystemVariable::AddedSecond,
            19 => SystemVariable::RemovedFirst,
            20 => SystemVariable::RemovedSecond,
            _ => return Ok(0),
        };
        host.system(&selected, variable)
    }

    /// Resolves mutable model identity independently of allocation identity.
    pub(crate) fn model_id(&self, entity: &EntityRef) -> Result<u8> {
        match entity {
            EntityRef::System => Ok(0),
            _ => Ok(u8::from(&self.entities.get(entity)?.model)),
        }
    }
}
