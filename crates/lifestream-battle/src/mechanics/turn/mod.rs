//! Owns battle readiness, timer policy and command scheduling.
//!
//! Scene construction installs timer policy, readiness and command queues on
//! the battle root. Actors own their ATB gauges. Fixed execution
//! advances timers before command selection; teardown retires these owners together.

pub(crate) mod atb;
pub(crate) mod clock;
pub(crate) mod command;
pub(crate) mod escape;
pub(crate) mod finish;
pub(crate) mod prompt;
pub(crate) mod ready;
pub(crate) mod select;
pub(crate) mod spawn;
pub(crate) mod submit;

use crate::{catalog::FormationId, combatant::party::PreparedParty};

use anyhow::{ensure, Context, Result};
use lifestream_formats::BattleLayout;
use lifestream_state::{AtbMode, FF7Memory};
use std::num::NonZeroU32;

/// Holds timer construction inputs until the battle roster exists.
pub(crate) struct PreparedTurns {
    /// Saved ATB mode latched during preparation.
    pub mode: AtbMode,
    /// Status-clock increment per 60 Hz step, derived from saved battle speed.
    pub base: u32,
    /// Rounded-up mean persistent party Dexterity plus 0x32.
    pub dexterity_denominator: NonZeroU32,
    /// Formation layout used to select starting gauges and targeting groups.
    pub layout: BattleLayout,
    /// Logical formation identity used by setup exceptions.
    pub formation: FormationId,
    /// Formation escape counter: held escape intervals needed before the party escapes.
    pub escape_counter: u16,
    /// Caller-supplied gameplay seed, consumed at scene construction.
    pub seed: u64,
}

/// Latches saved timer settings and persistent party Dexterity before acceptance.
pub(crate) fn prepare(
    memory: &FF7Memory,
    party: Option<&PreparedParty>,
    layout: &BattleLayout,
    formation: &FormationId,
    escape_counter: u16,
    seed: u64,
) -> Result<PreparedTurns> {
    let mut sum = 0u32;
    let mut count = 0u32;
    if let Some(party) = party {
        ensure!(
            party.members.len() <= 3,
            "battle timer party exceeds three slots"
        );
        for (_, character) in &party.members {
            let record = memory
                .character_record(&character.identity)
                .context("timer party member has no persistent record")?;
            sum += u32::from(record.dexterity);
            count += 1;
        }
    }
    let mean = if count == 0 { 0 } else { sum.div_ceil(count) };
    let dexterity_denominator =
        NonZeroU32::new(mean + 0x32).context("battle timer denominator is zero")?;
    let settings = &memory.config().settings;
    // Raw speed scales by 0x1e0/0x100, then adds 0x78 before the doubled divisor.
    let base = 0x10000 / ((u32::from(settings.battle_speed) * 0x1e0 / 0x100 + 0x78) * 2);
    Ok(PreparedTurns {
        mode: settings.atb_mode(),
        base,
        dexterity_denominator,
        layout: *layout,
        formation: *formation,
        escape_counter,
        seed,
    })
}
