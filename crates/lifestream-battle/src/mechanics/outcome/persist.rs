//! Saves settled party resources and item stock before reward progression.
//!
//! Ending waits for commands and reservations to finish. This owner projects
//! actor resources, Limit gauges, persistent statuses and, when the battle
//! grants rewards, Enemy Skills learned in battle, then submits a memory batch. A Battle Square battle leaves the
//! record of its participant unchanged, because the original restores that
//! record from the copy it takes at battle entry.
//! The scene retains its save marker until teardown; growth and loot follow it.

use crate::checks::LimitLearning;
use crate::{
    action::target::TargetRelations,
    ai::globals::SetupFlags,
    combatant::{
        enemy::EnemyMember, limit::LimitGauge, party::PartyMember, state::LiveVitals,
        status::StatusState, support::EnemySkills,
    },
    inventory::BattleInventory,
    mode::BattleMode,
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::character_derived_vitals;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{
    CharacterId, CharacterStatusEffects, EnemySkillSet, ItemInventorySlot, ItemStack,
    LimitAttackSlot, LimitLevel, StatusEffect,
};
use lifestream_state::{
    ActivePartySlot, BattleCharacterUpdate, BattleInventoryUpdate, BattleResult,
};

/// Marks accepted persistent battle state until scene teardown.
///
/// Ending produces this after the memory batch succeeds. Growth, loot and source
/// return consume the saved state; later fixed updates retain the marker.
#[derive(Component)]
pub(crate) struct BattleStateSaved;

/// Retains the Limits that the saved battle taught, for result notices.
///
/// Writeback inserts it with [`BattleStateSaved`]; it stays until scene teardown.
#[derive(Component)]
pub(crate) struct LearnedLimits {
    /// Party characters with newly learned flag bits; bit `3 * level + position`
    /// names a level's attack position, from bit 0 through bit 9.
    pub characters: Vec<(CharacterId, u16)>,
}

/// Saves settled party state and item stock before growth or result readiness.
///
/// Enemy Skills learned in battle reach the saved materia only when `rewards`
/// is set, as in a won battle; escapes, defeats and reward-free battles keep
/// the materia's skills unchanged.
pub(super) fn apply(
    world: &mut World,
    root: Entity,
    result: &BattleResult,
    rewards: bool,
) -> Result<()> {
    let mut enemies = world.query_filtered::<&TargetRelations, With<EnemyMember>>();
    // A victory in which every enemy fled or was removed reports the escape result.
    let stored = match result {
        BattleResult::Victory if enemies.iter(world).all(|relations| relations.excluded) => {
            BattleResult::Escape
        }
        result => *result,
    };
    let inventory = world
        .get::<BattleInventory>(root)
        .context("battle writeback requires item stock")?;
    let mut slots = Vec::with_capacity(inventory.slots.len());
    for entry in &inventory.slots {
        ensure!(
            entry.reserved == 0,
            "battle writeback has outstanding item reservations"
        );
        let slot = if entry.available == 0 {
            ItemInventorySlot::Empty
        } else {
            ItemInventorySlot::Occupied(ItemStack {
                item_id: entry
                    .item
                    .as_ref()
                    .context("available battle stock has no item identity")?
                    .clone(),
                quantity: entry.available,
            })
        };
        slots.push(slot);
    }
    let inventory = BattleInventoryUpdate {
        expected: inventory.initial.clone(),
        slots,
    };
    let participant = world
        .get::<BattleMode>(root)
        .and_then(BattleMode::square)
        .map(|square| square.character);
    let mut actors = world.query::<(
        &PartyMember,
        &LiveVitals,
        &StatusState,
        &LimitGauge,
        Option<&EnemySkills>,
    )>();
    let snapshots: Vec<_> = actors
        .iter(world)
        .filter(|(member, ..)| participant.as_ref() != Some(&member.initial.identity))
        .map(|(member, vitals, statuses, limit, enemy_skills)| {
            (
                member.initial.identity,
                vitals.0.hp,
                vitals.0.mp,
                statuses.current,
                limit.amount,
                // A row change in battle does not persist; the saved row stays.
                member.initial.row,
                enemy_skills
                    .filter(|_| rewards)
                    .map_or(0, |skills| skills.learned & !skills.initial),
                limit.kills,
                limit.uses,
            )
        })
        .collect();
    ensure!(
        world.get_resource::<GameMemory>().is_some(),
        "battle writeback requires persistent memory"
    );
    let learned = world.resource_scope(|world, mut memory: Mut<GameMemory>| -> Result<_> {
        let catalog = world
            .get_resource::<ItemCatalog>()
            .context("battle writeback requires an item catalog")?;
        let from_progress = world
            .get_resource::<LimitLearning>()
            .is_none_or(|learning| learning.from_progress);
        let mut characters = Vec::with_capacity(snapshots.len());
        let mut learned = Vec::new();
        for (character, hp, mp, current_statuses, limit, row, enemy_skills, kills, limit_uses) in
            snapshots
        {
            let expected = memory
                .memory
                .character_snapshot(&character)
                .context("battle party has no saved character record")?;
            let maximum = character_derived_vitals(catalog, &expected);
            let mut statuses = CharacterStatusEffects::default();
            for effect in [StatusEffect::Sadness, StatusEffect::Fury] {
                if current_statuses.contains(&effect) {
                    statuses.insert(&effect);
                }
            }
            // Without thresholds the kill and use totals still count, but no
            // Limit is learned.
            let limit_thresholds = catalog
                .limit_thresholds(&expected.character_id)
                .filter(|_| from_progress)
                .cloned();
            // The writeback applies the same progress to this snapshot, so a copy yields
            // the Limits that the battle teaches.
            let bits = expected.clone().record_limit_progress(
                kills,
                limit_uses,
                limit_thresholds.as_ref(),
            );
            if bits != 0 {
                learned.push((character, bits));
            }
            characters.push(BattleCharacterUpdate {
                character,
                expected,
                // The result sync stores 7777 HP (0x1e61) as 1 HP.
                hp: u16::try_from(
                    if hp == 0x1e61 { 1 } else { hp }.min(u32::from(maximum.maximum_hp)),
                )?,
                mp: mp.min(maximum.maximum_mp),
                maximum,
                statuses,
                limit,
                row,
                enemy_skills: EnemySkillSet::from_raw(enemy_skills),
                kills,
                limit_uses,
                limit_thresholds,
            });
        }
        ensure!(
            memory
                .memory
                .apply_battle_state(characters, inventory, stored),
            "persistent battle writeback rejected its snapshots or bounds"
        );
        Ok(learned)
    })?;
    // The final battle completes Cloud's Limits.
    if SetupFlags::of_scene(world, root)?.completes_cloud_limits {
        complete_cloud_limits(world);
    }
    world.entity_mut(root).insert((
        BattleStateSaved,
        LearnedLimits {
            characters: learned,
        },
    ));
    Ok(())
}

/// Teaches Cloud every assigned Limit attack, selects the highest level and
/// clears the gauge, for the final duel.
///
/// Applies only while Cloud is in the active party, as the final battle's
/// result sync does. In a game with another party leader, the leader fights
/// the duel and learns the attacks.
fn complete_cloud_limits(world: &mut World) {
    world.resource_scope(|world, mut memory: Mut<GameMemory>| {
        let Some(catalog) = world.get_resource::<ItemCatalog>() else {
            return;
        };
        let character = memory.memory.seat(CharacterId::Cloud);
        let slots = [
            ActivePartySlot::First,
            ActivePartySlot::Second,
            ActivePartySlot::Third,
        ];
        let Some(slot) = slots
            .into_iter()
            .find(|slot| memory.memory.party_members().get(slot.index()) == Some(&character))
        else {
            return;
        };
        let mut highest = None;
        for level in [
            LimitLevel::First,
            LimitLevel::Second,
            LimitLevel::Third,
            LimitLevel::Fourth,
        ] {
            for position in [
                LimitAttackSlot::First,
                LimitAttackSlot::Second,
                LimitAttackSlot::Third,
            ] {
                if catalog
                    .limit_attack(&character, &level, &position)
                    .is_some()
                {
                    memory.memory.learn_limit(&character, &level, &position);
                    highest = Some(level);
                }
            }
        }
        if let Some(level) = highest {
            memory.memory.select_limit_level(&slot, &level);
        }
    });
}
