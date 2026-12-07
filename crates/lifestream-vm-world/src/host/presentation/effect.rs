//! Defines script-selected particle bursts and recurring emitter requests.
//!
//! Native effect IDs, slots, and periods are decoded before a host receives
//! presentation intent. Particle appearance and motion belong to the scene.

use anyhow::{bail, Result};
use std::num::NonZeroU8;

/// Names the script particle bursts supported by the world scene.
#[derive(Debug, Clone, Copy)]
pub enum ScriptEffect {
    /// Code 1 emits eight sprites around the selected model.
    Radial,
    /// Code 2 emits smoke behind the selected model.
    Smoke,
    /// Code 3 emits a falling trail behind the selected model.
    Trail,
    /// Code 4 emits the first stationary sprite.
    SpriteA,
    /// Code 5 emits the second stationary sprite.
    SpriteB,
    /// Code 6 emits a rising spark at the model origin.
    Spark,
    /// Code 20 emits the first camera-height-dependent sprite.
    AirA,
    /// Code 21 emits the second camera-height-dependent sprite.
    AirB,
    /// Code 22 emits the third camera-height-dependent sprite.
    AirC,
    /// Code 23 emits the fourth camera-height-dependent sprite.
    AirD,
    /// Other byte codes have no particle behavior.
    NoOp,
}

impl ScriptEffect {
    /// Decodes a native effect byte and preserves unknown byte codes as no-ops.
    pub fn from_raw(raw: i32) -> Result<Self> {
        Ok(match u8::try_from(raw)? {
            1 => Self::Radial,
            2 => Self::Smoke,
            3 => Self::Trail,
            4 => Self::SpriteA,
            5 => Self::SpriteB,
            6 => Self::Spark,
            20 => Self::AirA,
            21 => Self::AirB,
            22 => Self::AirC,
            23 => Self::AirD,
            _ => Self::NoOp,
        })
    }
}

/// Names the two script-addressable recurring particle emitters.
#[derive(Debug, Clone, Copy)]
pub enum EmitterSlot {
    /// Slot 0 retains the first periodic request.
    First,
    /// Slot 1 retains the second periodic request.
    Second,
}

impl EmitterSlot {
    /// Decodes a native emitter slot selector.
    pub fn from_raw(raw: i32) -> Result<Self> {
        match raw {
            0 => Ok(Self::First),
            1 => Ok(Self::Second),
            _ => bail!("world emitter slot outside 0..=1"),
        }
    }
}

/// Decodes a 30 Hz emitter period; zero or bit 7 disables the emitter.
pub fn emitter_period(raw: i32) -> Result<Option<NonZeroU8>> {
    let interval = u8::try_from(raw)?;
    if interval > 0x7f {
        Ok(None)
    } else {
        Ok(NonZeroU8::new(interval))
    }
}
