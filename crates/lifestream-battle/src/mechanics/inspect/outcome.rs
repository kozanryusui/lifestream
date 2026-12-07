//! Enables battle ending inspection and reports its retained result boundary.
//!
//! Explicit inspection flags leave animation-only captures running through
//! terminal combat conditions. Ending captures use the production controller
//! and can seed script-visible end/setup flags before fixed execution.

use crate::{
    ai::globals::AiGlobals,
    combatant::{party::PartyMember, reward::RewardFactors, state::AiActor},
    inventory::BattleInventory,
    outcome::{
        self,
        growth::GrowthResults,
        reward::{DropChance, EnemyRewards, RewardItem, RewardProgress},
        state::BattleOutcome,
    },
    result::{
        experience::ExperienceCounter,
        hud::ResultNumber,
        notices::{ActorGrowthNotices, MasterNotices},
        selection::DropSelection,
        GilCounter, ResultProgress,
    },
};
use lifestream_app::game::GameMemory;
use lifestream_ui::text::mutable::UiGlyphStrip;

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use clap::Args;
use lifestream_formats::{CharacterId, ItemId, ItemInventorySlot, MateriaId};
use lifestream_state::{FF7Memory, MateriaInstance};
use lifestream_vm_battle::memory::MemoryAccess;
use std::num::NonZeroU8;

/// Selects ending execution and initial flags for an offscreen capture.
#[derive(Args)]
pub(super) struct OutcomeOptions {
    /// Enables combat end detection, end scripts and result normalization.
    #[arg(long, requires = "party")]
    pub(super) outcome: bool,
    /// Saved escape/removal count seeded before mechanics and ending execution.
    #[arg(long, requires = "outcome")]
    outcome_escape_count: Option<u16>,
    /// Caller-selected initial end flags, replacing the script-visible word.
    #[arg(long, requires_all = ["outcome", "ai"])]
    outcome_flags: Option<u16>,
    /// Caller-selected initial setup flags, replacing the script-visible word.
    #[arg(long, requires_all = ["outcome", "ai"])]
    outcome_setup_flags: Option<u16>,
    /// Saved identities made available as reserve EXP recipients before inspection ticks.
    #[arg(long, requires = "outcome", value_parser = clap::value_parser!(u8).range(0..=8))]
    outcome_reserve: Vec<u8>,
    /// AP points replacing each enemy definition's reward before ending runs.
    #[arg(long, requires = "outcome")]
    outcome_enemy_ap: Option<u16>,
    /// Party AI lane, EXP factor and gil bonus in sixteenths for scaling inspection.
    #[arg(long, requires = "outcome", num_args = 3, value_parser = clap::value_parser!(u8).range(0..=32))]
    outcome_reward_factors: Vec<u8>,
    /// Item identity consumed through a reservation before ending inspection ticks.
    #[arg(long, requires = "outcome")]
    outcome_consume_item: Option<u16>,
    /// Adds a persistent Potion after battle entry to inspect stale-inventory rejection.
    #[arg(long, requires = "outcome")]
    outcome_stale_inventory: bool,
    /// Guaranteed drop identities assigned cyclically to enemies, using item ids or materia id plus0x180.
    #[arg(long, requires = "outcome")]
    outcome_drop_id: Vec<u16>,
    /// Initial item identity and total quantity for result-capacity inspection.
    #[arg(long, requires = "outcome", num_args = 2)]
    outcome_item_stock: Vec<u16>,
    /// Fills empty materia stock before battle entry for result-capacity inspection.
    #[arg(long, requires = "outcome")]
    outcome_full_materia_stock: bool,
}

/// Seeds persistent stock before battle inventory and party preparation.
pub(super) fn prepare(memory: &mut FF7Memory, options: &OutcomeOptions) -> Result<()> {
    if !options.outcome_item_stock.is_empty() {
        let [raw, quantity] = options.outcome_item_stock.as_slice() else {
            return Err(anyhow!(
                "outcome stock requires an item identity and quantity"
            ));
        };
        let id = ItemId::new(*raw).context("outcome stock identity is invalid")?;
        ensure!(
            (1..=99).contains(quantity),
            "outcome stock quantity must be in1..=99"
        );
        let owned = memory.item_count(id.raw());
        let quantity = u8::try_from(*quantity)?;
        if owned > quantity {
            memory.remove_item(id.raw(), owned - quantity);
        } else if owned < quantity {
            ensure!(
                memory.try_add_item_stack(&id, quantity - owned),
                "outcome stock has no item capacity"
            );
        }
    }
    if options.outcome_full_materia_stock {
        let id = MateriaId::new(0).context("stock fixture materia identity is unavailable")?;
        while memory.add_materia(MateriaInstance::Unmastered {
            id: id.clone(),
            ap: 0,
        }) {}
    }
    Ok(())
}

