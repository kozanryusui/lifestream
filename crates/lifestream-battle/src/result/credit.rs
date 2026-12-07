//! Applies gil and selected drops at result-screen commit boundaries.
//!
//! The result controller consumes gil remainders while loot is visible. Continue
//! credits the remainder and attempts an inventory batch. Capacity failures keep
//! selection active; successful insertion permits closing.

use super::{selection::DropSelection, GilCounter, ResultMotion, ResultProgress};
use crate::checks::ExtItemCredited;
use crate::outcome::reward::RewardProgress;
use lifestream_app::game::GameMemory;
use lifestream_state::rules::reward::{self, GrantOutcome, RewardGrant, RewardItem};

use anyhow::{bail, Context as ContextExt, Result};
use bevy::prelude::*;

/// Credits bounded gil and consumes the matching remainder before the next tick.
pub(super) fn advance(world: &mut World, root: Entity, amount: u64) -> Result<()> {
    let remaining = world
        .get::<GilCounter>(root)
        .context("result gil counter is absent")?
        .remaining;
    let credit = remaining.min(amount);
    let mut memory = world
        .get_resource_mut::<GameMemory>()
        .context("result credit requires persistent memory")?;
    memory
        .memory
        .add_gil(u32::try_from(credit.min(u64::from(u32::MAX)))?);
    world
        .get_mut::<GilCounter>(root)
        .context("result gil counter disappeared")?
        .remaining -= credit;
    Ok(())
}

/// Credits remaining gil and selected drops before admitting the closing phase.
pub(super) fn commit(world: &mut World, root: Entity) -> Result<()> {
    advance(world, root, u64::MAX)?;
    let Some(RewardProgress::Prepared(proposal)) = world.get::<RewardProgress>(root) else {
        bail!("result reward proposal disappeared");
    };
    let selection = world
        .get::<DropSelection>(root)
        .context("result drop selection is absent")?;
    let selected: Vec<_> = proposal
        .drops
        .iter()
        .enumerate()
        .filter(|(index, _)| selection.selected.get(*index) == Some(&true))
        .collect();
    let indices: Vec<_> = selected.iter().map(|(index, _)| *index).collect();
    let grants: Vec<_> = selected
        .iter()
        .map(|(_, drop)| RewardGrant {
            item: drop.item.clone(),
            quantity: drop.quantity,
        })
        .collect();
    let mut memory = world
        .get_resource_mut::<GameMemory>()
        .context("result insertion requires persistent memory")?;
    match reward::apply(&mut memory.memory, &grants) {
        GrantOutcome::Completed => {
            for grant in &grants {
                if let RewardItem::Extension(item) = &grant.item {
                    world.write_message(ExtItemCredited { item: *item });
                }
            }
            world.entity_mut(root).insert((
                ResultProgress::Closing,
                ResultMotion {
                    previous: 0.0,
                    current: 0.0,
                },
            ));
        }
        GrantOutcome::CapacityReached { grant } => {
            let index = indices
                .get(grant)
                .cloned()
                .context("selected reward failure has no proposal row")?;
            let mut selection = world
                .get_mut::<DropSelection>(root)
                .context("result drop selection disappeared")?;
            selection.capacity = Some(index);
            // Focusing the failed row brings it into the scrolling viewport.
            selection.cursor = index + 1;
        }
    }
    Ok(())
}
