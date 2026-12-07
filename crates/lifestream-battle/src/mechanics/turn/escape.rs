//! Runs manual escape while the player holds both page buttons.
//!
//! Turn construction installs [`EscapeAttempt`] on the scene root with the
//! formation's escape counter. [`sample`] runs after ATB advancement and counts
//! held timer steps; enough held time lowers the counter. [`attempt`] runs on
//! battle frames: it ends the battle as an escape once the counter reaches
//! zero, shows "Can't escape!" in battles that forbid it, and selects the party
//! idle poses.
//!
//! | Rule | Value |
//! | --- | --- |
//! | Sample interval | `0x2000` accumulated base-increment units |
//! | Counter decrease | more than half of the samples held, and a random word below `0x4000` |
//! | Preemptive and side layouts | counter starts at 1 and the random check always passes |
//! | Escape blocked | formation not escapable, no party actor whose timer runs, or a pincer attack with enemies left on both sides |
//!
//! In a pincer attack an enemy side counts as cleared when it has no enemy that
//! is still in the battle and has flag `0x08` or `0x10`. Escape stays blocked
//! until one side is cleared (formation 43 outside Kalm: a Prowler on one side
//! and two Kalm Fangs on the other).
//!
//! Party idle selectors, in priority order:
//!
//! | Selector | Condition |
//! | --- | --- |
//! | `0x02` | Death shown |
//! | `0x0d` | escape end flag set; the selector stays until the ending pose replaces it |
//! | `0x0d` | no end flag, both page buttons held, and the actor's timer runs (also in battles that forbid escape) |
//! | `0x01` | no end flag, and shown HP times 4 below shown maximum HP, or Sleep, Poison, Silence, Death Sentence, Paralysis, Darkness or Dual Drain shown (mask `0x0e20008c`) |
//! | `0x00` | otherwise |

use crate::{
    action::{
        result::ResultMessage,
        target::{FormationGroup, TargetRelations, TargetingPolicy},
    },
    actor::{placement::FormationArrangement, pose::IdlePose},
    ai::globals::AiGlobals,
    combatant::{
        state::{ActorFlags, AiActor, CombatStats},
        status::{StatusSet, StatusState},
    },
    message,
    outcome::state::{BattleOutcome, EndFlags},
    presentation::resources::DisplayedActor,
    random::BattleRandom,
    status::periodic::PeriodicHp,
    turn::{
        atb::increment,
        clock::{TimerHolds, TimerPolicy, TimerSteps},
    },
};
use lifestream_app::player_input::{FixedPlayerInput, InputButton};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{BattleLayout, StatusEffect};
use lifestream_state::BattleResult;
use log::error;
use rand::RngExt;

/// Base-increment units that complete an escape sample interval.
const SAMPLE_INTERVAL: u16 = 0x2000;

/// Random words below this value let a held interval lower the counter.
const RANDOM_LIMIT: u16 = 0x4000;

/// Party idle selector shown while the player attempts to escape.
const ATTEMPT_POSE: u8 = 0x0d;

/// Party idle selector for low HP and weakening statuses.
const WEAK_POSE: u8 = 0x01;

/// Party idle selector for dead actors.
const DEAD_POSE: u8 = 0x02;

/// Idle selector of a member held captive in captivity mode 3, such as Carry Armor's Arm Grab.
const CAPTIVE_POSE: u8 = 0x13;

/// Battle text entry "Can't escape!".
const CANNOT_ESCAPE: usize = 0x36;

/// Tracks the manual escape counter and its held-input samples.
///
/// Turn construction inserts it on the scene root. [`sample`] and [`attempt`]
/// own its fields until scene teardown.
#[derive(Component)]
pub(crate) struct EscapeAttempt {
    /// Remaining successful intervals before escape; zero means the party escapes.
    counter: u16,
    /// Counter value at the last eligible attempt; sampling runs only while it matches.
    checkpoint: u16,
    /// Timer steps with both page buttons held in the current interval.
    held: u16,
    /// Timer steps in the current interval.
    total: u16,
    /// Base-increment units in the current interval.
    accumulator: u16,
    /// Random word drawn on each battle frame for the next counter decision.
    random: u16,
    /// Whether the layout skips the random check (preemptive and side layouts).
    certain: bool,
}

