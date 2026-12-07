//! Consumes indexed loading and startup requests on the battle fixed clock.
//!
//! Actor execution acquires request holds before fetching resumes. This consumer
//! resolves catalog entries and binds action occurrences after model points
//! publish. A cast that binds more than one result row plays its key's grouped
//! tree when one exists. Successful startup transfers ownership to the effect executor.
//! Failures log and fault the action, releasing queued holds before recovery.

use super::{binding, EffectDefinitions, EffectKey, IndexedCatalog, PLACEHOLDER};
use crate::{
    action::target::{FormationMasks, TargetingPolicy},
    actor::{program::ActorProgram, ModelPoints},
    combatant::{state::AiActor, BattleRoster},
    effect::{
        control::{EffectBinding, EffectControl, IndexedRequestKind},
        runtime::{binding::EffectInputs, invocation},
    },
    presentation::action::{ActionPlayback, PlaybackFault},
    turn::clock::TimerHolds,
};
use lifestream_app::vfs::VFS;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use log::{error, warn};
use std::iter;

/// Resolves queued dispatch requests after point publication and before effect execution.
///
/// Pause retains requests and holds. Asset loading latches readiness for
/// the current binding. Startup also binds the living targets of the formation
/// masks (targeting flag `8` without Death or captivity, sampled at the last
/// action end) and plays a key's grouped tree ([`EffectDefinitions::find_grouped`]) instead of its
/// ordinary tree when the cast binds more than one result row. Ordinary and
/// alternate startup requests both play the script's `start` entry.
/// Unsupported keys, entries or result bindings log and request action
/// recovery; consumed requests release their holds on every path. Without
/// [`EffectDefinitions`] every key plays [`PLACEHOLDER`] and an error logs once.
pub(crate) fn advance(
    mut commands: Commands,
    mut scopes: Query<(Entity, &ActionPlayback, &mut EffectControl, &ChildOf)>,
    mut roots: Query<(
        Option<&mut IndexedCatalog>,
        &BattleRoster,
        Option<&TimerHolds>,
        Option<&PlaybackFault>,
        Option<&TargetingPolicy>,
    )>,
    actors: Query<&ModelPoints>,
    lanes: Query<&AiActor>,
    programs: Query<&ActorProgram>,
    vfs: Res<VFS>,
    definitions: Option<Res<EffectDefinitions>>,
    mut reported: Local<bool>,
) {
    if definitions.is_none() && !*reported {
        error!("no effect definitions are installed; every effect plays the placeholder");
        *reported = true;
    }
    for (scope, playback, mut control, parent) in &mut scopes {
        if control.requests.is_empty() {
            continue;
        }
        let root = parent.parent();
        let result = (|| -> Result<bool> {
            let (catalog, roster, holds, fault, policy) = roots
                .get_mut(root)
                .context("indexed effect scene is absent")?;
            if fault.is_some() {
                return Ok(true);
            }
            if holds.is_some_and(|holds| holds.paused) {
                return Ok(false);
            }
            let mut catalog = catalog.context("indexed effect asset cache is absent")?;
            let program = programs
                .get(playback.source.actor)
                .context("indexed effect source is absent")?;
            ensure!(
                program.id == playback.source,
                "indexed effect source invocation was replaced"
            );
            // Roster order is ascending identity order.
            let masks = policy.and_then(|policy| policy.masks.as_ref());
            let living: Vec<Entity> = roster
                .actors
                .values()
                .filter(|entity| {
                    let lane = lanes.get(**entity).map(|ai| usize::from(&ai.slot));
                    masks.zip(lane.ok()).is_some_and(|(masks, lane)| {
                        FormationMasks::has(masks.active & !masks.unavailable, lane)
                    })
                })
                .cloned()
                .collect();
            let mut births = Vec::new();
            let mut loading = false;
            for (index, request) in control.requests.iter().enumerate() {
                // A missing visual reveals its results at once so the action still completes.
                let ordinary = match definitions
                    .as_ref()
                    .and_then(|definitions| (definitions.find)(&request.key))
                {
                    Some(script) => script,
                    None => {
                        warn!(
                            "effect {:?}/{:#04x} has no executable definition; results show without it",
                            request.key.family, request.key.selector
                        );
                        &PLACEHOLDER
                    }
                };
                let grouped = definitions
                    .as_ref()
                    .and_then(|definitions| (definitions.find_grouped)(&request.key));
                let name = match request.kind {
                    IndexedRequestKind::Load => {
                        // The cast's grouping is known only at startup, so loading prepares both trees.
                        for script in iter::once(ordinary).chain(grouped) {
                            loading |= catalog.request(script, &vfs)?.is_none();
                        }
                        continue;
                    }
                    // Alternate startup of the Item, Throw and Coin commands calls the
                    // same start as ordinary startup.
                    IndexedRequestKind::Start | IndexedRequestKind::StartAlternate => "start",
                };
                let bound = binding::bind(
                    playback,
                    roster,
                    &actors,
                    playback.resolved.id.sequence ^ scope.to_bits() ^ index as u64,
                    request.group,
                    living.clone(),
                )?;
                // A cast that binds more than one result row plays the grouped tree.
                let script = match grouped {
                    Some(grouped) if bound.results.recipients.len() > 1 => grouped,
                    _ => ordinary,
                };
                match catalog.request(script, &vfs)? {
                    Some(effect) => births.push((name, effect.clone(), bound)),
                    None => loading = true,
                }
            }
            if loading {
                return Ok(false);
            }
            let control = &mut *control;
            if let EffectBinding::Indexed {
                family,
                selector,
                loaded,
            } = &mut control.binding
            {
                let key = EffectKey {
                    family: *family,
                    selector: *selector,
                };
                if control.requests.iter().any(|request| request.key == key) {
                    *loaded = true;
                }
            }
            for (name, effect, bound) in births {
                invocation::spawn(
                    &mut commands,
                    root,
                    scope,
                    &effect,
                    name,
                    EffectInputs::Action {
                        placement: bound.placement,
                        results: bound.results,
                    },
                )?;
            }
            Ok(true)
        })();
        match result {
            Ok(false) => continue,
            Ok(true) => {}
            Err(failure) => {
                let description = format!("indexed effect aborted: {failure:#}");
                error!("{description}");
                commands.entity(root).insert(PlaybackFault {
                    action: playback.resolved.id,
                    description,
                });
            }
        }
        control.requests.clear();
    }
}
