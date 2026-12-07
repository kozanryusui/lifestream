//! Binds common impact requests to the sprite effect executor.
//!
//! Catalog selectors choose named definitions. The caller supplies captured
//! placement and the owning scope: an action scope for result presentation or
//! an effect invocation for effect-started impacts. Execution belongs to the
//! effect runtime; this adapter releases aborted or drained cosmetic owners.

use crate::{
    effect::{
        common::impacts::ImpactCatalog,
        runtime::{
            binding::EffectInputs,
            completion::EffectDrained,
            invocation::{self, EffectFault, EffectPlacement},
        },
        sprite::Billboard,
    },
    presentation::action::ActionPlayback,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;

/// Retains a common visual selector on its scoped effect owner through visual drain.
///
/// [`start`] produces this marker. Inspection reads its selector; [`retire`]
/// releases the owner after drainage or execution failure.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Component)]
pub(crate) struct ImpactInvocation {
    /// Action-selected common visual identity in `0x00..=0x47`, authoritative until retirement.
    pub visual: u8,
}

/// Starts the selected common definition under its scope with captured placement.
///
/// `scope` is an action scope or an effect invocation; removing it cancels the impact.
pub(crate) fn start(
    commands: &mut Commands,
    root: Entity,
    scope: Entity,
    visual: u8,
    catalog: &ImpactCatalog,
    placement: Billboard,
) -> Result<Entity> {
    let definition = catalog
        .entries
        .get(usize::from(visual))
        .context("common impact selector exceeds the definition catalog")?;
    let owner = invocation::spawn(
        commands,
        root,
        scope,
        definition,
        "start",
        EffectInputs::Visual {
            placement: EffectPlacement {
                captured: placement,
                actors: Vec::new(),
                seed: 0,
            },
        },
    )?;
    commands.entity(owner).insert(ImpactInvocation { visual });
    Ok(owner)
}

/// Releases cosmetic impact owners after execution and drainage in [`FixedUpdate`].
///
/// Run before completed action scopes are collected. Execution faults cancel
/// their cosmetic owner; successful drain removes the owner so its action scope
/// or effect invocation can retire after any other workers finish.
pub(crate) fn retire(
    mut commands: Commands,
    impacts: Query<
        (
            Entity,
            &ChildOf,
            Option<&EffectFault>,
            Option<&EffectDrained>,
        ),
        With<ImpactInvocation>,
    >,
    scopes: Query<(), Or<(With<ActionPlayback>, With<EffectPlacement>)>>,
) {
    for (entity, parent, fault, drained) in &impacts {
        if scopes.get(parent.parent()).is_err() {
            commands.entity(entity).despawn();
            continue;
        }
        if fault.is_some() || drained.is_some() {
            commands.entity(entity).despawn();
        }
    }
}
