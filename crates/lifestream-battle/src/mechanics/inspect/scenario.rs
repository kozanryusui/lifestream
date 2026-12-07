//! Supplies HP shortcuts and prepared ending scenarios for offscreen inspection.
//!
//! Scenarios expand into ordinary outcome and command options before the tick
//! loop starts. They then inflict their terminal condition at [`TRIGGER_TICK`]
//! and confirm the result screen. The tick loop reports the tick at which each
//! ending phase starts.

use super::{commands::CommandKind, Options};
use crate::{
    ai::spawn::AiFormation,
    combatant::{
        enemy::EnemyMember, party::PartyMember, state::LiveVitals, status::StatusState,
        ActorIdentity,
    },
    outcome::{presentation::EndingPresentation, state::BattleOutcome},
    presentation::resources::DisplayedActor,
    result::ResultProgress,
    square::{SquareRound, SquareWindow},
    turn::atb::{AtbGauge, AtbState},
    wave::WaveTransition,
};
use lifestream_app::player_input::{FixedPlayerInput, InputButton};

use bevy::prelude::*;
use clap::{Args, ValueEnum};
use lifestream_formats::StatusEffect;

/// Tick at which a scenario applies its terminal condition, after battle entry finishes.
const TRIGGER_TICK: u32 = 90;

/// Ticks between scenario confirm presses on the result screen.
const CONFIRM_INTERVAL: u32 = 15;

/// Item identity of the Smoke Bomb used by the escape scenario.
const SMOKE_BOMB: u16 = 16;

/// Selects HP shortcuts and a prepared ending scenario.
#[derive(Args)]
pub(super) struct ScenarioOptions {
    /// Enemy HP points assigned after construction and clamped to actor maxima.
    #[arg(long, requires = "actors")]
    enemy_hp: Option<u32>,
    /// Party HP points assigned after construction and clamped to actor maxima.
    #[arg(long, requires = "party")]
    party_hp: Option<u32>,
    /// Logic ticks at which every present enemy receives Death, such as each formation of a chained battle.
    #[arg(long, requires = "actors", value_delimiter = ',')]
    kill_enemies_at: Vec<u32>,
    /// Prepared ending whose phase start ticks are printed; use `--tick 900` or more.
    #[arg(long, requires_all = ["party", "ai"])]
    scenario: Option<Scenario>,
    /// Start and exclusive end tick pairs in which the run scenario holds both page buttons; empty holds them from the trigger tick.
    #[arg(long, value_delimiter = ',')]
    run_ticks: Vec<u32>,
}

/// Names a prepared battle ending.
#[derive(Clone, Copy, ValueEnum)]
pub(super) enum Scenario {
    /// Inflicts Death on every enemy.
    Victory,
    /// Inflicts Death on every party member.
    Defeat,
    /// Uses a Smoke Bomb from party actor 0.
    Escape,
    /// Holds both page buttons to run away.
    Run,
}

/// Expands the selected scenario into outcome and command options.
pub(super) fn expand(options: &mut Options) {
    let Some(scenario) = &options.scenario.scenario else {
        return;
    };
    options.outcome.outcome = true;
    if matches!(scenario, Scenario::Escape) {
        let commands = &mut options.commands;
        commands.command = Some(CommandKind::Item);
        commands.command_item = Some(SMOKE_BOMB);
        commands.stock_item = vec![SMOKE_BOMB, 1];
        commands.command_actors = vec![0];
        commands.command_targets = vec![0];
        commands.command_tick = TRIGGER_TICK;
    }
}

/// Assigns the selected HP after actor construction.
///
/// The escape scenario also starts the gauge of party actor 0 at `0xfffe`, so the
/// actor is ready when the Smoke Bomb is submitted.
pub(super) fn install(world: &mut World, options: &ScenarioOptions) {
    if matches!(options.scenario, Some(Scenario::Escape)) {
        let mut gauges = world.query::<(&ActorIdentity, &mut AtbState)>();
        for (identity, mut gauge) in gauges.iter_mut(world) {
            if identity.id.value == 0 {
                gauge.gauge = AtbGauge::Filling { fill: 0xfffe };
            }
        }
    }
    let mut actors = world.query::<(
        &mut LiveVitals,
        Option<&mut DisplayedActor>,
        Has<PartyMember>,
        Has<EnemyMember>,
    )>();
    for (mut vitals, displayed, party, enemy) in actors.iter_mut(world) {
        let hp = match (party, enemy) {
            (true, _) => options.party_hp,
            (_, true) => options.enemy_hp,
            _ => None,
        };
        if let Some(hp) = hp {
            vitals.0.hp = hp.min(vitals.0.hp_max);
            if let Some(mut displayed) = displayed {
                displayed.snapshot.vitals.hp = vitals.0.hp;
            }
        }
    }
}

