//! Applies the battle commands of field scripts to field encounter state.
//!
//! Scripted battles become [`StartEncounter`] messages and mark the
//! [`FieldExitFrame`]. Mode flags, the
//! encounter table and the random battle switch latch in
//! [`FieldEncounterSettings`]. Game over becomes [`FieldGameOverRequest`].
//! Battle lock commands are logged and have no effect yet.

use crate::encounter::{start_encounter, FieldEncounterSettings, FieldGameOverRequest};
use crate::FieldExitFrame;
use lifestream_app::game::encounter::StartEncounter;

use bevy::ecs::{message::MessageWriter, system::SystemParam};
use bevy::prelude::*;
use lifestream_vm_field::BattleCommand;
use log::info;

/// Groups the encounter settings and the battle message writers.
#[derive(SystemParam)]
pub(super) struct FieldBattleCommandTargets<'w> {
    /// Battle settings that scripts select.
    settings: ResMut<'w, FieldEncounterSettings>,
    /// Writer for battle requests.
    requests: MessageWriter<'w, StartEncounter>,
    /// Writer for script game over requests.
    game_overs: MessageWriter<'w, FieldGameOverRequest>,
    /// Frame marker that a battle request sets.
    exit: ResMut<'w, FieldExitFrame>,
}

/// Applies a battle command of a field script.
pub(super) fn apply(command: &BattleCommand, targets: &mut FieldBattleCommandTargets) {
    match command {
        BattleCommand::StartBattle { id } => {
            let request = start_encounter(*id, &targets.settings.flags);
            targets.requests.write(request);
            targets.exit.requested = true;
            targets.exit.battle = true;
        }
        BattleCommand::SetBattleFlags { flags } => {
            targets.settings.flags = *flags;
        }
        BattleCommand::SetBattleTable { table_index } => {
            targets.settings.table = *table_index;
        }
        BattleCommand::SetRandomBattleState { enabled } => {
            targets.settings.random_disabled = !enabled;
        }
        BattleCommand::GameOver => {
            targets.game_overs.write(FieldGameOverRequest);
        }
        // The lock only preserves a formation chosen by the debug battle menu,
        // which vanilla scripts reach in the debug rooms alone.
        BattleCommand::SetBattleLock { .. } => {
            info!("Ignored field battle command: {command:?}");
        }
    }
}
