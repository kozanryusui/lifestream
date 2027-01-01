//! Assembles battle rewards from terminal enemy combat state.
//!
//! Enemy actors own mutable EXP and gil plus definition-owned AP and drop chances.
//! Ending consumes these values after end scripts and retains a proposal on the
//! scene. Party growth and result-menu transactions consume that proposal later.

use crate::checks::{ExtraDrops, GrowthParameters};
use crate::inventory::BattleInventory;
use crate::{
    action::target::TargetRelations,
    ai::spawn::AiFormation,
    combatant::{enemy::EnemyMember, reward::RewardFactors, state::AiActor, status::StatusState},
    random::BattleRandom,
};
use lifestream_state::catalog::ExtItemId;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{ItemId, StatusEffect};
/// Supplies typed inventory rewards to battle assembly and result selection.
pub(crate) use lifestream_state::rules::reward::RewardItem;
use log::debug;
use rand::RngExt;
use std::num::NonZeroU8;

/// Retains an eligible enemy drop slot in definition order.
#[derive(Clone, Debug)]
pub(crate) struct DropChance {
    /// Definition-owned inventory reward selected when the roll succeeds.
    pub item: RewardItem,
    /// Successful outcomes among 64 possible rolls; callers preserve the range 1..=64.
    pub chance: NonZeroU8,
}

/// Retains an enemy steal slot in definition order.
#[derive(Clone, Debug)]
pub(crate) struct StealChance {
    /// Definition-owned inventory reward granted when the roll succeeds.
    pub item: RewardItem,
    /// Base rate in sixty-fourths before level and accessory scaling.
    /// A missing rate guarantees the theft.
    pub rate: Option<u8>,
}

/// Supplies an enemy's live reward values until ending assembles its proposal.
#[derive(Component, Clone, Debug)]
pub(crate) struct EnemyRewards {
    /// EXP points initialized from the definition and mutable through actor scripts.
    pub experience: u32,
    /// Gil units initialized from the definition and mutable through actor scripts.
    pub gil: u32,
    /// AP points supplied by the enemy definition throughout the battle.
    pub ap: u16,
    /// Definition-owned drop slots in source order.
    pub drops: Vec<DropChance>,
    /// Steal slots in roll order after encounter replacements.
    pub steals: Vec<StealChance>,
    /// Definition-owned Morph reward, taken when a Morph kill grants it.
    pub morph: Option<RewardItem>,
    /// Check credited when Morph deals the finishing blow.
    pub morph_check: Option<ExtItemId>,
    /// Steal or Morph bookkeeping suppresses drops while retaining monetary and growth rewards.
    ///
    /// A successful steal or Morph reward sets it, which also blocks further steals from this enemy.
    pub drops_suppressed: bool,
    /// Party item taken by this enemy's theft; its death returns the item and removal keeps it.
    pub stolen_item: Option<ItemId>,
    /// Party gil taken by this enemy's theft, below 65535; its death returns the gil and removal keeps it.
    pub stolen_gil: u32,
    /// Set at the enemy's first death; later deaths after revival credit no kill.
    pub kill_credited: bool,
}

/// Retains merged copies of a selected enemy drop.
#[derive(Debug)]
pub(crate) struct RewardDrop {
    /// Inventory reward identity latched during assembly.
    pub item: RewardItem,
    /// Positive copy count merged from successful enemy rolls.
    pub quantity: NonZeroU8,
}

/// Supplies reward totals and drops before persistent transactions apply them.
#[derive(Debug, Default)]
pub(crate) struct RewardProposal {
    /// Total EXP points from eligible enemies, widened to preserve modded values.
    pub experience: u64,
    /// Total AP points from eligible enemies, before equipment growth factors.
    pub ap: u32,
    /// Total gil units after party scaling and before result-menu credit.
    pub gil: u64,
    /// Merged drops in first-success order; up to six distinct enemy rewards are retained.
    pub drops: Vec<RewardDrop>,
}

/// Retains reward assembly progress on the battle root through scene teardown.
///
/// The ending controller produces this value after end scripts drain. Prepared
/// proposals prevent later fixed updates from repeating drop rolls. Subsequent
/// growth and result-menu owners apply the retained amounts through party transactions.
#[derive(Component, Debug, Default)]
pub(crate) enum RewardProgress {
    /// Waits for ending to normalize the source-facing result.
    #[default]
    Pending,
    /// Supplies the proposal after reward permission and enemy eligibility are sampled.
    Prepared(
        /// Scene-owned totals and drops authoritative until their transactions consume them.
        RewardProposal,
    ),
}

/// Selects which rewards [`assemble`] collects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RewardScope {
    /// EXP, AP, gil, rolled drops and, for a victory, the extra drops.
    All,
    /// Only the extra drops of a victory, for battles whose rules grant no rewards.
    ExtraDrops,
}

