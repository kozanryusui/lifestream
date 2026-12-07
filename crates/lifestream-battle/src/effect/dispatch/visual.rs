//! Starts the mode entries of Tifa's strike effect as visual invocations.
//!
//! Actor opcode `9d` spawns a [`VisualModeRequest`] under its action scope. Fixed
//! startup loads the strike script through the scene catalog, then starts entry
//! `mode1` through `mode7` bound to the acting actor and the scope's first target.
//! The invocations hold no action continuation, but the scope's actor effect wait
//! holds until they drain. [`retire`] removes them after they drain or fail.

use super::{EffectDefinitions, EffectKey, IndexedCatalog};
use crate::{
    effect::{
        runtime::{
            binding::EffectInputs,
            completion::EffectDrained,
            invocation::{self, EffectFault, EffectPlacement},
        },
        sprite::Billboard,
    },
    presentation::{
        action::{PlaybackBindings, PlaybackFault},
        selection::EffectFamily,
    },
    turn::clock::TimerHolds,
};
use lifestream_app::vfs::VFS;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use log::error;

/// Names Tifa's strike entries in opcode operand order.
const ENTRIES: [&str; 7] = [
    "beat_rush",
    "somersault",
    "waterkick",
    "meteodrive",
    "dolphin_blow",
    "meteor_strike",
    "final_heaven",
];

/// Requests a strike visual mode under an action scope until startup consumes it.
#[derive(Component)]
pub(crate) struct VisualModeRequest {
    /// Opcode operand from 0 through 6, selecting the strike entries from `beat_rush` through `final_heaven`.
    pub mode: u8,
    /// Acting actor bound to invocation slot 0.
    pub actor: Entity,
}

/// Marks a strike visual invocation until it drains or fails.
///
/// Actor effect waits of the owning scope hold while it has not drained.
#[derive(Component)]
pub(crate) struct VisualModePlayback;

/// Starts requested strike visuals before effect execution in [`FixedUpdate`].
///
/// Pause and loading retain requests. Unknown modes, missing scopes, a missing
/// [`EffectDefinitions`] resource or script and load failures drop the request
/// with an error; the visual is cosmetic.
pub(crate) fn advance(
    mut commands: Commands,
    requests: Query<(Entity, &VisualModeRequest, &ChildOf)>,
    scopes: Query<(&PlaybackBindings, &ChildOf)>,
    mut roots: Query<(
        Option<&mut IndexedCatalog>,
        Option<&TimerHolds>,
        Option<&PlaybackFault>,
    )>,
    vfs: Res<VFS>,
    definitions: Option<Res<EffectDefinitions>>,
) {
    for (entity, request, parent) in &requests {
        let scope = parent.parent();
        let started = (|| -> Result<bool> {
            let (bindings, root) = scopes.get(scope).context("strike visual scope is absent")?;
            let root = root.parent();
            let (catalog, holds, fault) = roots
                .get_mut(root)
                .context("strike visual scene is absent")?;
            if fault.is_some() {
                return Ok(true);
            }
            if holds.is_some_and(|holds| holds.paused) {
                return Ok(false);
            }
            let name = ENTRIES
                .get(usize::from(request.mode))
                .context("strike visual mode is outside 0 through 6")?;
            let script = definitions
                .as_ref()
                .and_then(|definitions| {
                    (definitions.find)(&EffectKey {
                        family: EffectFamily::Limit,
                        selector: 0x15,
                    })
                })
                .context("strike visual script is absent")?;
            let mut catalog = catalog.context("indexed effect asset cache is absent")?;
            let Some(effect) = catalog.request(script, &vfs)? else {
                return Ok(false);
            };
            let target = bindings.targets.first().copied().unwrap_or(request.actor);
            let owner = invocation::spawn(
                &mut commands,
                root,
                scope,
                effect,
                name,
                EffectInputs::Visual {
                    placement: EffectPlacement {
                        captured: Billboard {
                            anchor: Vec3::ZERO,
                            offset: Vec3::ZERO,
                            radial: 0.0,
                            roll: 0.0,
                            scale: Vec2::ONE,
                        },
                        actors: vec![request.actor, target],
                        seed: entity.to_bits(),
                    },
                },
            )?;
            commands.entity(owner).insert(VisualModePlayback);
            Ok(true)
        })();
        match started {
            Ok(false) => {}
            Ok(true) => commands.entity(entity).despawn(),
            Err(failure) => {
                error!("Strike visual stopped: {failure:#}");
                commands.entity(entity).despawn();
            }
        }
    }
}

/// Retires strike visual owners after fixed effect completion publishes terminal state.
pub(crate) fn retire(
    mut commands: Commands,
    owners: Query<
        Entity,
        (
            With<VisualModePlayback>,
            Or<(With<EffectDrained>, With<EffectFault>)>,
        ),
    >,
) {
    for entity in &owners {
        commands.entity(entity).despawn();
    }
}
