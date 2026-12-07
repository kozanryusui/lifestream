//! Executes native commands with synchronous logical and physical mutations.
//!
//! Logical lifecycle stays in the VM. Domain lowering converts arguments once;
//! the host receives typed intent and reports errors for unsupported operations.

/// Attachment and player-restoration operations.
#[path = "lifecycle.rs"]
mod lifecycle;
/// Converts physical and presentation arguments into host domain commands.
#[path = "lower/mod.rs"]
mod lower;

use super::Flow;
use crate::{
    entity::EntityRef,
    host::{
        entity::EntityCommand,
        transition::{TransitionCommand, VehicleCommand},
        WorldHost,
    },
    model::WorldModel,
    opcode::native::NativeOpcode,
    WorldVm,
};

use anyhow::{ensure, Context, Result};
use lifestream_state::FF7Memory;

impl WorldVm {
    /// Pops native arguments right-to-left and applies their typed semantics.
    ///
    /// `arity` is the operand count of the command word from
    /// [`table::NATIVE_COMMANDS`](crate::opcode::native::table::NATIVE_COMMANDS).
    pub(super) fn native(
        &mut self,
        command: NativeOpcode,
        arity: usize,
        memory: &mut FF7Memory,
        host: &mut impl WorldHost,
        consumed: &mut bool,
    ) -> Result<Flow> {
        let mut arguments = [0; 4];
        for argument in arguments
            .get_mut(..arity)
            .context("native arity exceeds stack")?
            .iter_mut()
            .rev()
        {
            *argument = self.pop(memory, host)?;
        }
        let [first, second, _, _] = arguments;
        let selection = self.entities.selected;
        let selected = || {
            selection
                .as_ref()
                .context("native command has no selected entity")
        };
        match command {
            NativeOpcode::StepWait => return self.step_wait(host, consumed),
            NativeOpcode::Wait(wait) => return self.wait(&wait, host),
            NativeOpcode::SetWait => {
                let executing = self.executing;
                self.context_mut(&executing)?.current.countdown = first as u8;
            }
            NativeOpcode::SpawnModel => {
                let model = WorldModel::try_from(
                    u8::try_from(first).context("model ID outside byte range")?,
                )?;
                if !host.spawns(&model) {
                } else if let Some(entity) = self.entities.find(&model) {
                    self.entities.selected = Some(entity);
                } else {
                    self.entities.allocate(model, host)?;
                    self.request_model(&model, 0)?;
                }
            }
            NativeOpcode::SelectModel => {
                if let Some(entity) = u8::try_from(first)
                    .ok()
                    .and_then(|model| WorldModel::try_from(model).ok())
                    .and_then(|model| self.entities.find(&model))
                {
                    self.entities.selected = Some(entity);
                }
            }
            NativeOpcode::RestoreRider => {
                self.restore_rider(host)?;
            }
            NativeOpcode::ReturnPosition => {
                host.entity(selected()?, EntityCommand::ReturnPosition)?;
            }
            NativeOpcode::VehicleInteract => {
                if let Some(player) = host.vehicle(selected()?, VehicleCommand::Interact)? {
                    self.select_player(&player)?;
                }
            }
            NativeOpcode::Dismount => {
                if let Some(player) = host.vehicle(selected()?, VehicleCommand::Dismount)? {
                    self.select_player(&player)?;
                }
            }
            NativeOpcode::Remove => {
                self.entities.release(selected()?, host)?;
            }
            NativeOpcode::SetPlayer => {
                ensure!(
                    *selected()? != EntityRef::System,
                    "system context cannot become player"
                );
                host.entity(selected()?, EntityCommand::MakePlayer)?;
                self.entities.player = Some(*selected()?);
            }
            command @ (NativeOpcode::ScriptEnabled | NativeOpcode::ChocoboState3) => {
                ensure!(
                    *selected()? != EntityRef::System,
                    "system context cannot suppress model requests"
                );
                if command == NativeOpcode::ChocoboState3 {
                    host.transition(selected()?, TransitionCommand::ChocoboStateThree)?;
                }
                self.entities.get_mut(selected()?)?.suppressed =
                    command == NativeOpcode::ChocoboState3 || first == 0;
            }
            NativeOpcode::SetModelId => {
                self.entities.get(selected()?)?;
                let model = WorldModel::try_from(u8::try_from(first)?)?;
                host.entity(selected()?, EntityCommand::Model(model))?;
                self.entities.get_mut(selected()?)?.model = model;
            }
            command @ (NativeOpcode::FaceModel | NativeOpcode::CopyPosition) => {
                if let Some(target) = u8::try_from(first)
                    .ok()
                    .and_then(|model| WorldModel::try_from(model).ok())
                    .and_then(|model| self.entities.find(&model))
                {
                    let operation = if command == NativeOpcode::FaceModel {
                        EntityCommand::FaceModel {
                            target,
                            offset: second.wrapping_shl(4) as i16,
                        }
                    } else {
                        EntityCommand::CopyPosition(target)
                    };
                    host.entity(selected()?, operation)?;
                }
            }
            NativeOpcode::ReplaceEntity => self.replace_entity(selected()?, first, host)?,
            command @ (NativeOpcode::SavePoint | NativeOpcode::FacePoint) => {
                if (0..3).contains(&first) {
                    let operation = if command == NativeOpcode::SavePoint {
                        EntityCommand::SavePoint(first as u8)
                    } else {
                        EntityCommand::FacePoint(first as u8)
                    };
                    host.entity(selected()?, operation)?;
                }
            }
            NativeOpcode::Entity(command) => {
                host.entity(selected()?, lower::entity::lower(&command, arguments))?;
            }
            NativeOpcode::Environment(command) => {
                host.presentation(selected()?, lower::environment::lower(&command, arguments)?)?;
            }
            NativeOpcode::Presentation(command) => {
                host.presentation(
                    selected()?,
                    lower::presentation::lower(&command, arguments)?,
                )?;
            }
            NativeOpcode::Transition(command) => {
                host.transition(selected()?, lower::transition::lower(&command, arguments)?)?;
            }
        }
        Ok(Flow::Continue)
    }
}
