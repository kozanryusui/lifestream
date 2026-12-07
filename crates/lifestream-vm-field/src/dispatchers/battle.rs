//! Battle opcode handlers.
//!
//! Opcodes in this module manage battle setup and battle result state:
//!
//! - `BATTLE`: Remove the dialog windows, start a scripted battle encounter and wait for its return.
//! - `BTLON`: Enable or disable random encounters.
//! - `BTLTB`: Select battle table index.
//! - `BTLMD`/`BTMD2`: Configure battle mode flags.
//! - `BTRLD`: Read last battle result into script memory.

use crate::command::{BattleCommand, UiCommand};
use crate::handler_macros::handlers;
use crate::opcode::*;
use crate::wait_condition::WaitCondition;
use lifestream_state::BattleResult;

handlers!(
    self;
    /// Configure battle mode with the 2-byte flag set.
    BtlMd {primary: BattleModeFlagsPrimary, secondary: BattleModeFlagsSecondary}  {
        self.send_battle(BattleCommand::SetBattleFlags {
            flags: BattleModeFlags::from_btlmd(*primary, *secondary),
        });
    },

    /// Configure battle mode with the full 4-byte flag set.
    Btmd2 {primary: BattleModeFlagsPrimary, secondary: BattleModeFlagsSecondary, tertiary: BattleModeFlagsTertiary, quaternary: BattleModeFlagsQuaternary}  {
        self.send_battle(BattleCommand::SetBattleFlags {
            flags: BattleModeFlags::from_btmd2(
                *primary,
                *secondary,
                *tertiary,
                *quaternary,
            ),
        });
    },

    /// Load the result of the last battle into script memory.
    ///
    /// Converts the stored [`BattleResult`] into a 16-bit bitfield and writes
    /// it to the given bank and address:
    /// - [`BattleResult::Victory`] writes `0x0000` (no flags).
    /// - [`BattleResult::Escape`] writes `0x0008`, for escapes and for endings with every
    ///   enemy fled or removed.
    /// - [`BattleResult::Defeat`] writes `0x0001`.
    /// - [`BattleResult::Timeout`] writes `0x0002`.
    ///
    /// Scripts test the word with mask `0x0001` or `0x000b`.
    Btrld {bank: Bank, address: u8}  {
        let bits = match self.memory().last_battle_result() {
            BattleResult::Victory => 0x0000u16,
            BattleResult::Escape => 0x0008u16,
            BattleResult::Defeat => 0x0001u16,
            BattleResult::Timeout => 0x0002u16,
        };
        self.write_u16(bank.id(), *address, bits);
    },

    /// Set the battle encounter table.
    BtlTb {table_index: BattleTable}  {
        self.send_battle(BattleCommand::SetBattleTable {
            table_index: *table_index,
        });
    },

    /// Start a battle encounter by ID and wait until the battle returns.
    Battle {bank: Bank, battle_id: u16}  {
        let battle_id = self.memory().read_u16(bank.id(), *battle_id);
        self.send_ui(UiCommand::ResetWindows);
        self.send_battle(BattleCommand::StartBattle { id: battle_id });
        self.signals_mut().battle_complete = false;
        self.wait(WaitCondition::battle_complete());
    },

    /// Enable or disable random battle encounters on the field.
    BtlOn {setting: InvertedBinarySwitch}  {
        self.send_battle(BattleCommand::SetRandomBattleState {
            enabled: setting.enabled(),
        });
    },
);