/// Applies the scenario condition and result confirmation before the fixed battle pass.
///
/// A confirm press replaces menu inputs requested for the same tick.
pub(super) fn advance(world: &mut World, options: &ScenarioOptions, tick: u32) {
    if options.kill_enemies_at.contains(&tick) {
        kill(world, true);
    }
    let Some(scenario) = &options.scenario else {
        return;
    };
    let run = if options.run_ticks.is_empty() {
        tick >= TRIGGER_TICK
    } else {
        options.run_ticks.chunks(2).any(|window| {
            window.first().is_some_and(|start| tick >= *start)
                && window.get(1).is_none_or(|end| tick < *end)
        })
    };
    if matches!(scenario, Scenario::Run) && run {
        world.insert_resource(FixedPlayerInput::pressed([
            InputButton::PagePrevious,
            InputButton::PageNext,
        ]));
    }
    if tick == TRIGGER_TICK && matches!(scenario, Scenario::Victory | Scenario::Defeat) {
        kill(world, matches!(scenario, Scenario::Victory));
    }
    let result = world
        .query::<&ResultProgress>()
        .iter(world)
        .next()
        .is_some();
    if result && tick.is_multiple_of(CONFIRM_INTERVAL) {
        world.insert_resource(FixedPlayerInput::pressed([InputButton::Ok]));
    }
}

/// Inflicts Death on every enemy when `victory` is set, otherwise on every party member.
fn kill(world: &mut World, victory: bool) {
    let mut actors = world.query::<(
        &mut StatusState,
        &mut LiveVitals,
        Has<PartyMember>,
        Has<EnemyMember>,
    )>();
    for (mut statuses, mut vitals, party, enemy) in actors.iter_mut(world) {
        if (victory && enemy) || (!victory && party) {
            statuses.current.insert(&StatusEffect::Death);
            vitals.0.hp = 0;
        }
    }
}

/// Describes the current ending phase for change reports.
pub(super) fn phase(world: &mut World) -> String {
    let outcome = world
        .query::<&BattleOutcome>()
        .iter(world)
        .next()
        .map(|outcome| match outcome {
            BattleOutcome::Combat => "combat".to_string(),
            BattleOutcome::Ending { .. } => "ending scripts".to_string(),
            BattleOutcome::Ready { result, .. } => format!("ready {result:?}"),
            BattleOutcome::Fault { description } => format!("fault {description}"),
        })
        .unwrap_or_else(|| "absent".to_string());
    let formation = world
        .query::<&AiFormation>()
        .iter(world)
        .next()
        .map(|formation| formation.id.value);
    let wave = world
        .query::<&WaveTransition>()
        .iter(world)
        .next()
        .map(|wave| match wave {
            WaveTransition::Leaving { .. } => "leaving",
            WaveTransition::Loading { .. } => "loading",
            WaveTransition::Appearing { .. } => "appearing",
        });
    let outcome = match (formation, wave) {
        (Some(formation), Some(wave)) => format!("formation {formation} {outcome}, wave {wave}"),
        (Some(formation), None) => format!("formation {formation} {outcome}"),
        _ => outcome,
    };
    let square = world
        .query::<&SquareRound>()
        .iter(world)
        .next()
        .map(|round| match &round.window {
            SquareWindow::Greeting => "greeting",
            SquareWindow::Choice { quit: false } => "choice continue",
            SquareWindow::Choice { quit: true } => "choice quit",
            SquareWindow::Prompt => "prompt",
            SquareWindow::Spinning(_) => "spinning",
            SquareWindow::Result => "result",
        });
    let outcome = match square {
        Some(square) => format!("{outcome}, window 28 {square}"),
        None => outcome,
    };
    let presentation = world
        .query::<&EndingPresentation>()
        .iter(world)
        .next()
        .map(|presentation| !presentation.finished());
    let result =
        world
            .query::<&ResultProgress>()
            .iter(world)
            .next()
            .map(|progress| match progress {
                ResultProgress::Fault { description } => format!("fault {description}"),
                progress => format!("{progress:?}"),
            });
    match (presentation, result) {
        (_, Some(result)) => format!("{outcome}, result {result}"),
        (Some(true), None) => format!("{outcome}, ending presentation"),
        _ => outcome,
    }
}