impl EscapeAttempt {
    /// Starts the counter from the formation value; preemptive and side layouts start at 1.
    pub(crate) fn new(counter: u16, layout: &BattleLayout) -> Self {
        let certain = matches!(
            layout,
            BattleLayout::Preemptive
                | BattleLayout::SideAttack
                | BattleLayout::PincerAttack2
                | BattleLayout::SideAttack2
                | BattleLayout::SideAttack3
        );
        let counter = if certain { 1 } else { counter };
        Self {
            counter,
            checkpoint: counter,
            held: 0,
            total: 0,
            accumulator: 0,
            random: 0,
            certain,
        }
    }
}

/// Reports whether both escape buttons are held in the current fixed frame.
fn held(input: &FixedPlayerInput) -> bool {
    input.is_held(InputButton::PagePrevious) && input.is_held(InputButton::PageNext)
}

/// Samples held escape input on each active timer step, after ATB advancement in [`FixedUpdate`].
pub(crate) fn sample(
    input: Res<FixedPlayerInput>,
    mut roots: Query<(&mut EscapeAttempt, &TimerPolicy, &TimerSteps)>,
) {
    let held = held(&input);
    for (mut escape, policy, steps) in &mut roots {
        for _ in 0..steps.count {
            if escape.counter == 0 || escape.counter != escape.checkpoint {
                continue;
            }
            if held {
                escape.held = escape.held.saturating_add(1);
            }
            escape.total = escape.total.saturating_add(1);
            escape.accumulator = escape
                .accumulator
                .wrapping_add(u16::try_from(policy.base).unwrap_or(u16::MAX));
            if escape.accumulator <= SAMPLE_INTERVAL {
                continue;
            }
            escape.accumulator -= SAMPLE_INTERVAL;
            // More than half of the interval's samples must be held.
            if u32::from(escape.total) < u32::from(escape.held) * 2
                && (escape.random < RANDOM_LIMIT || escape.certain)
            {
                escape.counter -= 1;
            }
            escape.held = 0;
            escape.total = 0;
        }
    }
}

/// Applies escape attempts on battle frames in [`FixedUpdate`], before outcome sampling.
///
/// Attempts count only while no end flag is set. Once the outcome is decided,
/// party members with current or settled Death switch to the dead selector,
/// and the others leave the run selector unless the battle ends as an escape.
/// In an escapable battle with a party actor whose timer runs and, in a pincer
/// attack, a cleared enemy side, the attempt keeps the counter's checkpoint
/// current, and the attempt that observes the counter reaching zero sets the
/// escape end flag and [`TimerHolds::decided`], so selection admits only
/// class-0 work from that frame on. Otherwise the attempt queues "Can't escape!" when no message
/// is shown or waiting. The system then writes the party idle selectors of the
/// module table; [`crate::actor::pose::switch`] shows them later in the frame.
pub(crate) fn attempt(world: &mut World) {
    if let Err(failure) = run(world) {
        error!("Battle escape attempt failed: {failure:#}");
    }
}

