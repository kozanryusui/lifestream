//! Converts module, encounter, and vehicle requests into host intent.
//!
//! These requests do not imply transition completion. Their owners apply pending
//! state synchronously and perform simulation work in later world phases.

use crate::{
    host::transition::{ChocoboRouteChoice, TransitionCommand},
    opcode::native::transition::TransitionOpcode,
};
use anyhow::{ensure, Result};
use lifestream_formats::world::WorldFieldDestination;

/// Lowers transition commands without depending on a module dispatcher implementation.
pub(in crate::execute) fn lower(
    opcode: &TransitionOpcode,
    [a, b, _, _]: [i32; 4],
) -> Result<TransitionCommand> {
    Ok(match opcode {
        TransitionOpcode::SetControl => TransitionCommand::Control(a != 0),
        TransitionOpcode::Battle => TransitionCommand::Battle(a),
        TransitionOpcode::Field => TransitionCommand::Field(WorldFieldDestination::try_from(
            u16::try_from(a.wrapping_shl(8) | b)?,
        )?),
        TransitionOpcode::EnableZolom => TransitionCommand::EnableZolom,
        TransitionOpcode::RandomEncounters => TransitionCommand::Encounters(a != 0),
        TransitionOpcode::TinyBroncoFlight => TransitionCommand::TinyBroncoFlight(a != 0),
        TransitionOpcode::SpecialTransition => TransitionCommand::Surface,
        TransitionOpcode::FieldState8 => {
            let destination = u8::try_from(a)?;
            ensure!(
                destination <= 64,
                "world arrival destination outside 0..=64"
            );
            TransitionCommand::Reinitialize(destination)
        }
        TransitionOpcode::ChocoboRoute => TransitionCommand::ChocoboRoute,
        TransitionOpcode::ChocoboChoice => {
            TransitionCommand::ChocoboChoice(ChocoboRouteChoice::from_raw(a)?)
        }
        TransitionOpcode::BattleTimer => TransitionCommand::BattleTimer(a),
    })
}
