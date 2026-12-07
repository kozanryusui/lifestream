//! Applies scalar physical operations for console inspection.
//!
//! Positions retain native integer units for placement/readback. Geometry-dependent
//! operations fail instead of supplying a fabricated movement or heading result.

use super::host::InspectionHost;

use anyhow::{bail, Context, Result};
use lifestream_vm_world::{entity::EntityRef, host::entity::EntityCommand};

/// Retains host-owned scalar parameters visible to later instructions.
#[derive(Debug, Default, Clone)]
pub(super) struct Physical {
    /// Current native X world coordinate, changed by placement commands.
    pub x: i32,
    /// Current native Y world coordinate, changed by altitude commands.
    pub y: i32,
    /// Current native Z world coordinate, changed by placement commands.
    pub z: i32,
    /// Target facing in 0x1000 units per turn.
    pub facing: u16,
    /// Movement heading in 0x1000 units per turn.
    pub direction: u16,
    /// Scripted horizontal displacement magnitude in native units per tick.
    pub speed: u16,
    /// Signed vertical render offset in native world units.
    pub offset: i16,
    /// Offset decrease in native units per scripted step.
    pub offset_step: i8,
    /// Height increase in native units per scripted step.
    pub altitude_step: i8,
    /// Whether the script suppresses entity presentation.
    pub hidden: bool,
    /// Forced animation selector, zero for automatic selection.
    pub clip: i8,
    /// Whether forced animation loops; no animation clock runs in this host.
    pub repeat: bool,
}

impl InspectionHost {
    /// Applies supported scalar commands and rejects physical simulation requests.
    pub(super) fn mutate(&mut self, entity: &EntityRef, command: &EntityCommand) -> Result<()> {
        let state = self
            .entities
            .get_mut(entity)
            .context("unknown host entity")?;
        match command {
            EntityCommand::Speed {
                value,
                times_sixteen,
            } => {
                state.speed = u16::from(*value) * if *times_sixteen { 16 } else { 1 };
            }
            EntityCommand::Facing(value) => {
                state.facing = *value;
                state.direction = *value;
            }
            EntityCommand::Mesh { x, z } => {
                state.x = x.wrapping_shl(13) | (state.x & 0x1fff);
                state.z = z.wrapping_shl(13) | (state.z & 0x1fff);
            }
            EntityCommand::Local { x, z } => {
                state.x = (state.x & !0x1fff) | i32::from(*x);
                state.z = (state.z & !0x1fff) | i32::from(*z);
            }
            EntityCommand::OffsetStep(value) => state.offset_step = *value,
            EntityCommand::Offset(value) => state.offset = *value,
            EntityCommand::Animation { clip, repeat } => {
                state.clip = *clip;
                state.repeat = *repeat;
            }
            EntityCommand::Direction(value) => state.direction = *value,
            EntityCommand::Hidden(value) => state.hidden = *value,
            EntityCommand::AltitudeStep(value) => state.altitude_step = *value,
            EntityCommand::Altitude(value) => state.y = *value,
            EntityCommand::Model(_)
            | EntityCommand::MakePlayer
            | EntityCommand::ResetSpecialMotion => {}
            _ => bail!("inspector cannot simulate physical operation {command:?}"),
        }
        Ok(())
    }
}