/// Installs ending state and initial flags after actor and AI construction.
pub(super) fn install(world: &mut World, options: &OutcomeOptions) -> Result<()> {
    if !options.outcome {
        return Ok(());
    }
    if let Some(count) = options.outcome_escape_count {
        let mut memory = world
            .get_resource_mut::<GameMemory>()
            .context("outcome count inspection requires persistent memory")?;
        memory.memory.set_battle_escape_count(count);
    }
    world
        .run_system_once(outcome::spawn)
        .map_err(|error| anyhow!("outcome registration: {error:?}"))?;
    if !options.outcome_drop_id.is_empty() {
        let drops: Vec<_> = options
            .outcome_drop_id
            .iter()
            .map(|raw| -> Result<_> {
                let item = if *raw < 0x180 {
                    RewardItem::Item(
                        ItemId::new(*raw).context("inspection drop item identity is invalid")?,
                    )
                } else {
                    let id = u8::try_from(*raw - 0x180)?;
                    RewardItem::Materia(
                        MateriaId::new(id)
                            .context("inspection drop materia identity is invalid")?,
                    )
                };
                Ok(DropChance {
                    item,
                    chance: NonZeroU8::new(64).context("inspection drop chance is unavailable")?,
                })
            })
            .collect::<Result<_>>()?;
        let mut enemies = world.query::<&mut EnemyRewards>();
        for (mut rewards, drop) in enemies.iter_mut(world).zip(drops.iter().cycle()) {
            rewards.drops = vec![drop.clone()];
        }
    }
    if options.outcome_stale_inventory {
        let item = ItemId::new(0).context("Potion identity is unavailable")?;
        let mut memory = world
            .get_resource_mut::<GameMemory>()
            .context("stale-inventory inspection requires persistent memory")?;
        ensure!(
            memory.memory.try_add_item_stack(&item, 1),
            "stale-inventory fixture has no Potion capacity"
        );
    }
    if let Some(raw) = options.outcome_consume_item {
        let item = ItemId::new(raw).context("outcome consumption has an invalid item identity")?;
        let mut inventories = world.query::<&mut BattleInventory>();
        let mut inventory = inventories
            .single_mut(world)
            .context("outcome consumption requires battle stock")?;
        let reservation = inventory
            .reserve(&item)
            .map_err(|error| anyhow!("outcome item reservation failed: {error:?}"))?;
        inventory.consume(reservation);
    }
    if !options.outcome_reward_factors.is_empty() {
        let [lane, experience, gil_bonus] = options.outcome_reward_factors.as_slice() else {
            return Err(anyhow!(
                "reward factor inspection requires lane, EXP and gil values"
            ));
        };
        let mut actors = world.query::<(&AiActor, &mut RewardFactors)>();
        let (_, mut factors) = actors
            .iter_mut(world)
            .find(|(actor, _)| usize::from(&actor.slot) == usize::from(*lane))
            .context("reward factor inspection has no party actor in that lane")?;
        factors.experience = *experience;
        factors.gil_bonus = *gil_bonus;
    }
    if let Some(ap) = options.outcome_enemy_ap {
        let mut enemies = world.query::<&mut EnemyRewards>();
        for mut rewards in enemies.iter_mut(world) {
            rewards.ap = ap;
        }
    }
    if !options.outcome_reserve.is_empty() {
        let mut memory = world
            .get_resource_mut::<GameMemory>()
            .context("reserve EXP inspection requires persistent memory")?;
        for raw in &options.outcome_reserve {
            let character =
                CharacterId::from_raw(*raw).context("unknown reserve character identity")?;
            memory.memory.set_character_available(&character, true);
        }
    }
    if options.outcome_flags.is_some() || options.outcome_setup_flags.is_some() {
        let mut roots = world.query::<&mut AiGlobals>();
        let mut globals = roots
            .single_mut(world)
            .context("outcome flag inspection requires AI globals")?;
        for (byte, value) in [
            (0x22, options.outcome_flags),
            (0x2c, options.outcome_setup_flags),
        ] {
            if let Some(value) = value {
                MemoryAccess::Word { byte }.write(&mut globals.bytes, u32::from(value))?;
            }
        }
    }
    Ok(())
}

