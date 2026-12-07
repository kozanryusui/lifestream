//! Selects indexed effect scripts for action-bound offscreen inspection.
//!
//! The selected command supplies mechanics, actor choreography and results.
//! Inspection replaces indexed load and start keys before production startup.
//! The production cache loads assets and the effect runtime owns execution. A
//! fault tick cancels the running effects through the production fault path; a
//! stall tick adds a part that never ends to exercise the effect deadline.

use crate::{
    action::{result::VisualGroupKind, DiceFace},
    effect::{
        control::{EffectBinding, EffectControl},
        dispatch::EffectKey,
        runtime::{
            invocation::{EffectInvocation, EffectPlacement},
            result::EffectPrimaryDrained,
        },
    },
    presentation::{
        action::ActionPlayback,
        cue::{PendingReveal, ResultDelivery, RevealMode},
        fault::PresentationFault,
        selection::EffectFamily,
    },
    turn::clock::TimerHolds,
};

use anyhow::{bail, Context as ContextExt, Error, Result};
use bevy::{
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use clap::Args;
use std::str::FromStr;

/// Selects the script key used by indexed action requests during inspection.
#[derive(Args)]
pub(super) struct IndexedEffectOptions {
    /// Indexed family and decimal selector, such as `enemy:105`, supplied before load or start.
    #[arg(long, requires = "command")]
    effect_override: Option<DispatchOverride>,
    /// Fixed inspection tick that faults every running effect invocation to inspect cancellation.
    ///
    /// It also works without an override, so a chain of indexed effects such as a
    /// Limit and its follow-up can fault in the middle.
    #[arg(long, requires = "command")]
    effect_fault_tick: Option<u32>,
    /// Fixed inspection tick that adds a part that never ends beneath every running effect invocation.
    ///
    /// The part holds the action until the effect deadline force-completes the
    /// owner, which shows the softlock failsafe.
    #[arg(long, requires = "command")]
    effect_stall_tick: Option<u32>,
}

/// Retains a command-family script key from inspection arguments.
#[derive(Clone, Debug)]
struct DispatchOverride {
    /// Caller-selected family and byte-sized selector used throughout inspection.
    key: EffectKey,
}

impl FromStr for DispatchOverride {
    /// Reports invalid family names and selectors in inspection arguments.
    type Err = Error;

    /// Reads an indexed family name and decimal selector separated by a colon.
    fn from_str(value: &str) -> Result<Self> {
        let (family, selector) = value
            .split_once(':')
            .context("effect override requires family:selector")?;
        let family = match family {
            "magic" => EffectFamily::Magic,
            "enemy" => EffectFamily::Enemy,
            "item" => EffectFamily::Item,
            "summon" => EffectFamily::Summon,
            "enemy-skill" => EffectFamily::EnemySkill,
            "limit" => EffectFamily::Limit,
            _ => bail!("unknown indexed effect family {family}"),
        };
        Ok(Self {
            key: EffectKey {
                family,
                selector: selector
                    .parse()
                    .context("effect selector must be in 0..=255")?,
            },
        })
    }
}

/// Retains the last reported continuation holds, drained owners and battle lock states.
#[derive(Resource, Default)]
struct HoldTrace {
    /// Last reported pending effect count of each action scope.
    pending: HashMap<Entity, usize>,
    /// Effect owners already reported as drained.
    drained: HashSet<Entity>,
    /// Last reported battle lock state of each scene root.
    locked: HashMap<Entity, bool>,
}

/// Prints changes of the effect continuation holds, action scope removal, owner drainage and battle locks.
///
/// Runs on every fixed inspection tick after actor execution. A printed hold
/// or drainage is the value that the previous tick's effect pass latched and
/// that actor continuation read on the printed tick.
pub(super) fn trace(world: &mut World, tick: u32) {
    let pending: Vec<(Entity, usize)> = world
        .query::<(Entity, &EffectControl)>()
        .iter(world)
        .map(|(scope, control)| (scope, control.pending_effects))
        .collect();
    let drained: Vec<Entity> = world
        .query_filtered::<Entity, With<EffectPrimaryDrained>>()
        .iter(world)
        .collect();
    let locked: Vec<(Entity, bool)> = world
        .query::<(Entity, &TimerHolds)>()
        .iter(world)
        .map(|(root, holds)| (root, holds.locked))
        .collect();
    let mut trace = world.get_resource_or_insert_with(HoldTrace::default);
    let ended: Vec<Entity> = trace
        .pending
        .keys()
        .filter(|scope| !pending.iter().any(|(live, _)| live == *scope))
        .copied()
        .collect();
    for scope in ended {
        trace.pending.remove(&scope);
        println!("effect scope tick {tick}: scope={scope:?} ended");
    }
    for (scope, count) in pending {
        if trace.pending.insert(scope, count) != Some(count) {
            println!("effect hold tick {tick}: scope={scope:?} pending={count}");
        }
    }
    for owner in drained {
        if trace.drained.insert(owner) {
            println!("effect drained tick {tick}: owner={owner:?}");
        }
    }
    for (root, value) in locked {
        if trace
            .locked
            .insert(root, value)
            .is_some_and(|previous| previous != value)
        {
            println!("battle lock tick {tick}: root={root:?} locked={value}");
        }
    }
}

/// Adds a part that never ends beneath every running effect invocation on the selected fixed tick.
pub(super) fn stall(world: &mut World, options: &IndexedEffectOptions, tick: u32) {
    if options.effect_stall_tick != Some(tick) {
        return;
    }
    let owners: Vec<_> = world
        .query_filtered::<Entity, (With<EffectInvocation>, With<EffectPlacement>)>()
        .iter(world)
        .collect();
    for owner in owners {
        println!("effect stall tick {tick}: owner={owner:?}");
        world.spawn((Name::new("inspection stall part"), ChildOf(owner)));
    }
}

/// Faults every running effect invocation on the selected fixed tick.
///
/// The production fault path then cancels each owner's children before the
/// invocation advances on the same tick.
pub(super) fn interrupt(world: &mut World, options: &IndexedEffectOptions, tick: u32) {
    if options.effect_fault_tick != Some(tick) {
        return;
    }
    let owners: Vec<_> = world
        .query_filtered::<Entity, (With<EffectInvocation>, With<EffectPlacement>)>()
        .iter(world)
        .collect();
    for owner in owners {
        println!("effect fault tick {tick}: owner={owner:?}");
        world.entity_mut(owner).insert(PresentationFault {
            description: "inspection fault tick".to_string(),
        });
    }
}

/// Defines the Limit selector of Dice, whose definition reads the rolled faces.
const DICE: u8 = 0x2a;

/// Lists the Limit selectors whose results the Limit actor stream reveals through target events.
///
/// Tifa's strike modes (`0x15`) and Sled Fang (`0x23`) reveal nothing themselves.
const STREAM_REVEALS: [u8; 2] = [0x15, 0x23];

/// Replaces queued indexed keys before production startup on each fixed inspection tick.
///
/// A Dice override on a command without the Dice formula receives two rolled
/// faces, three and five, because the real Dice command always rolls at least two.
/// An override with a definition that leaves its reveals to the Limit actor
/// stream reveals every undelivered primary result when the effect starts,
/// because the selected command's stream sends no target events for it and
/// can complete before the effect returns.
pub(super) fn apply(world: &mut World, options: &IndexedEffectOptions) {
    let Some(selected) = &options.effect_override else {
        return;
    };
    let limit = matches!(selected.key.family, EffectFamily::Limit);
    if limit && STREAM_REVEALS.contains(&selected.key.selector) {
        let scopes: Vec<Entity> = world
            .query_filtered::<&ChildOf, With<EffectInvocation>>()
            .iter(world)
            .map(|parent| parent.parent())
            .collect();
        let mut actions = world.query::<(&ActionPlayback, &mut ResultDelivery)>();
        for scope in scopes {
            let Ok((playback, mut delivery)) = actions.get_mut(world, scope) else {
                continue;
            };
            let Ok(result) = &playback.resolved.outcome else {
                continue;
            };
            let hits: Vec<_> = result
                .groups
                .iter()
                .filter(|group| matches!(group.kind, VisualGroupKind::Primary))
                .flat_map(|group| group.hits.iter().map(|hit| hit.id.clone()))
                .collect();
            let owner = playback.source;
            for hit in hits {
                if !delivery.delivered.contains(&hit)
                    && !delivery.pending.iter().any(|pending| pending.result == hit)
                {
                    delivery.pending.push_back(PendingReveal {
                        owner,
                        result: hit,
                        mode: RevealMode::Result,
                    });
                }
            }
        }
    }
    if limit && selected.key.selector == DICE {
        let mut playbacks = world.query::<&mut ActionPlayback>();
        for mut playback in playbacks.iter_mut(world) {
            if let Ok(result) = &mut playback.resolved.outcome {
                if result.dice.is_empty() {
                    result.dice = vec![DiceFace::Three, DiceFace::Five];
                }
            }
        }
    }
    let mut controls = world.query::<&mut EffectControl>();
    for mut control in controls.iter_mut(world) {
        // Requests copy the binding's key when the actor stream pushes them, so
        // the binding changes before the first request instead of with it.
        let EffectBinding::Indexed { loaded, .. } = control.binding else {
            continue;
        };
        control.binding = EffectBinding::Indexed {
            family: selected.key.family,
            selector: selected.key.selector,
            loaded,
        };
        for request in &mut control.requests {
            request.key = selected.key.clone();
        }
    }
}
