//! Map-transition and map-presentation opcode handlers.
//!
//! - `MPJPO`: Enable or disable automatic exit-line transitions.
//! - `PMJMP`: PS1 preload hint, no-op on PC.
//! - `PMJMP2`: PS1 preload wait, dead code on PC.
//! - `MAPJUMP`: Transition to a different field map.
//! - `DSKCG`: Store the current game disc selector.
//! - `MINIGAME`: Start a minigame with a return field, X/Y, walkmesh, and direction.
//! - `LSTMP`: Write the memory-backed previous field map id into FF7 memory.
//! - `MPDSP`: Set map display presentation mode.

use crate::command::{FieldRotation, MapCommand, MapJumpSpawn};
use crate::handler_macros::handlers;
use crate::opcode::*;
use crate::wait_condition::WaitCondition;

handlers!(
    self;
    /// Transition to a different field map.
    ///
    /// The host stores the previous field id when it accepts the jump.
    MapJump {field: u16, x: i16, y: i16, walkmesh: i16, direction: u8}  {
        self.send_map(MapCommand::MapJump {
            field: *field,
            spawn: Some(MapJumpSpawn {
                x: *x,
                y: *y,
                walkmesh: *walkmesh as u16,
                direction: FieldRotation::from_raw(*direction),
            }),
        });
        self.wait(WaitCondition::map_jump());
    },

    /// PMJMP: PS1 preload hint. Writes a destination field id for CD
    /// streaming. No consumer on PC. Intentional no-op.
    PMJmp {jump_id: u16}  {
    },

    /// PMJMP2: PS1 preload completion wait. Dead code on PC — the
    /// completion state is never reached. Intentional no-op.
    PMJmp2 {}  {
    },

    /// Write the previous field map id into a memory address.
    LstMp {bank: Bank, address: u8}  {
        let last_field_id = self.memory().last_field_id();
        self.write_u16(bank.id(), *address, last_field_id);
    },

    /// Enable or disable automatic exit-line transitions.
    MpJpO {setting: InvertedBinarySwitch}  {
        self.set_exit_triggers_enabled(setting.enabled());
        self.send_map(MapCommand::SetExitTriggersEnabled {
            enabled: setting.enabled(),
        });
    },

    /// Set map presentation mode.
    /// Field `junbin5`, entity 0, script 0 sets [`MapDisplayMode::Hidden`]
    /// around movie 29 and restores [`MapDisplayMode::Normal`] afterward.
    MpDsp {mode: MapDisplayMode}  {
        self.send_map(MapCommand::SetMapDisplayMode { mode: *mode });
    },

    /// Store the current game disc selector.
    DskCg {disk: u8}  {
        self.memory().set_disk(*disk);
    },

    /// Start a minigame and define the return map and return position.
    Minigame {map_id: u16, x: i16, y: i16, walkmesh: u16, game_value: MinigameValue, game_type: MinigameType}  {
        let current_field_id = self.current_field_id();
        self.memory().set_last_field_id(current_field_id);
        // The return payload stores walkmesh at VM state +0x22 and direction
        // at +0x24. Field entry projects Z from X/Y on that walkmesh.
        self.send_map(MapCommand::StartMinigame {
            map_id: *map_id,
            x: *x,
            y: *y,
            walkmesh: *walkmesh,
            game_value: *game_value,
            game_type: *game_type,
        });
        self.wait(WaitCondition::map_jump());
    },
);
