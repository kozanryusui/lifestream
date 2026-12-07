//! Supplies explicit console feedback to lazy host queries.
//!
//! Defaults describe an ordinary field arrival with no contact or active window.
//! Random bytes and spatial answers require input and are never invented.

use super::host::InspectionHost;

use anyhow::{bail, Context, Result};
use lifestream_vm_world::{
    entity::EntityRef,
    host::query::{EventFeedback, SystemVariable},
};
use std::collections::{BTreeMap, VecDeque};

impl InspectionHost {
    /// Creates baseline feedback for a Cloud-led field arrival with no pending work.
    pub(super) fn new(arrival: i32) -> Self {
        let mut host = Self {
            entities: BTreeMap::new(),
            values: Vec::new(),
            random: VecDeque::new(),
            spatial: BTreeMap::new(),
            events: EventFeedback::default(),
            log: Vec::new(),
        };
        for (variable, value) in [
            (SystemVariable::ArrivalContext, 0),
            (SystemVariable::ArrivalDestination, arrival),
            (SystemVariable::CameraModes, 0),
            (SystemVariable::ChocoboRating, 0),
            (SystemVariable::EncounterFlag, 0),
            (SystemVariable::ZolomEnteredEast, 0),
            (SystemVariable::Choice, -1),
            (SystemVariable::TriangleSpecial, 0),
            (SystemVariable::Leader, 0),
            (SystemVariable::AddedFirst, 0),
            (SystemVariable::AddedSecond, 0),
            (SystemVariable::RemovedFirst, 0),
            (SystemVariable::RemovedSecond, 0),
            (SystemVariable::DialogActive, 0),
            (SystemVariable::ChocoboReady, 0),
            (SystemVariable::ChocoboActorsActive, 0),
        ] {
            host.set(variable, value);
        }
        host
    }

    /// Replaces feedback by typed identity without advancing the VM.
    pub(super) fn set(&mut self, variable: SystemVariable, value: i32) {
        if let Some((_, previous)) = self.values.iter_mut().find(|(key, _)| *key == variable) {
            *previous = value;
        } else {
            self.values.push((variable, value));
        }
    }

    /// Reads scalar placement or explicit feedback at operand consumption time.
    pub(super) fn query(&mut self, entity: &EntityRef, variable: SystemVariable) -> Result<i32> {
        let physical = self
            .entities
            .get(entity)
            .context("query of unknown host entity")?;
        let value = match variable {
            SystemVariable::MeshX => physical.x >> 13,
            SystemVariable::MeshZ => physical.z >> 13,
            SystemVariable::LocalX => physical.x & 0x1fff,
            SystemVariable::LocalZ => physical.z & 0x1fff,
            SystemVariable::Facing => i32::from((physical.facing >> 4) & 0xff),
            SystemVariable::RandomByte => i32::from(
                self.random
                    .pop_front()
                    .context("supply rng BYTE... before ticking")?,
            ),
            _ => self
                .values
                .iter()
                .find(|(key, _)| *key == variable)
                .map(|(_, value)| *value)
                .context("missing system feedback")?,
        };
        self.log
            .push(format!("read {entity:?} {variable:?} = {value}"));
        Ok(value)
    }
}

/// Resolves console feedback names to typed system-variable identities.
pub(super) fn variable(name: &str) -> Result<SystemVariable> {
    Ok(match name {
        "arrival-context" => SystemVariable::ArrivalContext,
        "arrival" => SystemVariable::ArrivalDestination,
        "camera" => SystemVariable::CameraModes,
        "rating" => SystemVariable::ChocoboRating,
        "encounter" => SystemVariable::EncounterFlag,
        "zolom-east" => SystemVariable::ZolomEnteredEast,
        "choice" => SystemVariable::Choice,
        "special" => SystemVariable::TriangleSpecial,
        "leader" => SystemVariable::Leader,
        "added-first" => SystemVariable::AddedFirst,
        "added-second" => SystemVariable::AddedSecond,
        "removed-first" => SystemVariable::RemovedFirst,
        "removed-second" => SystemVariable::RemovedSecond,
        "dialog" => SystemVariable::DialogActive,
        "chocobo-ready" => SystemVariable::ChocoboReady,
        "chocobo-actors" => SystemVariable::ChocoboActorsActive,
        _ => bail!("unknown feedback {name}"),
    })
}
