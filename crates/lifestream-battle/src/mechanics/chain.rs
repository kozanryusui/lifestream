//! Carries enemy HP between the battles of a chained encounter.
//!
//! Formation scripts select persistence by setting battle setup bit `0x04`
//! (AI global word `0x2160`) and writing a group index to word `0x2180`. The
//! final battle chain uses groups 0 to 2. A group holds six HP values, one per
//! enemy slot.
//!
//! | Moment | Behavior |
//! | --- | --- |
//! | First use in a run | Every slot of every group is marked fresh. |
//! | Battle setup, after setup and formation scripts | A fresh slot keeps its formation HP and loses the mark. Otherwise an occupied slot takes the saved HP; zero HP enters Death without a transition and leaves targeting. |
//! | Ending, before end scripts | Current HP of the six enemy slots is saved to the group latched at setup. |
//!
//! [`EnemyHpGroups`] lives for the whole application run, so a chain survives the
//! field scenes between its battles.
//!
//! # Final duel
//!
//! Setup bit `0x08` with a nonzero fill denominator in word `0x2180` selects the
//! final duel. After the setup scripts, [`BattleMode::FinalDuel`] forces Active ATB and the
//! timer rate of battle speed `0x80`, starts party gauges at `0xfffe` and enemy
//! gauges at zero, and empties the party's Limit gauges. Each battle frame
//! advances an elapsed counter; displayed Limit gauges rise toward
//! `elapsed * 0xff / denominator` until the actor uses a Limit in the battle;
//! the original keeps that fill for the whole duel, so a used Limit fills
//! again. The command window keeps only the first
//! command row, and Limit attacks use the multi-target camera word.

