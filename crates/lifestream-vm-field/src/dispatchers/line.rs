//! Line-trigger opcode handlers.
//!
//! - `LINE`: Define literal line-trigger geometry for the current entity.
//! - `SLINE`: Move the current entity's line trigger to bank-resolved endpoints.
//! - `LINON`: Enable or disable the current entity's line trigger.

use crate::command::{EntityCommand, LineTriggerUpdate};
use crate::handler_macros::handlers;
use crate::opcode::*;

handlers!(
    self;
    /// Define a line trigger's geometry using literal coordinates.
    Line {x1: i16, y1: i16, z1: i16, x2: i16, y2: i16, z2: i16}  {
        self.send_entity(EntityCommand::SetLineTrigger {
            entity: self.entity_idx(),
            update: LineTriggerUpdate::Define,
            x1: *x1,
            y1: *y1,
            z1: *z1,
            x2: *x2,
            y2: *y2,
            z2: *z2,
        });
    },

    /// Move a line trigger's endpoints to bank-resolved coordinates.
    ///
    /// The enabled state and the edge state of the trigger stay.
    SLine {x1_y1_banks: BankPair, z1_x2_banks: BankPair, y2_z2_banks: BankPair, x1: i16, y1: i16, z1: i16, x2: i16, y2: i16, z2: i16}  {
        let x1 = self.memory().read_i16(x1_y1_banks.high(), *x1);
        let y1 = self.memory().read_i16(x1_y1_banks.low(), *y1);
        let z1 = self.memory().read_i16(z1_x2_banks.high(), *z1);
        let x2 = self.memory().read_i16(z1_x2_banks.low(), *x2);
        let y2 = self.memory().read_i16(y2_z2_banks.high(), *y2);
        let z2 = self.memory().read_i16(y2_z2_banks.low(), *z2);

        self.send_entity(EntityCommand::SetLineTrigger {
            entity: self.entity_idx(),
            update: LineTriggerUpdate::Move,
            x1,
            y1,
            z1,
            x2,
            y2,
            z2,
        });
    },

    /// Enable or disable this entity's line trigger.
    LinOn {setting: BinarySwitch}  {
        self.current_entity_mut().set_interactive(setting.enabled());
        self.send_entity(EntityCommand::SetLineTriggerEnabled {
            entity: self.entity_idx(),
            enabled: setting.enabled(),
        });
    },
);
