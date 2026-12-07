//! Installs scene turn owners and selects starting actor gauges.
//!
//! Construction runs after party and enemy combat registration. Draws follow AI
//! lane order, preserving physical slot gaps. The accepted root owns timer policy,
//! command queues, readiness, inventory and gameplay random state until teardown.

use super::{
    atb::{AtbGauge, AtbState},
    clock::{EntryHold, PhaseHolds, TimerHolds, TimerPolicy, TimerSteps},
    command::{ActiveCommand, CommandIntents, PendingCommands},
    escape::EscapeAttempt,
    prompt::CommandPrompt,
    ready::ReadyActors,
    PreparedTurns,
};
use crate::{
    combatant::{
        state::{ActorFlags, AiActor},
        status::StatusState,
    },
    inventory::BattleInventory,
    random::BattleRandom,
    status::{
        periodic::{PeriodicDeaths, PeriodicHp},
        StatusClock, StatusTimers,
    },
};

use lifestream_app::game::GameMemory;

use bevy::prelude::*;
use lifestream_formats::{BattleLayout, StatusEffect};
use rand::{rngs::SmallRng, RngExt, SeedableRng};

/// Installs gauges and turn owners on scene root `root` during scene construction in [`Last`] after combat registration.
pub(crate) fn spawn(
    In((root, prepared)): In<(Entity, PreparedTurns)>,
    mut commands: Commands,
    memory: Res<GameMemory>,
    actors: Query<(Entity, &AiActor, &ActorFlags, &StatusState)>,
) {
    // The fixed seed lets the inspector replay a battle; game battles get a new seed each time.
    let mut random = BattleRandom {
        rng: SmallRng::seed_from_u64(prepared.seed),
    };
    let mut ordered: Vec<_> = actors
        .iter()
        .map(|(entity, ai, flags, statuses)| {
            let lane = usize::from(&ai.slot);
            let active = if lane < 3 {
                !statuses.current.contains(&StatusEffect::Death)
                    && !statuses.current.contains(&StatusEffect::Imprisoned)
            } else {
                flags.in_combat()
            };
            (lane, entity, active)
        })
        .collect();
    ordered.sort_by_key(|(lane, ..)| *lane);
    let mut draws = Vec::new();
    let mut largest = 0u16;
    for (lane, entity, active) in ordered {
        let draw = if active {
            random.rng.random::<u16>() >> 1
        } else {
            0
        };
        largest = largest.max(draw);
        draws.push((lane, entity, active, draw));
    }
    for (lane, entity, active, draw) in draws {
        let fill = if !active {
            0
        } else {
            match prepared.layout {
                BattleLayout::Normal | BattleLayout::ForcedFrontRow => draw + (0xe000 - largest),
                BattleLayout::BackAttack | BattleLayout::PincerAttack => {
                    if lane < 3 {
                        0
                    } else {
                        draw + (0xf000 - largest)
                    }
                }
                _ => {
                    if lane < 3 {
                        0xfffe
                    } else {
                        draw >> 3
                    }
                }
            }
        };
        commands.entity(entity).insert((
            AtbState {
                gauge: AtbGauge::from_fill(fill),
                limit_boost: false,
            },
            StatusTimers::default(),
            PeriodicHp::default(),
        ));
    }
    commands.entity(root).insert((
        TimerPolicy {
            mode: prepared.mode.clone(),
            base: prepared.base,
            dexterity_denominator: prepared.dexterity_denominator,
        },
        // The opening phase holds timers, menus and AI until the entry countdown ends.
        TimerHolds {
            phase: PhaseHolds {
                entry: true,
                ..default()
            },
            ..default()
        },
        EntryHold::new(0x3d, &prepared.layout, &prepared.formation),
        EscapeAttempt::new(prepared.escape_counter, &prepared.layout),
        TimerSteps::default(),
        StatusClock::default(),
        PeriodicDeaths::default(),
        CommandPrompt::default(),
        ReadyActors::default(),
        CommandIntents::default(),
        PendingCommands::default(),
        ActiveCommand::default(),
        BattleInventory::prepare(&memory.memory),
        random,
    ));
}