/// Reports retained ending state after fixed execution.
pub(super) fn report(world: &mut World) {
    let mut numbers = world.query::<(&ResultNumber, &UiGlyphStrip)>();
    for (number, strip) in numbers.iter(world) {
        let text: String = strip
            .bytes
            .iter()
            .map(|byte| char::from(byte.saturating_add(0x20)))
            .collect();
        println!("result number {number:?}: {text:?}");
    }
    let mut results =
        world.query::<(&ResultProgress, Option<&GilCounter>, Option<&DropSelection>)>();
    for (phase, gil, selection) in results.iter(world) {
        if let ResultProgress::Fault { description } = phase {
            println!("result fault: {description}");
        }
        println!("result phase: {phase:?}, gil={gil:?}, selection={selection:?}");
    }
    let mut counters = world.query::<(&PartyMember, &ExperienceCounter)>();
    for (member, counter) in counters.iter(world) {
        println!("result EXP {:?}: {counter:?}", member.initial.identity);
    }
    let mut notices = world.query::<(&PartyMember, &ActorGrowthNotices)>();
    for (member, notice) in notices.iter(world) {
        println!("result notices {:?}: {notice:?}", member.initial.identity);
    }
    let mut masters = world.query::<&MasterNotices>();
    for master in masters.iter(world) {
        println!("result mastery notices: {master:?}");
    }
    let mut roots = world.query::<(&BattleOutcome, &RewardProgress)>();
    for (state, progress) in roots.iter(world) {
        match state {
            BattleOutcome::Ready {
                result, rewards, ..
            } => {
                println!("battle outcome: {result:?}, rewards={rewards}")
            }
            BattleOutcome::Fault { description } => println!("battle outcome fault: {description}"),
            _ => println!("battle outcome: {state:?}"),
        }
        match progress {
            RewardProgress::Pending => println!("rewards: pending"),
            RewardProgress::Prepared(proposal) => {
                println!(
                    "rewards: EXP={} AP={} gil={}",
                    proposal.experience, proposal.ap, proposal.gil
                );
                for drop in &proposal.drops {
                    println!("reward drop: {:?} quantity={}", drop.item, drop.quantity);
                }
            }
        }
    }
    let mut growth = world.query::<&GrowthResults>();
    for results in growth.iter(world) {
        for change in &results.changes {
            println!(
                "character EXP {:?}: {} -> {}, level {} -> {}, HP base {} -> {}, MP base {} -> {}",
                change.character,
                change.previous.exp_current,
                change.grown.exp_current,
                change.previous.level,
                change.grown.level,
                change.previous.hp_base,
                change.grown.hp_base,
                change.previous.mp_base,
                change.grown.mp_base
            );
            for interval in &change.intervals {
                println!(
                    "EXP interval: level={} start={} end={}",
                    interval.level, interval.start, interval.end
                );
            }
            for notice in &change.materia {
                println!(
                    "materia rank {:?}: row={:?} socket={} id={} level={} mastered={}",
                    change.character,
                    notice.row,
                    notice.socket.index(),
                    notice.id.raw(),
                    notice.level,
                    notice.mastered
                );
            }
            for (row, slots) in [
                ("weapon", &change.grown.materia_weapon),
                ("armor", &change.grown.materia_armor),
            ] {
                for (index, materia) in slots.iter().enumerate() {
                    if let Some(materia) = materia {
                        println!(
                            "equipped materia {:?}: row={row} socket={index} {materia:?}",
                            change.character
                        );
                    }
                }
            }
        }
    }
    if let Some(memory) = world.get_resource::<GameMemory>() {
        println!(
            "persistent battle result: {:?}",
            memory.memory.last_battle_result()
        );
        println!("persistent gil: {}", memory.memory.gil());
        println!(
            "persistent escape count: {}",
            memory.memory.battle_escape_count()
        );
        for (index, slot) in memory.memory.iter_party_materia().enumerate() {
            if let Some(instance) = slot {
                println!("materia stock {index}: {instance:?}");
            }
        }
    }
    let mut party = world.query::<&PartyMember>();
    let identities: Vec<_> = party
        .iter(world)
        .map(|member| member.initial.identity)
        .collect();
    if let Some(memory) = world.get_resource::<GameMemory>() {
        for identity in identities {
            if let Some(record) = memory.memory.character_record(&identity) {
                println!(
                    "saved party {:?}: HP={}/{} MP={}/{} statuses={:?} EXP={} level={} Limit={} kills={} uses={:?}",
                    identity,
                    record.hp_current,
                    record.hp_max,
                    record.mp_current,
                    record.mp_max,
                    record.status_effects,
                    record.exp_current,
                    record.level,
                    record.limit_bar_status,
                    record.kill_count,
                    record.limit_usage_count
                );
            }
        }
        for slot in memory.memory.iter_items() {
            if let ItemInventorySlot::Occupied(stack) = slot.to_inventory_slot() {
                println!(
                    "saved item: id={} quantity={}",
                    stack.item_id.raw(),
                    stack.quantity
                );
            }
        }
    }
    let mut actors = world.query::<(&AiActor, &EnemyRewards)>();
    for (actor, rewards) in actors.iter(world) {
        println!(
            "enemy rewards lane {}: {rewards:?}",
            usize::from(&actor.slot)
        );
    }
}
