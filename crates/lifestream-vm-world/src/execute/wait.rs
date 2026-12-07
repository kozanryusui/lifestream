//! Implements logical-tick countdowns and native wait ownership.
//!
//! Movement rewinds the executing context. Dialog and script waits rewind the
//! selected context; chocobo waits rewind the executing context. Exit bypasses
//! asynchronous waits but does not manufacture completed physical operations.

use super::Flow;
use crate::{
    entity::context::EventPriority,
    host::{
        presentation::{window::WindowCommand, PresentationCommand},
        query::SystemVariable,
        WorldHost,
    },
    model::WorldModel,
    opcode::native::wait::WaitOpcode,
    vm::VmPhase,
    WorldVm,
};

use anyhow::{Context, Result};

impl WorldVm {
    /// Advances at most one scripted movement step per entity turn.
    pub(super) fn step_wait(
        &mut self,
        host: &mut impl WorldHost,
        consumed: &mut bool,
    ) -> Result<Flow> {
        let executing = self.executing;
        if *consumed {
            let context = self.context_mut(&executing)?;
            context.current.rewind()?;
            return Ok(Flow::Yield);
        }
        let context = self.context_mut(&executing)?;
        context.current.countdown = context.current.countdown.wrapping_sub(1);
        let remaining = context.current.countdown;
        if remaining != 0 {
            context.current.rewind()?;
        } else {
            *consumed = true;
        }
        let selected = self
            .entities
            .selected
            .context("movement step has no selected entity")?;
        host.movement_step(&selected)?;
        Ok(if remaining == 0 {
            Flow::Continue
        } else {
            Flow::Yield
        })
    }

    /// Polls an asynchronous predicate and rewinds the command's documented owner.
    pub(super) fn wait(&mut self, command: &WaitOpcode, host: &mut impl WorldHost) -> Result<Flow> {
        if matches!(&self.phase, VmPhase::Exiting) {
            return Ok(Flow::Continue);
        }
        let selected = self
            .entities
            .selected
            .context("wait has no selected entity")?;
        let mut owner = selected;
        let pending = match command {
            WaitOpcode::Choice => host.system(&selected, SystemVariable::Choice)? < 0,
            WaitOpcode::CloseMessage => {
                host.presentation(&selected, PresentationCommand::Window(WindowCommand::Close))?;
                host.system(&selected, SystemVariable::DialogActive)? != 0
            }
            WaitOpcode::Message => host.system(&selected, SystemVariable::DialogActive)? != 0,
            WaitOpcode::Script => {
                let target = self.context(&self.executing)?.last_target;
                let target = WorldModel::try_from(target)
                    .ok()
                    .and_then(|model| self.entities.find(&model))
                    .unwrap_or(selected);
                self.context(&target)?.current.priority != EventPriority::Base
            }
            WaitOpcode::Chocobo => {
                owner = self.executing;
                host.system(&selected, SystemVariable::ChocoboReady)? == 0
            }
            WaitOpcode::ChocoboActors => {
                owner = self.executing;
                host.system(&selected, SystemVariable::ChocoboActorsActive)? != 0
            }
        };
        if pending {
            let context = self.context_mut(&owner)?;
            context.current.rewind()?;
        }
        Ok(if pending { Flow::Yield } else { Flow::Continue })
    }
}