/// Runs [`attempt`] and reports failures to its caller.
fn run(world: &mut World) -> Result<()> {
    let mut roots = world.query_filtered::<Entity, With<EscapeAttempt>>();
    let Ok(root) = roots.single(world) else {
        return Ok(());
    };
    let outcome = world.get::<BattleOutcome>(root);
    if !outcome.is_none_or(|outcome| matches!(outcome, BattleOutcome::Combat)) {
        let escaping = match outcome {
            Some(BattleOutcome::Ending { flags }) => flags.escape,
            Some(BattleOutcome::Ready { result, .. }) => matches!(result, BattleResult::Escape),
            _ => false,
        };
        // A decided battle collapses dead party members at once, also a member
        // whose Death has not settled yet, so the last victim before a game
        // over plays its death. With an end flag the idle table of the
        // original shows the record pose, so survivors leave the run pose
        // unless the party escapes.
        let mut poses = world.query::<(&AiActor, &StatusState, &mut IdlePose)>();
        for (actor, statuses, mut pose) in poses.iter_mut(world) {
            if usize::from(&actor.slot) >= 3 {
                continue;
            }
            let dead = statuses.settled.contains(&StatusEffect::Death)
                || statuses.current.contains(&StatusEffect::Death);
            let selector = if dead {
                DEAD_POSE
            } else if !escaping && pose.selector == ATTEMPT_POSE {
                0
            } else {
                pose.selector
            };
            if pose.selector != selector {
                pose.selector = selector;
            }
        }
        return Ok(());
    }
    // The original refreshes this word on every frame, held or not.
    let random = world
        .get_mut::<BattleRandom>(root)
        .context("escape random state is absent")?
        .rng
        .random::<u16>();
    world
        .get_mut::<EscapeAttempt>(root)
        .context("escape state disappeared")?
        .random = random;
    let held = world.get_resource::<FixedPlayerInput>().is_some_and(held);
    let mut party = world.query::<(Entity, &AiActor, &CombatStats, &StatusState)>();
    let policy = world
        .get::<TimerPolicy>(root)
        .context("escape timer policy is absent")?;
    let captivity = world
        .get::<TargetingPolicy>(root)
        .map_or(0, |targeting| targeting.captivity_mode);
    // Party actors whose timers run can attempt; Death, Stop, Sleep and similar statuses stop them.
    let mobile: Vec<_> = party
        .iter(world)
        .filter(|(_, actor, stats, statuses)| {
            let lane = usize::from(&actor.slot);
            lane < 3
                && !statuses.settled.contains(&StatusEffect::Death)
                && increment(policy, lane, stats, &statuses.settled, captivity) != 0
        })
        .map(|(entity, ..)| entity)
        .collect();
    let flags = EndFlags::read(world, root)?;
    if held && flags.is_empty() {
        let (escapable, pincer) =
            world
                .get::<FormationArrangement>(root)
                .map_or((false, false), |arrangement| {
                    (
                        arrangement.escapable,
                        matches!(arrangement.layout, BattleLayout::PincerAttack),
                    )
                });
        // A pincer side stays closed while it holds an enemy that is in the
        // battle and has flag 0x08 (targetable) or 0x10 (main script runs).
        let mut first = false;
        let mut second = false;
        if pincer {
            let mut enemies = world.query::<(&AiActor, &ActorFlags, &TargetRelations)>();
            for (actor, actor_flags, relations) in enemies.iter(world) {
                if usize::from(&actor.slot) < 4 || relations.excluded || !actor_flags.in_combat() {
                    continue;
                }
                first |= relations.group == FormationGroup::FirstOuter;
                second |= relations.group == FormationGroup::SecondOuter;
            }
        }
        if escapable && !mobile.is_empty() && !(first && second) {
            let mut escape = world
                .get_mut::<EscapeAttempt>(root)
                .context("escape state disappeared")?;
            let success = escape.counter == 0 && escape.checkpoint != escape.counter;
            escape.checkpoint = escape.counter;
            if success {
                world
                    .get::<AiGlobals>(root)
                    .context("escape end flags are absent")?;
                let mut flags = EndFlags::read(world, root)?;
                flags.escape = true;
                flags.write(world, root)?;
                // The latch decides the battle at once: selection admits only
                // class-0 work from now on, so no new attack starts before the
                // next action boundary samples the end flags.
                if let Some(mut holds) = world.get_mut::<TimerHolds>(root) {
                    holds.decided = true;
                }
            }
        } else {
            // The text shows while the buttons stay held and leaves the frame after release.
            message::overlay(
                world,
                &ResultMessage {
                    entry: CANNOT_ESCAPE,
                    parameters: Vec::new(),
                    duration: None,
                    delay: 0,
                    sound: false,
                },
                1,
            )?;
        }
    }
    let flags = EndFlags::read(world, root)?;
    let captivity = world
        .get::<TargetingPolicy>(root)
        .map_or(0, |policy| policy.captivity_mode);
    let mut poses = world.query::<(
        Entity,
        &AiActor,
        &DisplayedActor,
        &StatusState,
        Option<&PeriodicHp>,
        &mut IdlePose,
    )>();
    for (entity, actor, displayed, statuses, periodic, mut pose) in poses.iter_mut(world) {
        if usize::from(&actor.slot) >= 3 {
            continue;
        }
        let preview = periodic.map_or(0, |periodic| periodic.preview());
        let hp = displayed.shown_hp(preview);
        // Poses follow the statuses settled at the action boundary: a member killed
        // during an action keeps running until that action ends.
        let settled = &statuses.settled;
        pose.selector = if settled.contains(&StatusEffect::Death) {
            DEAD_POSE
        } else if flags.escape {
            ATTEMPT_POSE
        } else if captivity == 3 && settled.contains(&StatusEffect::Imprisoned) {
            // Mode 3 captivity keeps its pose until release, also once the battle is decided.
            CAPTIVE_POSE
        } else if !flags.is_empty() {
            0
        } else if held && mobile.contains(&entity) {
            ATTEMPT_POSE
        } else if hp * 4 < displayed.snapshot.vitals.hp_max
            || settled.intersects(&StatusSet::WEAK_POSE)
        {
            WEAK_POSE
        } else {
            0
        };
    }
    Ok(())
}
