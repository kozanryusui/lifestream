//! Battle-domain commands.

use crate::opcode::{BattleModeFlags, BattleTable};

/// A battle command for the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BattleCommand {
    /// Start a battle by battle scene id.
    StartBattle { id: u16 },
    /// Set active battle encounter table.
    SetBattleTable { table_index: BattleTable },
    /// Set random battle enable state.
    SetRandomBattleState { enabled: bool },
    /// Set battle mode flag fields.
    SetBattleFlags { flags: BattleModeFlags },
    /// Trigger game over flow.
    GameOver,
    /// Lock or unlock battle encounters independently of the random-battle flag.
    ///
    /// When enabled the encounter system blocks all battle entry regardless of
    /// the [`SetRandomBattleState`](BattleCommand::SetRandomBattleState) setting.
    SetBattleLock { enabled: bool },
}
