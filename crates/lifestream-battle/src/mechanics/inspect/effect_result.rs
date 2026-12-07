//! Exercises effect-authored result cues against an active action scope.
//!
//! Inspection starts a preview timeline at a selected fixed tick with immutable occurrence
//! bindings from command resolution. Production execution owns timing, delivery,
//! duplicate suppression and failure recovery. Cancellation removes the preview
//! owner before its next eligible execution.

use crate::{
    effect::{
        recipe::{EffectOperation, ResultSlot},
        runtime::{
            binding::{EffectInputs, ResultBindings},
            invocation::{self, Effect, EffectBindings, EffectPlacement},
        },
        schema::{EffectDefinition, EffectEntry},
        sprite::Billboard,
    },
    inspect::timeline::PreviewTimeline,
    presentation::action::{ActionPlayback, ActivePlayback},
};

use anyhow::{anyhow, Context as ContextExt, Result};
use bevy::prelude::*;
use clap::Args;
use std::{collections::BTreeMap, sync::Arc};

/// Selects effect result slots and their fixed execution window.
#[derive(Args)]
pub(super) struct EffectResultOptions {
    /// Bound occurrence slots emitted in caller order, including duplicates.
    #[arg(long, value_delimiter = ',', requires = "command")]
    effect_result_slots: Vec<usize>,
    /// Fixed inspection tick starting the program after action preparation.
    #[arg(long, default_value_t = 150)]
    effect_result_tick: u32,
    /// Relative wait before reveal operations, in 30 Hz ticks.
    #[arg(long, default_value_t = 0)]
    effect_result_delay: u32,
    /// Number of bounded repetitions of the requested reveals.
    #[arg(long, default_value_t = 1)]
    effect_result_repeat: u16,
    /// Replaces the first bound hit index with an absent index for failure inspection.
    #[arg(long, requires = "effect_result_slots")]
    effect_result_break_binding: bool,
    /// Fixed inspection tick cancelling the preview before effect execution.
    #[arg(long, requires = "effect_result_slots")]
    effect_result_cancel_tick: Option<u32>,
}

/// Starts or cancels the selected preview before the fixed effect pass.
pub(super) fn advance(world: &mut World, options: &EffectResultOptions, tick: u32) -> Result<()> {
    if !options.effect_result_slots.is_empty() && tick == options.effect_result_tick {
        let mut active = world.query::<(Entity, &ActivePlayback)>();
        let (root, active) = active
            .single(world)
            .context("effect result preview requires active action playback")?;
        let scope = active.scope;
        let playback = world
            .get::<ActionPlayback>(scope)
            .context("effect result preview action scope is absent")?;
        let source = playback.source;
        let outcome = playback
            .resolved
            .outcome
            .as_ref()
            .map_err(|failure| anyhow!("{failure}"))?;
        let mut results: Vec<_> = outcome
            .groups
            .iter()
            .flat_map(|group| &group.hits)
            .map(|hit| hit.id.clone())
            .collect();
        if options.effect_result_break_binding {
            let result = results
                .first_mut()
                .context("effect result preview has no occurrences")?;
            result.hit = usize::MAX;
        }
        let definition = EffectDefinition::new(
            "result-preview".to_owned(),
            vec![EffectEntry {
                name: "start",
                behavior: Arc::new(PreviewTimeline {
                    before: (0..options.effect_result_repeat)
                        .flat_map(|_| &options.effect_result_slots)
                        .map(|slot| {
                            (
                                options.effect_result_delay,
                                EffectOperation::RevealResult(ResultSlot(*slot)),
                            )
                        })
                        .collect(),
                    body: None,
                    start: 0,
                    count: 0,
                    interval: 0,
                    after: Vec::new(),
                }),
            }],
        )?;
        let effect = Effect::new(
            Arc::new(definition),
            Arc::new(EffectBindings {
                joints: BTreeMap::new(),
                textures: BTreeMap::new(),
                models: BTreeMap::new(),
                meshes: BTreeMap::new(),
                frames: BTreeMap::new(),
            }),
        )?;
        let owner = invocation::spawn(
            &mut world.commands(),
            root,
            scope,
            &effect,
            "start",
            EffectInputs::Action {
                placement: EffectPlacement {
                    captured: Billboard {
                        anchor: Vec3::ZERO,
                        offset: Vec3::ZERO,
                        radial: 0.0,
                        roll: 0.0,
                        scale: Vec2::ONE,
                    },
                    actors: Vec::new(),
                    seed: 0,
                },
                results: ResultBindings {
                    origin: source.actor,
                    source,
                    results,
                    recipients: Vec::new(),
                    living: Vec::new(),
                },
            },
        )?;
        world.commands().entity(owner).insert(EffectResultPreview);
        world.flush();
    }
    if options.effect_result_cancel_tick == Some(tick) {
        let mut owners = world.query_filtered::<Entity, With<EffectResultPreview>>();
        let owners: Vec<_> = owners.iter(world).collect();
        for owner in owners {
            if let Ok(owner) = world.get_entity_mut(owner) {
                owner.despawn();
            }
        }
    }
    Ok(())
}

/// Identifies the inspector's action-bound effect until retirement or cancellation.
///
/// Inspection inserts this at startup; cancellation reads it while the production
/// interpreter and action recovery own the effect's lifetime.
#[derive(Component)]
struct EffectResultPreview;