use crate::{
    ai::globals::{AiGlobals, SetupFlags},
    combatant::{
        limit::LimitGauge,
        state::{ActorFlags, AiActor, LiveVitals},
        status::StatusState,
    },
    mode::BattleMode,
    turn::{
        atb::{AtbGauge, AtbState},
        clock::{TimerHolds, TimerPolicy},
    },
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use lifestream_state::AtbMode;
use lifestream_vm_battle::memory::MemoryAccess;
use log::warn;
use std::num::NonZeroU16;

/// AI global byte offset of the setup parameter word (`0x2180`).
const SETUP_PARAMETER: usize = 0x30;

/// Enemy slots per group.
const SLOTS: usize = 6;

/// Groups whose fresh marks fit in a 32-bit mask: `6 * 5 = 30` bits.
const GROUPS: usize = 5;

/// First AI lane of the enemy slots.
const FIRST_ENEMY_LANE: usize = 4;

/// Status-clock increment of battle speed `0x80`:
/// `0x10000 / ((0x80 * 0x1e0 / 0x100 + 0x78) * 2) = 0x10000 / 0x2d0 = 91`.
const FINAL_DUEL_BASE: u32 = 0x10000 / ((0x80 * 0x1e0 / 0x100 + 0x78) * 2);

/// Starting gauge of party actors in the final duel.
const FULL_GAUGE: u16 = 0xfffe;

/// Holds the Limit gauge fill clock of the final duel.
///
/// [`setup`] stores it in [`BattleMode::FinalDuel`] after the setup scripts.
/// [`advance_duel`] counts battle frames; ATB timers read the fill target and
/// the menu and Limit preparation read the mode.
pub(crate) struct FinalDuel {
    /// Battle frames after which the displayed Limit gauge target reaches full.
    pub denominator: NonZeroU16,
    /// Unpaused battle frames since the duel started.
    pub elapsed: u32,
}

impl FinalDuel {
    /// Returns the displayed Limit gauge target, `elapsed * 0xff / denominator`, clamped to `0xff`.
    pub(crate) fn limit_target(&self) -> u8 {
        let target = u64::from(self.elapsed) * 0xff / u64::from(self.denominator.get());
        u8::try_from(target.min(0xff)).unwrap_or(u8::MAX)
    }
}

/// Holds the saved enemy HP of chained battles for the application run.
#[derive(Resource, Default)]
pub(crate) struct EnemyHpGroups {
    /// Whether the fresh marks were set by the first persistent battle.
    initialized: bool,
    /// Fresh mark per group slot at bit `group * 6 + slot`.
    fresh: u32,
    /// Saved HP points per group and enemy slot.
    hp: [[u32; SLOTS]; GROUPS],
    /// Group latched by the current battle's setup; absent without persistence.
    latched: Option<usize>,
}

/// Restores saved enemy HP after the setup and formation scripts of a battle.
///
/// Does nothing unless the setup flags request persistence. An out-of-range
/// group index is an error.
pub(crate) fn restore(world: &mut World, root: Entity) -> Result<()> {
    let (setup, group) = match world.get::<AiGlobals>(root) {
        Some(globals) => (
            SetupFlags::read(globals)?,
            MemoryAccess::Word {
                byte: SETUP_PARAMETER,
            }
            .read(&globals.bytes)?,
        ),
        None => return Ok(()),
    };
    if !setup.persists_enemy_hp {
        if let Some(mut groups) = world.get_resource_mut::<EnemyHpGroups>() {
            groups.latched = None;
        }
        return Ok(());
    }
    let group = usize::try_from(group)?;
    ensure!(group < GROUPS, "enemy HP group {group} is out of range");
    let saved = {
        let mut groups = world.resource_mut::<EnemyHpGroups>();
        if !groups.initialized {
            groups.initialized = true;
            groups.fresh = u32::MAX;
        }
        groups.latched = Some(group);
        let mut saved = [None; SLOTS];
        for (slot, value) in saved.iter_mut().enumerate() {
            let bit = 1u32 << (group * SLOTS + slot);
            if groups.fresh & bit != 0 {
                groups.fresh &= !bit;
            } else {
                *value = Some(groups.hp[group][slot]);
            }
        }
        saved
    };
    let mut actors =
        world.query::<(&AiActor, &mut LiveVitals, &mut StatusState, &mut ActorFlags)>();
    for (actor, mut vitals, mut statuses, mut flags) in actors.iter_mut(world) {
        let Some(slot) = usize::from(&actor.slot).checked_sub(FIRST_ENEMY_LANE) else {
            continue;
        };
        let Some(Some(hp)) = saved.get(slot) else {
            continue;
        };
        vitals.0.hp = (*hp).min(vitals.0.hp_max);
        if vitals.0.hp == 0 {
            // Both snapshots take Death, so no death transition or reaction runs.
            statuses.current.insert(&StatusEffect::Death);
            statuses.previous.insert(&StatusEffect::Death);
            flags.leave_combat();
        }
    }
    Ok(())
}

/// Saves the enemy slots' current HP to the latched group when the ending latches.
pub(crate) fn save(world: &mut World) {
    let Some(group) = world
        .get_resource::<EnemyHpGroups>()
        .and_then(|groups| groups.latched)
    else {
        return;
    };
    let mut values = [0; SLOTS];
    let mut actors = world.query::<(&AiActor, &LiveVitals)>();
    for (actor, vitals) in actors.iter(world) {
        if let Some(value) = usize::from(&actor.slot)
            .checked_sub(FIRST_ENEMY_LANE)
            .and_then(|slot| values.get_mut(slot))
        {
            *value = vitals.0.hp;
        }
    }
    if let Some(mut groups) = world.get_resource_mut::<EnemyHpGroups>() {
        if let Some(target) = groups.hp.get_mut(group) {
            *target = values;
        }
    }
}

/// Starts the final duel after the setup scripts when the setup flags select it.
pub(crate) fn setup(world: &mut World, root: Entity) -> Result<()> {
    let (setup, parameter) = match world.get::<AiGlobals>(root) {
        Some(globals) => (
            SetupFlags::read(globals)?,
            MemoryAccess::Word {
                byte: SETUP_PARAMETER,
            }
            .read(&globals.bytes)?,
        ),
        None => return Ok(()),
    };
    if !setup.final_duel {
        return Ok(());
    }
    let denominator = u16::try_from(parameter)
        .ok()
        .and_then(NonZeroU16::new)
        .context("final duel fill denominator is zero")?;
    let mut mode = world
        .get_mut::<BattleMode>(root)
        .context("battle mode is absent at final duel setup")?;
    // The modes exclude each other; only an ordinary battle becomes the final duel.
    if !matches!(*mode, BattleMode::Ordinary) {
        warn!("Final duel setup ignored in a special battle mode");
        return Ok(());
    }
    *mode = BattleMode::FinalDuel(FinalDuel {
        denominator,
        elapsed: 0,
    });
    if let Some(mut policy) = world.get_mut::<TimerPolicy>(root) {
        policy.mode = AtbMode::Active;
        policy.base = FINAL_DUEL_BASE;
    }
    let mut actors = world.query::<(
        &AiActor,
        &ActorFlags,
        &mut AtbState,
        Option<&mut LimitGauge>,
    )>();
    for (actor, flags, mut atb, gauge) in actors.iter_mut(world) {
        let lane = usize::from(&actor.slot);
        if lane < 3 {
            atb.gauge = AtbGauge::Filling { fill: FULL_GAUGE };
        } else if lane >= FIRST_ENEMY_LANE && flags.in_combat() {
            atb.gauge = AtbGauge::Filling { fill: 0 };
        }
        if let Some(mut gauge) = gauge {
            gauge.amount = 0;
            gauge.target = 0;
            gauge.displayed = 0;
            atb.limit_boost = false;
        }
    }
    Ok(())
}

/// Counts unpaused battle frames of the final duel in [`FixedUpdate`] on battle frames.
pub(crate) fn advance_duel(mut modes: Query<(&mut BattleMode, &TimerHolds)>) {
    for (mut mode, holds) in &mut modes {
        if let BattleMode::FinalDuel(duel) = &mut *mode {
            if !holds.paused {
                duel.elapsed = duel.elapsed.saturating_add(1);
            }
        }
    }
}
