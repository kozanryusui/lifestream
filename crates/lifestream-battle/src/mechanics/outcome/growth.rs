//! Applies result-time character and materia growth from retained battle rewards.
//!
//! Party actor eligibility selects full awards in lane order. Available reserve
//! characters receive half EXP afterward. The scene retains applied changes for
//! result presentation; gameplay random state advances only after memory commits.

use crate::{
    combatant::{party::PartyMember, reward::RewardFactors, state::AiActor, status::StatusState},
    random::BattleRandom,
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::{GrowthCatalog, ItemCatalog};
use lifestream_state::rules::growth::{self, GrowthAward, GrowthAwardKind, GrowthChange};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::StatusEffect;

/// Retains applied EXP and AP changes until result presentation completes.
///
/// Ending produces this component after the checked memory transaction succeeds.
/// Its presence prevents subsequent result ticks from applying growth again.
#[derive(Component)]
pub(crate) struct GrowthResults {
    /// Scene-owned before/after records, EXP intervals and materia notices in award order.
    pub changes: Vec<GrowthChange>,
}

/// Applies eligible growth after reward assembly and before result readiness.
pub(super) fn apply(world: &mut World, root: Entity, experience: u64, ap: u32) -> Result<()> {
    let mut actors = world.query::<(&PartyMember, &AiActor, &StatusState, &RewardFactors)>();
    let mut party: Vec<_> = actors
        .iter(world)
        .map(|(member, actor, status, factors)| {
            (
                usize::from(&actor.slot),
                member.initial.identity,
                status.current.contains(&StatusEffect::Death)
                    || status.current.contains(&StatusEffect::Petrify),
                if factors.experience == 0 {
                    16
                } else {
                    factors.experience
                },
            )
        })
        .collect();
    party.sort_by_key(|(slot, _, _, _)| *slot);
    let memory = world
        .get_resource::<GameMemory>()
        .context("battle EXP requires persistent memory")?;
    let mut awards = Vec::new();
    for (_, character, terminal, factor) in &party {
        if !terminal {
            awards.push(GrowthAward {
                character: *character,
                kind: GrowthAwardKind::Party {
                    experience: experience
                        .checked_mul(u64::from(*factor))
                        .context("scaled battle EXP exceeds its numeric domain")?
                        / 16,
                    ap,
                },
            });
        }
    }
    for character in memory.memory.available_characters() {
        if !party.iter().any(|(_, member, _, _)| member == &character) {
            awards.push(GrowthAward {
                character,
                kind: GrowthAwardKind::Reserve {
                    experience: experience / 2,
                },
            });
        }
    }
    let mut random = world
        .get::<BattleRandom>(root)
        .context("battle EXP has no gameplay random stream")?
        .rng
        .clone();
    let changes = world.resource_scope(|world, mut memory: Mut<GameMemory>| -> Result<_> {
        let catalog = world
            .get_resource::<ItemCatalog>()
            .context("battle EXP requires an item catalog")?;
        let catalog_growth = world
            .get_resource::<GrowthCatalog>()
            .context("battle EXP requires a growth catalog")?;
        growth::apply(
            &mut memory.memory,
            catalog,
            catalog_growth,
            awards,
            &mut random,
        )
    })?;
    world
        .get_mut::<BattleRandom>(root)
        .context("battle EXP random owner disappeared")?
        .rng = random;
    world.entity_mut(root).insert(GrowthResults { changes });
    Ok(())
}