/// Assembles eligible enemy rewards after end-script outputs and display drain.
///
/// Death and Petrify qualify; excluded actors contribute nothing. Drop slots
/// consume gameplay random bytes in ascending enemy lane order and stop at the
/// first successful slot. Suppressed drops consume no random values. The
/// [`ExtraDrops`] for the formation, enemy skills and defeated enemies follow the
/// rolled drops, once each, also for suppressed enemies, and only when
/// `victory` is set. With [`RewardScope::ExtraDrops`] the proposal holds only
/// the extra drops. The totals scale by the [`GrowthParameters`]. The caller invokes this once and retains its proposal
/// before advancing result presentation.
pub(super) fn assemble(
    world: &mut World,
    root: Entity,
    scope: RewardScope,
    victory: bool,
) -> Result<RewardProposal> {
    let mut actors = world.query::<(
        &AiActor,
        &EnemyRewards,
        &StatusState,
        &TargetRelations,
        &EnemyMember,
    )>();
    let mut rewards: Vec<_> = actors
        .iter(world)
        .filter_map(|(actor, reward, statuses, relations, member)| {
            (!relations.excluded
                && (statuses.current.contains(&StatusEffect::Death)
                    || statuses.current.contains(&StatusEffect::Petrify)))
            .then_some((usize::from(&actor.slot), member.enemy, reward.clone()))
        })
        .collect();
    rewards.sort_by_key(|(slot, _, _)| *slot);
    let extra = world
        .get_resource::<ExtraDrops>()
        .filter(|_| victory)
        .cloned();
    let formation = world
        .get::<AiFormation>(root)
        .map(|formation| formation.id.value);
    // Guaranteed drops follow the rolled ones and show once each.
    let mut guaranteed: Vec<RewardItem> = formation
        .and_then(|formation| extra.as_ref()?.formations.get(&formation).cloned())
        .unwrap_or_default();
    if let Some(extra) = &extra {
        let inventory = world
            .get::<BattleInventory>(root)
            .context("missing battle inventory")?;
        guaranteed.extend(
            inventory
                .skill_checks
                .iter()
                .filter_map(|attack| extra.skills.get(attack).cloned()),
        );
    }
    let mut factors = world.query::<&RewardFactors>();
    let gil_factor = factors.iter(world).fold(0x10_u64, |total, factors| {
        (total + u64::from(factors.gil_bonus)).min(0x20)
    });
    let mut random = world
        .get_mut::<BattleRandom>(root)
        .context("reward assembly has no gameplay random stream")?;
    let mut proposal = RewardProposal::default();
    for (_, enemy, reward) in rewards {
        if let Some(extra) = extra.as_ref().and_then(|extra| extra.enemies.get(&enemy)) {
            guaranteed.extend(extra.iter().cloned());
        }
        if scope == RewardScope::ExtraDrops {
            continue;
        }
        proposal.experience = proposal
            .experience
            .checked_add(u64::from(reward.experience))
            .context("battle EXP total exceeds its numeric domain")?;
        proposal.gil = proposal
            .gil
            .checked_add(u64::from(reward.gil))
            .context("battle gil total exceeds its numeric domain")?;
        proposal.ap = proposal
            .ap
            .checked_add(u32::from(reward.ap))
            .context("battle AP total exceeds its numeric domain")?;
        if reward.drops_suppressed {
            continue;
        }
        for drop in reward.drops {
            // The raw rule is (random & 0x3f) <= rate; chance is rate + 1.
            if random.rng.random::<u8>() & 0x3f >= drop.chance.get() {
                continue;
            }
            if let Some(existing) = proposal
                .drops
                .iter_mut()
                .find(|entry| entry.item == drop.item)
            {
                existing.quantity = existing
                    .quantity
                    .get()
                    .checked_add(1)
                    .and_then(NonZeroU8::new)
                    .context("battle drop quantity exceeds its numeric domain")?;
            } else {
                proposal.drops.push(RewardDrop {
                    item: drop.item,
                    quantity: NonZeroU8::MIN,
                });
            }
            break;
        }
    }
    for item in guaranteed {
        if !proposal.drops.iter().any(|drop| drop.item == item) {
            proposal.drops.push(RewardDrop {
                item,
                quantity: NonZeroU8::MIN,
            });
        }
    }
    proposal.gil = proposal
        .gil
        .checked_mul(gil_factor)
        .context("scaled battle gil exceeds its numeric domain")?
        / 16;
    let growth = world
        .get_resource::<GrowthParameters>()
        .copied()
        .unwrap_or_default();
    let scale = |value: u64, percent: u32| {
        value
            .checked_mul(u64::from(percent))
            .map(|scaled| scaled / 100)
            .context("scaled battle reward exceeds its numeric domain")
    };
    proposal.experience = scale(proposal.experience, growth.experience_percent)?;
    proposal.gil = scale(proposal.gil, growth.gil_percent)?;
    proposal.ap = u32::try_from(scale(u64::from(proposal.ap), growth.ap_percent)?)
        .context("scaled battle AP exceeds its numeric domain")?;
    debug!(
        target: "battle_timeline",
        "rewards: {} EXP, {} AP, {} gil, {} drops",
        proposal.experience,
        proposal.ap,
        proposal.gil,
        proposal.drops.len()
    );
    Ok(proposal)
}
